//! Engine process supervision and the elevated TUN helper.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config;
use crate::i18n::{self, tr};
use crate::state::{ConnectionPrefs, Engine, Server, config_dir};

/// Command-line flag that turns the binary into the elevated TUN helper.
pub const HELPER_FLAG: &str = "--tun-helper";
const STARTUP_GRACE: Duration = Duration::from_millis(700);

/// Everything that defines one running connection.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionKey {
    /// Subscription the server belongs to.
    pub sub_id: u64,
    /// Server id inside the subscription.
    pub server_id: u64,
    /// Server details, so edits to the same server trigger a restart.
    pub server: Server,
    /// Engine, mode and port.
    pub prefs: ConnectionPrefs,
}

struct Session {
    key: SessionKey,
    child: Child,
    log_path: PathBuf,
    auth_log: Option<PathBuf>,
    stop_path: Option<PathBuf>,
    status_path: Option<PathBuf>,
    heartbeat_path: Option<PathBuf>,
    heartbeat_stop: Option<Arc<AtomicBool>>,
    heartbeat_thread: Option<JoinHandle<()>>,
    started: Instant,
    ready: bool,
    elevated: bool,
}

/// Owns the engine process and reports connection state to the UI.
#[derive(Default)]
pub struct Controller {
    session: Option<Session>,
    resolving: Option<(SessionKey, std::sync::mpsc::Receiver<Result<Server, String>>)>,
    failed_key: Option<SessionKey>,
    last_error: Option<String>,
}

impl Controller {
    /// True once the engine has stayed alive past its startup grace period.
    pub fn is_connected(&self) -> bool {
        self.session.as_ref().is_some_and(|session| session.ready)
    }

    /// True while the engine process is starting or waiting for permission.
    pub fn is_connecting(&self) -> bool {
        self.resolving.is_some() || self.session.as_ref().is_some_and(|session| !session.ready)
    }

    /// True while the TUN helper waits for the polkit password dialog.
    pub fn waiting_for_auth(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| !session.ready && session.elevated)
    }

    /// Last connection error, kept until the next attempt or explicit clear.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Clears the previous failure so the same settings can be retried.
    pub fn clear_error(&mut self) {
        self.last_error = None;
        self.failed_key = None;
    }

    /// Stops the running engine, if any.
    pub fn stop(&mut self) {
        self.resolving = None;
        if let Some(session) = self.session.take() {
            stop_session(session);
        }
    }

    /// Brings the running engine in line with `desired`.
    ///
    /// Returns the synchronous start error when the engine could not be
    /// spawned; asynchronous exits are reported later by [`Self::poll`].
    pub fn sync(&mut self, desired: Option<SessionKey>) -> Result<(), String> {
        if self.resolving.as_ref().is_some_and(|(key, _)| Some(key) == desired.as_ref()) {
            return Ok(());
        }
        self.resolving = None;
        if let Some(session) = &self.session
            && desired.as_ref() == Some(&session.key)
        {
            return Ok(());
        }
        if self.session.is_none()
            && let Some(key) = &desired
            && self.failed_key.as_ref() == Some(key)
        {
            return Ok(());
        }
        if let Some(session) = self.session.take() {
            stop_session(session);
        }
        let Some(key) = desired else {
            self.failed_key = None;
            return Ok(());
        };
        if self.failed_key.as_ref() == Some(&key) {
            return Ok(());
        }
        self.last_error = None;
        self.failed_key = None;
        // DNS can block in the operating system resolver. Discard results from
        // superseded requests by dropping their receiver.
        let (tx, rx) = std::sync::mpsc::channel();
        let server = key.server.clone();
        thread::spawn(move || {
            let _ = tx.send(config::resolve_server(&server));
        });
        self.resolving = Some((key, rx));
        Ok(())
    }


    /// Advances process state. Returns an error once if the engine died.
    pub fn poll(&mut self) -> Option<String> {
        if let Some((_, rx)) = &self.resolving {
            match rx.try_recv() {
                Ok(result) => {
                    let (key, _) = self.resolving.take().unwrap();
                    match result.and_then(|server| start_session(&key, &server)) {
                        Ok(session) => self.session = Some(session),
                        Err(err) => {
                            self.failed_key = Some(key);
                            self.last_error = Some(err.clone());
                            return Some(err);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let (key, _) = self.resolving.take().unwrap();
                    let err = tr(
                        "Не удалось определить адрес сервера",
                        "Could not determine the server address",
                    )
                    .to_string();
                    self.failed_key = Some(key);
                    self.last_error = Some(err.clone());
                    return Some(err);
                }
            }
        }

        let mut failure = None;
        let mut finished_status = None;
        {
            let Some(session) = self.session.as_mut() else {
                return None;
            };
            let exited = match session.child.try_wait() {
                Ok(status) => status,
                Err(_) => None,
            };
            if let Some(status) = exited {
                failure = Some(summarize_failure(
                    &session.log_path,
                    session.auth_log.as_deref(),
                    session.status_path.as_deref(),
                    status.code(),
                ));
                finished_status = status.code();
            } else if !session.ready {
                if let Some(status_path) = &session.status_path {
                    let status = fs::read_to_string(status_path).unwrap_or_default();
                    if status.trim() == "running" {
                        session.ready = true;
                    }
                } else if session.started.elapsed() >= STARTUP_GRACE {
                    session.ready = true;
                }
            }
        }
        let _ = finished_status;
        if let Some(message) = failure {
            if let Some(session) = self.session.take() {
                if let Some(flag) = &session.heartbeat_stop {
                    flag.store(true, Ordering::SeqCst);
                }
                if let Some(handle) = session.heartbeat_thread {
                    let _ = handle.join();
                }
                self.failed_key = Some(session.key);
                self.last_error = Some(message.clone());
            }
            return Some(message);
        }
        None
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Finds the engine executable via env override, config folder, PATH or the
/// known system locations.
pub fn find_engine(engine: Engine) -> Result<PathBuf, String> {
    let env_key = match engine {
        Engine::SingBox => "MECTA_SINGBOX_BIN",
        Engine::Xray => "MECTA_XRAY_BIN",
    };
    if let Ok(value) = std::env::var(env_key) {
        let value = value.trim();
        if !value.is_empty() {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Ok(path);
            }
            return Err(if i18n::is_english() {
                format!(
                    "File from {env_key} not found: {}",
                    path.display()
                )
            } else {
                format!(
                    "Файл из {env_key} не найден: {}",
                    path.display()
                )
            });
        }
    }
    let name = engine.binary_name();
    let bundled_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|path| path.join("bin"));
    for candidate in executable_names(name) {
        if let Some(dir) = &bundled_dir {
            let bundled = dir.join(&candidate);
            if bundled.is_file() {
                return Ok(bundled);
            }
        }
        let local = config_dir().join("bin").join(&candidate);
        if local.is_file() {
            return Ok(local);
        }
        if let Some(path) = find_in_path(&candidate) {
            return Ok(path);
        }
    }
    let fallbacks: &[&str] = match engine {
        Engine::SingBox => &[
            "/opt/happ/bin/tun/sing-box",
            "/opt/happ/bin/core/sing-box",
            "/usr/local/bin/sing-box",
            "/usr/bin/sing-box",
        ],
        Engine::Xray => &[
            "/opt/happ/bin/core/xray",
            "/usr/local/bin/xray",
            "/usr/bin/xray",
        ],
    };
    for candidate in fallbacks {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(if i18n::is_english() {
        format!(
            "Engine {} not found. Install {} or specify the path in {env_key}.",
            engine.label(),
            name
        )
    } else {
        format!(
            "Не найден движок {}. Установите {} или укажите путь в {env_key}.",
            engine.label(),
            name
        )
    })
}

/// File names to look for in the config folder and `PATH`. On Windows the
/// engine is shipped as `<name>.exe`, so the bare name never matches there.
fn executable_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(unix))]
fn is_root() -> bool {
    // On non-Unix platforms the engine is spawned directly; TUN requires the
    // application itself to run with the necessary privileges.
    true
}

#[cfg(unix)]
fn restrict_permissions(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path, _mode: u32) {}

fn runtime_dir() -> Result<PathBuf, String> {
    let dir = config_dir().join("run");
    fs::create_dir_all(&dir)
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to create folder {}: {err}", dir.display())
            } else {
                format!("Не удалось создать папку {}: {err}", dir.display())
            }
        })?;
    restrict_permissions(&dir, 0o700);
    Ok(dir)
}

fn start_session(key: &SessionKey, resolved: &Server) -> Result<Session, String> {
    let bin = find_engine(key.prefs.engine)?;
    #[cfg(windows)]
    if key.prefs.engine == Engine::Xray && key.prefs.mode.uses_tun() {
        let wintun = bin
            .parent()
            .map(|dir| dir.join("wintun.dll"))
            .ok_or_else(|| {
                tr(
                    "Не удалось определить папку Xray для проверки Wintun",
                    "Could not determine the Xray folder to check Wintun",
                )
                .to_string()
            })?;
        if !wintun.is_file() {
            return Err(if i18n::is_english() {
                format!(
                    "Xray cannot start TUN without {}. Place wintun.dll next to xray.exe or run the core installer.",
                    wintun.display()
                )
            } else {
                format!(
                    "Xray не может запустить TUN без {}. Положите wintun.dll рядом с xray.exe или запустите установщик ядер.",
                    wintun.display()
                )
            });
        }
    }
    if let Err(port) = config::check_proxy_ports(&key.prefs) {
        return Err(if i18n::is_english() {
            format!(
                "Port 127.0.0.1:{port} is already in use by another application"
            )
        } else {
            format!(
                "Порт 127.0.0.1:{port} уже занят другим приложением"
            )
        });
    }
    let config_json = config::generate_config(resolved, &key.prefs)?;

    let dir = runtime_dir()?;
    let config_path = dir.join("engine.json");
    let log_path = dir.join("engine.log");
    let auth_log_path = dir.join("auth.log");
    let stop_path = dir.join("tun.stop");
    let status_path = dir.join("tun.status");
    let heartbeat_path = dir.join("tun.heartbeat");

    // Files created by a previous elevated helper are owned by root; the
    // directory is ours, so unlinking them works and frees the names.
    for path in [
        &config_path,
        &log_path,
        &auth_log_path,
        &stop_path,
        &status_path,
        &heartbeat_path,
    ] {
        let _ = fs::remove_file(path);
    }

    let data = serde_json::to_vec_pretty(&config_json)
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to build configuration: {err}")
            } else {
                format!("Не удалось собрать конфигурацию: {err}")
            }
        })?;
    fs::write(&config_path, data)
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to write {}: {err}", config_path.display())
            } else {
                format!("Не удалось записать {}: {err}", config_path.display())
            }
        })?;
    restrict_permissions(&config_path, 0o600);

    let needs_elevation = key.prefs.mode.uses_tun() && !is_root();
    if needs_elevation {
        start_elevated(
            key,
            &bin,
            &config_path,
            &log_path,
            &auth_log_path,
            &stop_path,
            &status_path,
            &heartbeat_path,
        )
    } else {
        start_direct(key, &bin, &config_path, &log_path)
    }
}

fn start_direct(
    key: &SessionKey,
    bin: &Path,
    config_path: &Path,
    log_path: &Path,
) -> Result<Session, String> {
    let log = File::create(log_path)
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to open engine log: {err}")
            } else {
                format!("Не удалось открыть журнал движка: {err}")
            }
        })?;
    let log_err = log
        .try_clone()
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to open engine log: {err}")
            } else {
                format!("Не удалось открыть журнал движка: {err}")
            }
        })?;
    let child = Command::new(bin)
        .arg("run")
        .arg("-c")
        .arg(config_path)
        .current_dir(bin.parent().unwrap_or_else(|| Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .map_err(|err| {
            if i18n::is_english() {
                format!("Failed to start {}: {err}", bin.display())
            } else {
                format!("Не удалось запустить {}: {err}", bin.display())
            }
        })?;
    Ok(Session {
        key: key.clone(),
        child,
        log_path: log_path.to_path_buf(),
        auth_log: None,
        stop_path: None,
        status_path: None,
        heartbeat_path: None,
        heartbeat_stop: None,
        heartbeat_thread: None,
        started: Instant::now(),
        ready: false,
        elevated: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn start_elevated(
    _key: &SessionKey, _bin: &Path, _config: &Path, _log: &Path,
    _auth: &Path, _stop: &Path, _status: &Path, _heartbeat: &Path,
) -> Result<Session, String> {
    Err(tr(
        "Для TUN нужны права root. Автоматический привилегированный помощник отключён. Используйте режим прокси.",
        "TUN requires root privileges. The automatic privileged helper is disabled. Use proxy mode.",
    )
    .into())
}

fn stop_session(session: Session) {
    let Session {
        child,
        stop_path,
        status_path,
        heartbeat_path,
        heartbeat_stop,
        heartbeat_thread,
        elevated,
        ..
    } = session;
    if let Some(flag) = &heartbeat_stop {
        flag.store(true, Ordering::SeqCst);
    }
    if let Some(handle) = heartbeat_thread {
        let _ = handle.join();
    }
    if elevated {
        if let Some(stop_path) = &stop_path {
            let _ = fs::write(stop_path, b"stop\n");
        }
        let exited = wait_child(child, Duration::from_millis(3000));
        if exited {
            if let Some(stop_path) = &stop_path {
                let _ = fs::remove_file(stop_path);
            }
            if let Some(status_path) = &status_path {
                let _ = fs::remove_file(status_path);
            }
            if let Some(heartbeat_path) = &heartbeat_path {
                let _ = fs::remove_file(heartbeat_path);
            }
        }
    } else {
        terminate_child(child);
    }
}

fn wait_child(mut child: Child, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {}
            Err(_) => return false,
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn terminate_child(mut child: Child) {
    #[cfg(unix)]
    {
        // Ask the engine to exit gracefully so it removes routes and firewall
        // rules it may have created.
        // SAFETY: kill with a valid pid and signal has no memory preconditions.
        unsafe {
            libc::kill(child.id() as i32, libc::SIGTERM);
        }
        if !wait_child_graceful(&mut child, Duration::from_millis(1800)) {
            let _ = child.kill();
        }
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        // There is no signal to ask nicely on Windows, so waiting out the
        // grace period would only freeze the UI on every disconnect.
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(unix)]
fn wait_child_graceful(child: &mut Child, timeout: Duration) -> bool {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {}
            Err(_) => return false,
        }
        if started.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Legacy privileged helper is disabled.
pub fn run_tun_helper(_args: &[String]) -> i32 {
    eprintln!("mecta: privileged helper is disabled");
    2
}

fn read_tail(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_default();
    let start = bytes.len().saturating_sub(64 * 1024);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&next) = chars.peek() {
                    chars.next();
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn short_owned(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn friendly_engine_error(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    if lower.contains("operation not permitted") {
        return tr(
            "Недостаточно прав для создания TUN-интерфейса",
            "Insufficient permissions to create the TUN interface",
        )
        .into();
    }
    if lower.contains("address already in use") {
        return tr(
            "Порт уже занят другим приложением",
            "Port is already in use by another application",
        )
        .into();
    }
    if lower.contains("permission denied") {
        return tr(
            "Нет доступа к сетевому интерфейсу (permission denied)",
            "No access to the network interface (permission denied)",
        )
        .into();
    }
    short_owned(line.trim(), 200)
}

fn summarize_failure(
    log_path: &Path,
    auth_path: Option<&Path>,
    status_path: Option<&Path>,
    exit_code: Option<i32>,
) -> String {
    let log = strip_ansi(&read_tail(log_path));
    let auth = auth_path.map(|path| strip_ansi(&read_tail(path))).unwrap_or_default();
    let keywords = [
        "fatal",
        "error",
        "failed",
        "panic",
        "not permitted",
        "permission denied",
        "address already in use",
        "bind:",
        "unable",
        "cannot",
        "invalid",
        "rejected",
    ];
    if let Some(line) = log.lines().rev().map(str::trim).find(|line| {
        if line.is_empty() {
            return false;
        }
        let lower = line.to_ascii_lowercase();
        keywords.iter().any(|keyword| lower.contains(keyword))
    }) {
        return friendly_engine_error(line);
    }
    if let Some(line) = log.lines().rev().map(str::trim).find(|line| !line.is_empty()) {
        return friendly_engine_error(line);
    }
    let auth_text = auth.trim();
    if !auth_text.is_empty() {
        let lower = auth_text.to_ascii_lowercase();
        if lower.contains("dismissed")
            || lower.contains("not authorized")
            || lower.contains("error executing command")
        {
            return tr(
                "Не удалось получить права администратора (подтверждение отменено или недоступно)",
                "Could not obtain administrator privileges (confirmation cancelled or unavailable)",
            )
            .into();
        }
        if let Some(line) = auth.lines().rev().map(str::trim).find(|line| !line.is_empty()) {
            return short_owned(line, 180);
        }
    }
    if let Some(status_path) = status_path {
        let status = fs::read_to_string(status_path).unwrap_or_default();
        let status = status.trim();
        if status.starts_with("error") {
            return if i18n::is_english() {
                format!("Engine failed to start ({status})")
            } else {
                format!("Движок завершил запуск с ошибкой ({status})")
            };
        }
    }
    match exit_code {
        Some(code) => {
            if i18n::is_english() {
                format!("Engine exited (code {code})")
            } else {
                format!("Движок завершил работу (код {code})")
            }
        }
        None => tr("Движок завершил работу", "Engine exited").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_and_summarizes_errors() {
        assert_eq!(strip_ansi("\u{1b}[31mFATAL\u{1b}[0m boom"), "FATAL boom");
        let dir = std::env::temp_dir().join(format!("mecta-runtime-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("x.log");
        fs::write(
            &log,
            "2026/12/20 09:00:00 [Info] reading config\nFailed to start: app/proxyman/inbound: failed to start proxy > operation not permitted\n",
        )
        .unwrap();
        let message = summarize_failure(&log, None, None, Some(1));
        assert_eq!(message, "Недостаточно прав для создания TUN-интерфейса");
        let _ = fs::remove_file(&log);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn reports_pkexec_cancel() {
        let dir = std::env::temp_dir().join(format!("mecta-runtime-auth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("engine.log");
        let auth = dir.join("auth.log");
        fs::write(&auth, "Error executing command as another user: Request dismissed\n").unwrap();
        let message = summarize_failure(&log, Some(&auth), None, Some(126));
        assert!(message.contains("права администратора"));
        let _ = fs::remove_dir_all(&dir);
    }
}

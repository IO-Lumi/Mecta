//! Engine process supervision and the elevated TUN helper.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config;
use crate::i18n::{self, tr};
use crate::state::{ConnectionPrefs, Engine, Server, config_dir};

#[cfg(target_os = "linux")]
#[path = "linux_tun.rs"]
pub mod linux_tun;

const STARTUP_GRACE: Duration = Duration::from_millis(700);

/// Everything that defines one running connection.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionKey {
    /// Subscription the server belongs to.
    pub sub_id: u64,
    /// Server details, so edits to the same server trigger a restart.
    pub server: Server,
    /// Engine, mode and port.
    pub prefs: ConnectionPrefs,
}

struct Session {
    child: Child,
    log_path: PathBuf,
    authorization: Option<(std::sync::mpsc::Receiver<()>, Vec<u8>)>,
    started: Instant,
    ready: bool,
    elevated: bool,
}

/// Only the supervisor thread owns a child. A single replaceable target keeps
/// rapid server changes from queuing a series of obsolete restarts.
#[derive(Default)]
struct Shared {
    revision: u64,
    desired: Option<Arc<SessionKey>>,
    status: Option<Result<(), String>>,
    shutdown: bool,
    waker: Option<rust_glass::Waker>,
}
#[derive(Default)]
pub struct Controller {
    shared: Arc<std::sync::Mutex<Shared>>,
    worker: Option<JoinHandle<()>>,
    current: Option<Arc<SessionKey>>,
    ready: bool,
    last_error: Option<String>,
}
impl Controller {
    pub fn is_connected(&self) -> bool {
        self.ready
    }
    pub fn is_connecting(&self) -> bool {
        self.current.is_some() && !self.ready
    }
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
    pub fn clear_error(&mut self) {
        self.last_error = None;
    }
    pub fn stop(&mut self) {
        self.sync(None, None);
    }

    pub fn sync(
        &mut self,
        desired: Option<(u64, &Server, &ConnectionPrefs)>,
        waker: Option<rust_glass::Waker>,
    ) {
        if match (desired, self.current.as_deref()) {
            (None, None) => true,
            (Some((id, s, p)), Some(old)) => {
                old.sub_id == id && old.server == *s && old.prefs == *p
            }
            _ => false,
        } {
            return;
        }
        self.ready = false;
        self.current = desired.map(|(sub_id, server, prefs)| {
            Arc::new(SessionKey {
                sub_id,
                server: server.clone(),
                prefs: prefs.clone(),
            })
        });
        if self.current.is_some() {
            self.clear_error();
        }
        {
            let mut shared = self.shared.lock().unwrap();
            shared.desired = self.current.clone();
            shared.status = None;
            shared.waker = waker;
            shared.revision = shared.revision.wrapping_add(1);
        }
        let worker = self.worker.get_or_insert_with(|| {
            let shared = self.shared.clone();
            thread::spawn(move || supervise(shared))
        });
        worker.thread().unpark();
    }

    pub fn poll(&mut self) -> Option<String> {
        self.current.as_ref()?;
        let status = self.shared.lock().unwrap().status.take();
        match status {
            Some(Ok(())) => {
                self.ready = true;
                None
            }
            Some(Err(message)) => {
                self.stop();
                self.last_error = Some(message.clone());
                Some(message)
            }
            None => None,
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.shared.lock().unwrap().shutdown = true;
            worker.thread().unpark();
            if worker.join().is_err() {
                eprintln!("mecta: engine supervisor stopped unexpectedly");
            }
        }
    }
}

/// A blocked system resolver cannot hold a child process open or delay shutdown.
/// Only one DNS call can be in flight, with one queued slot for its successor.
fn supervise(shared: Arc<std::sync::Mutex<Shared>>) {
    use std::sync::mpsc::{self, TryRecvError};
    type Lookup = (Arc<SessionKey>, mpsc::SyncSender<Result<Server, String>>);
    let (dns, requests) = mpsc::sync_channel::<Lookup>(1);
    thread::spawn(move || {
        while let Ok((key, tx)) = requests.recv() {
            let _ = tx.send(config::resolve_server(&key.server));
        }
    });
    let mut revision = 0;
    let mut session: Option<Session> = None;
    loop {
        let changed = {
            let s = shared.lock().unwrap();
            if s.shutdown {
                break;
            }
            if s.revision != revision {
                revision = s.revision;
                Some(s.desired.clone())
            } else {
                None
            }
        };
        let current = || {
            let s = shared.lock().unwrap();
            !s.shutdown && s.revision == revision
        };
        let publish = |status| {
            let mut s = shared.lock().unwrap();
            if s.revision == revision && !s.shutdown {
                s.status = Some(status);
                let waker = s.waker.clone();
                drop(s);
                if let Some(w) = waker {
                    w.wake();
                }
            }
        };
        if let Some(target) = changed {
            if let Some(old) = session.take() {
                stop_session(old);
            }
            let Some(key) = target else { continue };
            if !current() {
                continue;
            }
            let (send, recv) = mpsc::sync_channel(1);
            if dns.try_send((key.clone(), send)).is_err() {
                publish(Err(tr(
                    "Служба DNS занята. Повторите попытку.",
                    "DNS resolver busy. Please retry.",
                )
                .into()));
                continue;
            }
            let started = Instant::now();
            let result = loop {
                if !current() {
                    break None;
                }
                match recv.try_recv() {
                    Ok(result) => break Some(result),
                    Err(TryRecvError::Empty) if started.elapsed() < Duration::from_secs(12) => {
                        thread::park_timeout(Duration::from_millis(20))
                    }
                    _ => {
                        break Some(Err(tr(
                            "Нет ответа DNS. Проверьте адрес сервера.",
                            "DNS did not respond. Check the server address.",
                        )
                        .into()));
                    }
                }
            };
            let Some(result) = result else { continue };
            if !current() {
                continue;
            }
            match result.and_then(|server| start_session(&key, &server)) {
                Ok(new) => session = Some(new),
                Err(message) => publish(Err(message)),
            }
            continue;
        }
        let Some(active) = session.as_mut() else {
            thread::park();
            continue;
        };
        match active.child.try_wait() {
            Ok(Some(status)) => {
                let message = summarize_failure(
                    &active.log_path,
                    active.authorization.is_some(),
                    status.code(),
                );
                session = None;
                publish(Err(message));
            }
            Err(_) => {
                stop_session(session.take().unwrap());
                publish(Err(tr(
                    "Не удалось проверить процесс движка",
                    "Unable to check engine process",
                )
                .into()));
            }
            Ok(None) => {
                if let Some((grant, _)) = &active.authorization {
                    match grant.try_recv() {
                        Ok(()) => {
                            let (_, data) = active.authorization.take().unwrap();
                            if !current() {
                                continue;
                            }
                            if active
                                .child
                                .stdin
                                .as_mut()
                                .unwrap()
                                .write_all(&data)
                                .is_err()
                            {
                                stop_session(session.take().unwrap());
                                publish(Err(tr(
                                    "Не удалось передать настройки TUN",
                                    "Could not send TUN settings",
                                )
                                .into()));
                                continue;
                            }
                            active.started = Instant::now();
                        }
                        Err(TryRecvError::Empty)
                            if active.started.elapsed() < Duration::from_secs(120) => {}
                        _ => {
                            let stopped = session.take().unwrap();
                            let path = stopped.log_path.clone();
                            stop_session(stopped);
                            publish(Err(summarize_failure(&path, true, None)));
                            continue;
                        }
                    }
                } else if !active.ready && active.started.elapsed() >= STARTUP_GRACE {
                    active.ready = true;
                    publish(Ok(()));
                }
                thread::park_timeout(Duration::from_millis(if active.ready { 250 } else { 50 }));
            }
        }
    }
    if let Some(old) = session {
        stop_session(old);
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
                format!("File from {env_key} not found: {}", path.display())
            } else {
                format!("Файл из {env_key} не найден: {}", path.display())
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
    fs::create_dir_all(&dir).map_err(|err| {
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
            format!("Port 127.0.0.1:{port} is already in use by another application")
        } else {
            format!("Порт 127.0.0.1:{port} уже занят другим приложением")
        });
    }
    let config_json = config::generate_config(resolved, &key.prefs)?;

    let dir = runtime_dir()?;
    let config_path = dir.join("engine.json");
    let log_path = dir.join("engine.log");
    for path in [&config_path, &log_path] {
        let _ = fs::remove_file(path);
    }
    if key.prefs.mode.uses_tun() && !is_root() {
        #[cfg(target_os = "linux")]
        return linux_tun::start(key.prefs.engine, &bin, &config_json, &log_path);
        #[cfg(not(target_os = "linux"))]
        return Err(tr(
            "Для TUN нужны права администратора",
            "TUN requires administrator privileges",
        )
        .into());
    }
    let data = serde_json::to_vec_pretty(&config_json).map_err(|err| {
        if i18n::is_english() {
            format!("Failed to build configuration: {err}")
        } else {
            format!("Не удалось собрать конфигурацию: {err}")
        }
    })?;
    fs::write(&config_path, data).map_err(|err| {
        if i18n::is_english() {
            format!("Failed to write {}: {err}", config_path.display())
        } else {
            format!("Не удалось записать {}: {err}", config_path.display())
        }
    })?;
    restrict_permissions(&config_path, 0o600);

    start_direct(&bin, &config_path, &log_path)
}

fn start_direct(bin: &Path, config_path: &Path, log_path: &Path) -> Result<Session, String> {
    let log = File::create(log_path).map_err(|err| {
        if i18n::is_english() {
            format!("Failed to open engine log: {err}")
        } else {
            format!("Не удалось открыть журнал движка: {err}")
        }
    })?;
    let log_err = log.try_clone().map_err(|err| {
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
        child,
        log_path: log_path.to_path_buf(),
        authorization: None,
        started: Instant::now(),
        ready: false,
        elevated: false,
    })
}

fn stop_session(mut session: Session) {
    if session.elevated {
        // Close the pipe first. There is no second authorization on disconnect.
        drop(session.child.stdin.take());
        if session.authorization.is_some() {
            let _ = session.child.kill();
        }
        wait_child(session.child, Duration::from_secs(3));
    } else {
        terminate_child(session.child);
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

fn read_tail(path: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = File::open(path) else {
        return String::new();
    };
    if file.seek(SeekFrom::End(-65536)).is_err() && file.rewind().is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    if file.take(65536).read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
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

fn summarize_failure(log_path: &Path, authorizing: bool, exit_code: Option<i32>) -> String {
    let log = strip_ansi(&read_tail(log_path));
    if authorizing {
        let lower = log.to_lowercase();
        if lower.contains("access denied")
            || lower.contains("authentication")
            || lower.contains("dismissed")
            || lower.contains("not authorized")
            || lower.contains("permission denied")
            || log.is_empty()
        {
            return tr("Не удалось получить права администратора. Подтвердите запрос Polkit или проверьте агент авторизации.","Authorization cancelled or unavailable. Check your Polkit agent and approve the request.").into();
        }
    }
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
    if let Some(line) = log
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
    {
        return friendly_engine_error(line);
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
        let message = summarize_failure(&log, false, Some(1));
        assert_eq!(message, "Недостаточно прав для создания TUN-интерфейса");
        let _ = fs::remove_file(&log);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn reports_polkit_cancel() {
        let dir = std::env::temp_dir().join(format!("mecta-runtime-auth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("engine.log");

        fs::write(&log, "Failed to start transient service: Access denied\n").unwrap();
        let message = summarize_failure(&log, true, Some(1));
        assert!(message.contains("права администратора"));
        let _ = fs::remove_dir_all(&dir);
    }
}

//! Transient system service for Linux TUN. systemd requests authorization
//! through Polkit. Only the session process and core receive CAP_NET_ADMIN.
//! No root GUI, password handling, sudoers change, persistent capability,
//! or root process loading user-provided configuration.
use crate::{
    runtime::{Session, terminate_child},
    state::Engine,
    tr,
};
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const FLAG: &str = "--tun-session";
const MAX_CONFIG: usize = 1024 * 1024;
const READY: u8 = b'R';

fn service_command(launcher: &Path, exe: &Path, engine: Engine, bin: &Path) -> Command {
    // SAFETY: neither identity getter takes arguments or has preconditions.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    let mut cmd = Command::new(launcher);
    cmd.args([
        "--quiet",
        "--pipe",
        "--wait",
        "--collect",
        "--service-type=exec",
    ])
    .arg(format!("--uid={uid}"))
    .arg(format!("--gid={gid}"))
    .arg(format!("--unit=mecta-tun-{}.service", std::process::id()))
    .arg(format!("--description=Mecta VPN ({})", engine.label()))
    .args([
        "--property=AmbientCapabilities=CAP_NET_ADMIN",
        "--property=CapabilityBoundingSet=CAP_NET_ADMIN",
        "--property=NoNewPrivileges=yes",
        "--property=UMask=0077",
        "--property=KillMode=control-group",
        "--property=TimeoutStopSec=3s",
        "--",
    ])
    .arg(exe)
    .arg(FLAG)
    .arg(engine.binary_name())
    .arg(bin);
    cmd
}

pub(super) fn start(
    engine: Engine,
    bin: &Path,
    config: &serde_json::Value,
    log_path: &Path,
) -> Result<Session, String> {
    let launcher = [
        "/run/current-system/sw/bin/systemd-run",
        "/usr/bin/systemd-run",
        "/bin/systemd-run",
    ]
    .into_iter()
    .map(Path::new)
    .find(|p| p.is_file())
    .filter(|_| Path::new("/run/systemd/system").is_dir())
    .ok_or_else(|| {
        tr(
            "Для TUN нужны systemd и агент Polkit. Без них доступен режим прокси.",
            "TUN needs systemd and a Polkit agent. Proxy mode remains available.",
        )
        .to_owned()
    })?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bin = bin.canonicalize().map_err(|e| e.to_string())?;
    // systemd interprets specifiers and environment variables in ExecStart.
    if [&exe, &bin]
        .iter()
        .any(|p| p.to_string_lossy().contains(['%', '$', '\n', '\r']))
    {
        return Err(tr(
            "Недопустимый путь к Mecta или движку для systemd",
            "Invalid systemd path to Mecta or engine",
        )
        .into());
    }
    let mut data = serde_json::to_vec(config).map_err(|e| e.to_string())?;
    data.push(b'\n');
    if data.len() > MAX_CONFIG {
        return Err(tr(
            "Слишком большая конфигурация TUN",
            "TUN configuration too large",
        )
        .into());
    }
    let log = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(log_path)
        .map_err(|e| e.to_string())?;
    let mut child = service_command(launcher, &exe, engine, &bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("systemd-run — {e}"))?;
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    // No configuration is sent while the authorization prompt is still open.
    std::thread::spawn(move || {
        let mut marker = [0];
        if stdout.read_exact(&mut marker).is_ok() && marker == [READY] {
            let _ = tx.send(());
        }
    });
    Ok(Session {
        child,
        log_path: log_path.to_owned(),
        authorization: Some((rx, data)),
        started: Instant::now(),
        ready: false,
        elevated: true,
    })
}

/// Invoked by systemd under the caller's uid. The parent owns the write end of
/// stdin. A cancelled request sees EOF before the first line. After launch,
/// EOF on disconnect or GUI crash asks the engine to remove its routes.
pub fn run(args: &[String]) -> std::io::Result<()> {
    let [kind, path] = args else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    if super::is_root()
        || std::env::var_os("INVOCATION_ID").is_none()
        || !Path::new(path).is_absolute()
    {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let input = match kind.as_str() {
        "sing-box" => "stdin",
        "xray" => "stdin:",
        _ => return Err(std::io::ErrorKind::InvalidInput.into()),
    };
    let mut output = std::io::stdout().lock();
    output.write_all(&[READY])?;
    output.flush()?;
    drop(output);
    let mut data = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_CONFIG as u64)
        .read_until(b'\n', &mut data)?;
    if data.last() != Some(&b'\n') {
        return Ok(());
    }
    let mut child = Command::new(path)
        .args(["run", "-c", input])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()?;
    if let Err(e) = child.stdin.take().unwrap().write_all(&data) {
        terminate_child(child);
        return Err(e);
    }
    drop(data);
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = std::io::stdin().read(&mut [0]);
        let _ = tx.send(());
    });
    loop {
        if let Some(status) = child.try_wait()? {
            return Err(std::io::Error::other(format!("{} exited ({status})", kind)));
        }
        if !matches!(
            rx.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            terminate_child(child);
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tun_service_uses_caller_identity_and_only_network_admin() {
        let cmd = service_command(
            Path::new("/usr/bin/systemd-run"),
            Path::new("/opt/Mecta App/mecta"),
            Engine::Xray,
            Path::new("/opt/xray"),
        );
        let args = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(args.contains(&"--property=AmbientCapabilities=CAP_NET_ADMIN"));
        assert!(args.contains(&"--property=CapabilityBoundingSet=CAP_NET_ADMIN"));
        assert!(args.contains(&"--property=NoNewPrivileges=yes"));
        assert!(args.iter().any(|s| s.starts_with("--uid=")));
        assert!(!args.contains(&"--no-ask-password"));
        assert!(args.ends_with(&["--", "/opt/Mecta App/mecta", FLAG, "xray", "/opt/xray"]));
    }
}

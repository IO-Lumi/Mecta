//! Running process discovery for split tunneling suggestions.

use std::collections::BTreeMap;

/// One executable currently running on the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningProcess {
    /// Executable file name, such as `firefox` or `Telegram.exe`.
    pub name: String,
    /// Full executable path when the operating system exposes it.
    pub path: Option<String>,
}

impl RunningProcess {
    /// Case-insensitive substring match against the executable name or path.
    /// The query must already be lowercase.
    pub fn matches_lower(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self
                .path
                .as_deref()
                .is_some_and(|path| path.to_lowercase().contains(query))
    }
}

fn tidy(found: BTreeMap<String, RunningProcess>) -> Vec<RunningProcess> {
    let mut list: Vec<_> = found.into_values().collect();
    list.sort_by_cached_key(|process| (process.name.to_lowercase(), process.name.clone()));
    list
}

#[cfg(target_os = "linux")]
pub fn snapshot() -> Vec<RunningProcess> {
    use std::path::Path;

    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found = BTreeMap::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(pid) = file_name
            .to_str()
            .filter(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let dir = Path::new("/proc").join(pid);
        let exe = std::fs::read_link(dir.join("exe")).ok();
        let path = exe
            .as_ref()
            .map(|path| {
                let raw = path.to_string_lossy();
                raw.strip_suffix(" (deleted)").unwrap_or(&raw).to_string()
            })
            .filter(|path| !path.is_empty());
        let name = path
            .as_deref()
            .and_then(|path| Path::new(path).file_name())
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                // Kernel threads have no command line. Skip them so the
                // suggestion list contains applications and services only.
                let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
                if cmdline.is_empty() {
                    return None;
                }
                let comm = std::fs::read_to_string(dir.join("comm")).ok()?;
                let comm = comm.trim();
                (!comm.is_empty()).then(|| comm.to_string())
            });
        let Some(name) = name else {
            continue;
        };
        let key = path.as_deref().unwrap_or(&name).to_lowercase();
        found.entry(key).or_insert(RunningProcess { name, path });
    }
    tidy(found)
}

#[cfg(windows)]
pub fn snapshot() -> Vec<RunningProcess> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let mut found = BTreeMap::new();
    // SAFETY: the snapshot handle is checked and closed below, and the entry
    // buffer is initialized with its required size before enumeration.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                let name = name.trim();
                if !name.is_empty() {
                    found
                        .entry(name.to_lowercase())
                        .or_insert_with(|| RunningProcess {
                            name: name.to_string(),
                            path: None,
                        });
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    tidy(found)
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn snapshot() -> Vec<RunningProcess> {
    let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "comm="])
        .output()
    else {
        return Vec::new();
    };
    let mut found = BTreeMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let raw = line.trim();
        let name = std::path::Path::new(raw)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(raw)
            .trim();
        if !name.is_empty() {
            found
                .entry(name.to_lowercase())
                .or_insert_with(|| RunningProcess {
                    name: name.to_string(),
                    path: None,
                });
        }
    }
    tidy(found)
}

#[cfg(not(any(unix, windows)))]
pub fn snapshot() -> Vec<RunningProcess> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_name_and_path_case_insensitively() {
        let process = RunningProcess {
            name: "Firefox".into(),
            path: Some("/usr/lib/firefox/firefox".into()),
        };
        assert!(process.matches_lower(""));
        assert!(process.matches_lower("fire"));
        assert!(process.matches_lower("fox"));
        assert!(process.matches_lower("/usr/lib"));
        assert!(!process.matches_lower("chrome"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn snapshot_contains_current_process() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_string();
        let list = snapshot();
        assert!(
            list.iter().any(|process| process.name == name),
            "current process {name:?} missing from {} entries",
            list.len()
        );
    }
}

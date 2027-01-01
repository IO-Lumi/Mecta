//! Low frequency, read-only host counters. The worker has no timer of its own.
//! No request is made unless the metrics are being displayed. Disconnecting
//! the sender lets a blocked worker exit and releases its optional driver.

use std::{
    sync::mpsc::{self, Receiver, SyncSender},
    time::Instant,
};

#[cfg(any(target_os = "linux", windows))]
mod nvml;

#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Reading {
    /// Process time divided by elapsed time. One saturated logical core = 100%.
    pub cpu: Option<f64>,
    pub resident: Option<u64>,
    /// Device totals, not attribution to this process.
    pub gpu: Option<u32>,
    pub vram: Option<(u64, u64)>,
}

pub(super) struct Sensors {
    tx: SyncSender<()>,
    rx: Receiver<Reading>,
    next: f64,
    reading: Reading,
}

impl Sensors {
    pub fn spawn(adapter: String) -> Self {
        let (tx, requests) = mpsc::sync_channel(1);
        let (send, rx) = mpsc::sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("mecta-metrics".into())
            .spawn(move || {
                let gpu = Device::new(&adapter);
                let mut last = None;
                while let Ok(()) = requests.recv() {
                    let (cpu_time, resident) = process();
                    let now = Instant::now();
                    let cpu = cpu_time.and_then(|total| {
                        let (at, prev) = last.replace((now, total))?;
                        cpu_percent(now.duration_since(at).as_secs_f64(), total - prev)
                    });
                    let (gpu, vram) = gpu.read();
                    let reading = Reading {
                        cpu,
                        resident,
                        gpu: gpu.filter(|n| *n <= 100),
                        vram: vram.filter(|(used, total)| *total > 0 && used <= total),
                    };
                    if send.send(reading).is_err() {
                        break;
                    }
                }
            });
        Self {
            tx,
            rx,
            next: 0.,
            reading: Reading::default(),
        }
    }

    pub fn poll(&mut self, time: f64) -> Reading {
        if let Ok(reading) = self.rx.try_recv() {
            self.reading = reading;
        }
        if time >= self.next {
            let _ = self.tx.try_send(());
            self.next = time + 0.75;
        }
        self.reading
    }
}

fn cpu_percent(elapsed: f64, cpu: f64) -> Option<f64> {
    let ratio = 100. * cpu / elapsed;
    (elapsed > 0. && cpu >= 0. && ratio.is_finite()).then_some(ratio)
}

#[cfg(target_os = "linux")]
fn process() -> (Option<f64>, Option<u64>) {
    // CLOCK_PROCESS_CPUTIME_ID counts CPU time of all Mecta threads.
    let mut ts = std::mem::MaybeUninit::uninit();
    // SAFETY: the OS writes a timespec to ts on success only.
    let time = unsafe {
        (libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, ts.as_mut_ptr()) == 0).then(|| {
            let ts = ts.assume_init();
            ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
        })
    };
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            let line = s.lines().find_map(|line| line.strip_prefix("VmRSS:"))?;
            let mut words = line.split_ascii_whitespace();
            let kib = words.next()?.parse::<u64>().ok()?;
            (words.next()? == "kB").then_some(kib)?.checked_mul(1024)
        });
    (time, rss)
}

#[cfg(windows)]
fn process() -> (Option<f64>, Option<u64>) {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    let seconds = |f: FILETIME| {
        ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 * 1e-7
    };
    // SAFETY: this pseudo-handle always refers to our own process. Both calls
    // receive initialized writable buffers of exactly the documented sizes.
    unsafe {
        let current = GetCurrentProcess();
        let time = (GetProcessTimes(current, &mut start, &mut end, &mut kernel, &mut user) != 0)
            .then(|| seconds(kernel) + seconds(user));
        let rss = (K32GetProcessMemoryInfo(current, &mut counters, size) != 0)
            .then_some(counters.WorkingSetSize as u64);
        (time, rss)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn process() -> (Option<f64>, Option<u64>) {
    (None, None)
}

type DeviceStats = (Option<u32>, Option<(u64, u64)>);

enum Device {
    #[cfg(any(target_os = "linux", windows))]
    Nvidia(nvml::Driver),
    #[cfg(target_os = "linux")]
    Amd(std::path::PathBuf),
    Unavailable,
}

impl Device {
    fn new(adapter: &str) -> Self {
        let adapter = adapter.to_ascii_lowercase();
        #[cfg(any(target_os = "linux", windows))]
        if adapter.contains("nvidia")
            && let Some(driver) = nvml::Driver::open(&adapter)
        {
            return Self::Nvidia(driver);
        }
        #[cfg(target_os = "linux")]
        if (adapter.contains("amd") || adapter.contains("radeon"))
            && let Ok(entries) = std::fs::read_dir("/sys/class/drm")
        {
            let mut devices = entries.flatten().filter_map(|entry| {
                entry
                    .file_name()
                    .to_str()?
                    .strip_prefix("card")?
                    .parse::<u32>()
                    .ok()?;
                let path = entry.path().join("device");
                let vendor = std::fs::read_to_string(path.join("vendor")).ok()?;
                (vendor.trim() == "0x1002").then_some(path)
            });
            // Do not guess which GPU WGPU selected in a system with multiple AMD adapters.
            if let (Some(device), None) = (devices.next(), devices.next()) {
                return Self::Amd(device);
            }
        }
        Self::Unavailable
    }

    fn read(&self) -> DeviceStats {
        match self {
            #[cfg(any(target_os = "linux", windows))]
            Self::Nvidia(driver) => driver.read(),
            #[cfg(target_os = "linux")]
            Self::Amd(path) => {
                let value = |key: &str| {
                    std::fs::read_to_string(path.join(key))
                        .ok()?
                        .trim()
                        .parse::<u64>()
                        .ok()
                };
                let busy = value("gpu_busy_percent").and_then(|v| u32::try_from(v).ok());
                let memory = value("mem_info_vram_used").zip(value("mem_info_vram_total"));
                (busy, memory)
            }
            Self::Unavailable => (None, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_time_in_core_units() {
        assert_eq!(cpu_percent(2., 0.25), Some(12.5));
        assert_eq!(cpu_percent(1., 2.), Some(200.));
        assert_eq!(cpu_percent(0., 2.), None);
        assert_eq!(cpu_percent(2., -1.), None);
        assert_eq!(Device::new("llvmpipe (Vulkan)").read(), (None, None));
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn local_process_sampler() {
        let sensors = Sensors::spawn("software".into());
        for i in 0..2 {
            sensors.tx.send(()).unwrap();
            let reading = sensors
                .rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            assert!(reading.resident.is_some_and(|n| n > 0));
            assert_eq!(reading.cpu.is_some(), i == 1);
            assert!(reading.vram.is_none());
        }
    }
}

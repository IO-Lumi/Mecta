//! Optional, read-only NVIDIA device statistics. We use NVML's v1 memory
//! structure with the unversioned query and v2 initialization/enumeration.
//! <https://docs.nvidia.com/deploy/nvml-api/620/api/group__nvmlDeviceQueries.html>

use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

type Device = *mut c_void;
type Status = c_int;
type Lifecycle = unsafe extern "C" fn() -> Status;
type Count = unsafe extern "C" fn(*mut c_uint) -> Status;
type Handle = unsafe extern "C" fn(c_uint, *mut Device) -> Status;
type Name = unsafe extern "C" fn(Device, *mut c_char, c_uint) -> Status;
type UtilizationQuery = unsafe extern "C" fn(Device, *mut Utilization) -> Status;
type MemoryQuery = unsafe extern "C" fn(Device, *mut Memory) -> Status;

#[derive(Default)]
#[repr(C)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

#[derive(Default)]
#[repr(C)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

pub(super) struct Driver {
    device: Device,
    busy: UtilizationQuery,
    memory: MemoryQuery,
    shutdown: Lifecycle,
    _lib: Library,
}

#[cfg(windows)]
fn library() -> Option<Library> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WinLibrary};
    // SAFETY: restrict loading to the OS driver location, never the working directory.
    unsafe { WinLibrary::load_with_flags("nvml.dll", LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .ok()
        .map(Into::into)
}

#[cfg(target_os = "linux")]
fn library() -> Option<Library> {
    [
        "/run/opengl-driver/lib/libnvidia-ml.so.1",
        "/usr/lib/x86_64-linux-gnu/libnvidia-ml.so.1",
        "/usr/lib/aarch64-linux-gnu/libnvidia-ml.so.1",
        "/usr/lib64/libnvidia-ml.so.1",
        "/usr/lib/libnvidia-ml.so.1",
    ]
    .iter()
    .find_map(|path| {
        // SAFETY: only load system-managed driver locations, never the working directory.
        unsafe { Library::new(path) }.ok()
    })
}

impl Driver {
    pub(super) fn open(adapter: &str) -> Option<Self> {
        let lib = library()?;
        // SAFETY: the signatures and C layouts above are the public NVML ABI.
        // Look up all exports before init, retain the library alongside every
        // function pointer, and balance each successful init with one Drop.
        unsafe {
            let init = *lib.get::<Lifecycle>(b"nvmlInit_v2\0").ok()?;
            let shutdown = *lib.get::<Lifecycle>(b"nvmlShutdown\0").ok()?;
            let count = *lib.get::<Count>(b"nvmlDeviceGetCount_v2\0").ok()?;
            let handle = *lib.get::<Handle>(b"nvmlDeviceGetHandleByIndex_v2\0").ok()?;
            let name = *lib.get::<Name>(b"nvmlDeviceGetName\0").ok()?;
            let busy = *lib
                .get::<UtilizationQuery>(b"nvmlDeviceGetUtilizationRates\0")
                .ok()?;
            let memory = *lib.get::<MemoryQuery>(b"nvmlDeviceGetMemoryInfo\0").ok()?;
            if init() != 0 {
                return None;
            }
            let mut driver = Self {
                device: std::ptr::null_mut(),
                busy,
                memory,
                shutdown,
                _lib: lib,
            };
            let mut n = 0;
            if count(&mut n) != 0 {
                return None;
            }
            let gpu = adapter.rsplit_once(" (").map_or(adapter, |(name, _)| name);
            for i in 0..n {
                let mut device = std::ptr::null_mut();
                let mut bytes = [0u8; 128];
                if handle(i, &mut device) != 0
                    || device.is_null()
                    || name(device, bytes.as_mut_ptr().cast(), bytes.len() as c_uint) != 0
                {
                    continue;
                }
                let Ok(description) = CStr::from_bytes_until_nul(&bytes) else {
                    continue;
                };
                if description.to_bytes().eq_ignore_ascii_case(gpu.as_bytes()) {
                    // Identical model names cannot be disambiguated by this renderer.
                    if !driver.device.is_null() {
                        return None;
                    }
                    driver.device = device;
                }
            }
            (!driver.device.is_null()).then_some(driver)
        }
    }

    pub(super) fn read(&self) -> super::DeviceStats {
        let mut usage = Utilization::default();
        let mut ram = Memory::default();
        // SAFETY: the handle came from this still-live NVML instance and
        // both pointers reference writable structures of the correct ABI.
        unsafe {
            let busy = ((self.busy)(self.device, &mut usage) == 0).then_some(usage.gpu);
            let vram = ((self.memory)(self.device, &mut ram) == 0).then_some((ram.used, ram.total));
            (busy, vram)
        }
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: only constructed after init succeeded. Library is still alive.
        unsafe {
            (self.shutdown)();
        }
    }
}

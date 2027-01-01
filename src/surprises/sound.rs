//! Short, non-musical foley generated for individual gestures. One shot at a
//! time, with no device, buffers or worker kept around between interactions.
use std::sync::atomic::{AtomicBool, Ordering};

static BUSY: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
const RATE: u32 = 24000;
const COUNT: usize = (RATE / 5) as usize;

#[derive(Clone, Copy)]
pub(super) enum Sound {
    Drop,
    Tap,
    Shimmer,
    Sand,
}

pub(super) fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

pub(super) fn play(effect: Sound) {
    if BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    if std::thread::Builder::new()
        .name("mecta-foley".into())
        .spawn(move || {
            let samples = synth(effect);
            FAILED.store(!output(&samples), Ordering::Relaxed);
            BUSY.store(false, Ordering::Release);
        })
        .is_err()
    {
        FAILED.store(true, Ordering::Relaxed);
        BUSY.store(false, Ordering::Release);
    }
}

fn synth(effect: Sound) -> Vec<i16> {
    use std::f32::consts::TAU;
    let mut noise = 0xc018_112b_u32;
    let mut low = 0.;
    let mut phase = 0.;
    (0..COUNT)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let sample = (noise >> 8) as f32 / 8388608. - 1.;
            low += (sample - low) * 0.19;
            let signal = match effect {
                Sound::Drop => {
                    phase += TAU * (250. + 1270. * (1. - (-t * 29.).exp())) / RATE as f32;
                    (phase.sin() + 0.18 * sample) * (-31. * t).exp()
                }
                Sound::Tap => (0.8 * sample + (TAU * 364.2 * t).sin()) * (-103. * t).exp(),
                Sound::Shimmer => {
                    let b = t * TAU;
                    ((b * 1421.6).sin() * 0.72
                        + (b * 2460.2).sin() * 0.41
                        + 0.13 * (b * 3249.).sin())
                        * (-22. * t).exp()
                }
                Sound::Sand => low * (0.39 + 0.61 * (TAU * t * 3.).sin().abs()) * (-15. * t).exp(),
            };
            (signal * 4200. * (t * 800.).min(1.) * ((0.2 - t) * 75.).min(1.)) as i16
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn output(samples: &[i16]) -> bool {
    use libloading::Library;
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::ptr::{null, null_mut};
    #[repr(C)]
    struct Spec {
        format: c_int,
        rate: u32,
        channels: u8,
    }
    type New = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        c_int,
        *const c_char,
        *const c_char,
        *const Spec,
        *const c_void,
        *const c_void,
        *mut c_int,
    ) -> *mut c_void;
    type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
    type Drain = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
    type Free = unsafe extern "C" fn(*mut c_void);

    // Use only the local PulseAudio/PipeWire socket, even when the session
    // has a remote sound server configured.
    let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") else {
        return false;
    };
    if !dir.starts_with('/') || dir.contains(char::is_whitespace) {
        return false;
    }
    let Ok(socket) = CString::new(format!("unix:{dir}/pulse/native")) else {
        return false;
    };
    let spec = Spec {
        format: if cfg!(target_endian = "little") { 3 } else { 4 },
        rate: RATE,
        channels: 1,
    };

    // SAFETY: ABI of pulse/simple.h and pa_sample_spec in pulse/sample.h.
    // Every symbol is resolved before opening the stream. The library and
    // samples outlive all synchronous calls. Never retain the stream pointer.
    unsafe {
        let Some(lib) = [
            "libpulse-simple.so.0",
            "/run/current-system/sw/lib/libpulse-simple.so.0",
        ]
        .iter()
        .find_map(|name| Library::new(name).ok()) else {
            return false;
        };
        let (Ok(new), Ok(write), Ok(drain), Ok(free)) = (
            lib.get::<New>(b"pa_simple_new\0"),
            lib.get::<Write>(b"pa_simple_write\0"),
            lib.get::<Drain>(b"pa_simple_drain\0"),
            lib.get::<Free>(b"pa_simple_free\0"),
        ) else {
            return false;
        };
        let stream = new(
            socket.as_ptr(),
            c"Mecta".as_ptr(),
            1,
            null(),
            c"Artwork".as_ptr(),
            &spec,
            null(),
            null(),
            null_mut(),
        );
        if stream.is_null() {
            return false;
        }
        let ok = write(
            stream,
            samples.as_ptr().cast(),
            std::mem::size_of_val(samples),
            null_mut(),
        ) >= 0
            && drain(stream, null_mut()) >= 0;
        free(stream);
        ok
    }
}

#[cfg(windows)]
fn output(samples: &[i16]) -> bool {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(data: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    let n = std::mem::size_of_val(samples) as u32;
    let mut data = Vec::with_capacity(n as usize + 44);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(n + 36).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    data.extend_from_slice(&RATE.to_le_bytes());
    data.extend_from_slice(&(RATE * 2).to_le_bytes());
    data.extend_from_slice(b"\x02\0\x10\0data");
    data.extend_from_slice(&n.to_le_bytes());
    for pcm in samples {
        data.extend_from_slice(&pcm.to_le_bytes());
    }
    // SAFETY: a complete PCM WAV retained until synchronous PlaySoundW
    // returns. SND_MEMORY | SND_NODEFAULT | SND_NOSTOP.
    unsafe { PlaySoundW(data.as_ptr().cast(), std::ptr::null_mut(), 0x16) != 0 }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn output(_: &[i16]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_foley() {
        let bank = [Sound::Drop, Sound::Tap, Sound::Shimmer, Sound::Sand].map(synth);
        for (i, wave) in bank.iter().enumerate() {
            assert_eq!(wave.len(), COUNT);
            assert!(wave.iter().any(|x| x.unsigned_abs() > 200));
            assert!(wave.iter().all(|x| x.unsigned_abs() < 8500));
            assert_eq!(wave[0], 0);
            assert!(wave.last().unwrap().abs() <= 2);
            assert!(!bank[..i].contains(wave));
        }
    }
}

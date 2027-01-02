//! JNI calls from the SurfaceView render thread and the separate VPN worker.
use crate::Phone;
use jni_sys::{JNIEnv, jbyteArray, jclass, jobject};
use ndk::native_window::NativeWindow;
use rust_glass::{android::AndroidSurface, input::Event, vec2};
use std::{
    cell::RefCell,
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::Mutex,
};

static DATA_DIR: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());
fn set_error(message: String) {
    if let Ok(mut slot) = LAST_ERROR.lock() {
        *slot = message;
    }
}

#[derive(Default)]
struct Display {
    phone: Option<Phone>,
    surface: Option<AndroidSurface>,
    events: Vec<Event>,
    leave: u8,
    next: f64,
}
thread_local! { static DISPLAY:RefCell<Display>=RefCell::default(); }

// All byte arrays are non-null, local references from this JNI call. Use
// UTF-8 bytes rather than JNI modified UTF-8 so supplementary glyphs survive.
unsafe fn bytes(env: *mut JNIEnv, array: jbyteArray) -> Vec<u8> {
    unsafe {
        let f = &**env;
        let len = f.GetArrayLength.unwrap()(env, array);
        let mut data = vec![0u8; len as usize];
        if len > 0 {
            f.GetByteArrayRegion.unwrap()(env, array, 0, len, data.as_mut_ptr().cast());
        }
        data
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn Java_io_lumi_mecta_MainActivity_attach(
    env: *mut JNIEnv,
    _: jclass,
    surface: jobject,
    path: jbyteArray,
) -> i32 {
    // SurfaceHolder keeps the Java surface valid until detach. NativeWindow
    // takes its own reference, transferred to wgpu.
    let Some(window) = (unsafe { NativeWindow::from_surface(env, surface) }) else {
        set_error("NativeWindow::from_surface failed".into());
        return 0;
    };
    let Ok(dir) = String::from_utf8(unsafe { bytes(env, path) }) else {
        set_error("invalid data directory".into());
        return 0;
    };
    if let Ok(mut slot) = DATA_DIR.lock() {
        *slot = Some(dir.clone().into());
    }
    std::panic::catch_unwind(|| {
        DISPLAY.with_borrow_mut(|d| {
            d.surface = None;
            let phone = d.phone.get_or_insert_with(|| Phone::open(dir.into()));
            let want_vulkan = phone.data.prefs.effects.vulkan;
            match AndroidSurface::new_prefer(window, phone, want_vulkan) {
                Ok((surface, used_vulkan)) => {
                    d.surface = Some(surface);
                    if want_vulkan && !used_vulkan {
                        phone.data.prefs.effects.vulkan = false;
                        phone.notice = "Vulkan недоступен — включён OpenGL ES".into();
                        phone.save();
                    } else if !want_vulkan && used_vulkan {
                        phone.data.prefs.effects.vulkan = true;
                        phone.notice = "OpenGL ES недоступен — включён Vulkan".into();
                        phone.save();
                    }
                    set_error(String::new());
                    1
                }
                Err(e) => {
                    phone.notice = format!("Не удалось создать графическую поверхность: {e}");
                    set_error(e);
                    0
                }
            }
        })
    })
    .unwrap_or_else(|p| {
        set_error(format!(
            "panic: {}",
            rust_glass::android::panic_message(p.as_ref())
        ));
        0
    })
}

#[unsafe(no_mangle)]
unsafe extern "system" fn Java_io_lumi_mecta_MainActivity_errorText(
    env: *mut JNIEnv,
    _: jclass,
) -> jbyteArray {
    let text = LAST_ERROR.lock().map(|s| s.clone()).unwrap_or_default();
    if text.is_empty() {
        return std::ptr::null_mut();
    }
    let raw = text.as_bytes();
    unsafe {
        let f = &**env;
        let data = f.NewByteArray.unwrap()(env, raw.len() as i32);
        if !data.is_null() {
            f.SetByteArrayRegion.unwrap()(env, data, 0, raw.len() as i32, raw.as_ptr().cast());
        }
        data
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_lumi_mecta_MainActivity_detach(_: *mut JNIEnv, _: jclass) {
    DISPLAY.with_borrow_mut(|d| {
        d.surface = None;
        d.events.clear();
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_lumi_mecta_MainActivity_touch(
    _: *mut JNIEnv,
    _: jclass,
    kind: i32,
    x: f32,
    y: f32,
) {
    DISPLAY.with_borrow_mut(|d| {
        let p = Event::PointerMoved(vec2(x, y));
        // A tap gets two frames for the deferred release to settle before the
        // pointer leaves. Scroll and PointerLeft (kind 5) are explicit and
        // must not schedule a second leave event.
        d.leave = if kind == 1 { 2 } else { 0 };
        match kind {
            0 => d.events.extend([p, Event::PointerDown]),
            1 => d.events.extend([p, Event::PointerUp]),
            2 => d.events.push(p),
            3 => d.events.push(Event::PointerCancel),
            4 => d.events.push(Event::Scroll(vec2(0., x))),
            5 => d.events.push(Event::PointerLeft),
            _ => {}
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "system" fn Java_io_lumi_mecta_MainActivity_message(
    env: *mut JNIEnv,
    _: jclass,
    code: i32,
    text: jbyteArray,
) {
    let data = unsafe { bytes(env, text) };
    DISPLAY.with_borrow_mut(|d| {
        if let Some(app) = &mut d.phone {
            app.message(code, &String::from_utf8_lossy(&data));
            d.next = 0.;
        }
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_lumi_mecta_MainActivity_draw(
    _: *mut JNIEnv,
    _: jclass,
    w: i32,
    h: i32,
    scale: f32,
    time: f64,
) -> i32 {
    std::panic::catch_unwind(|| {
        DISPLAY.with_borrow_mut(|d| {
            let (Some(surface), Some(phone)) = (&mut d.surface, &mut d.phone) else {
                return -1;
            };
            if d.events.is_empty() && time + 0.001 < d.next {
                return 0;
            }
            let wait = surface.frame(
                phone,
                [w.max(0) as u32, h.max(0) as u32],
                scale,
                time,
                &d.events,
            );
            let fps = surface.ctx.frame_limit;
            d.next = if fps == 0 {
                time
            } else {
                time + 1. / fps as f64
            };
            d.events.clear();
            if d.leave > 0 {
                d.leave -= 1;
                if d.leave == 0 {
                    d.events.push(Event::PointerLeft);
                }
                return 0;
            }
            wait
        })
    })
    .unwrap_or_else(|p| {
        set_error(format!(
            "draw panic: {}",
            rust_glass::android::panic_message(p.as_ref())
        ));
        -2
    })
}

#[unsafe(no_mangle)]
unsafe extern "system" fn Java_io_lumi_mecta_MainActivity_action(
    env: *mut JNIEnv,
    _: jclass,
) -> jbyteArray {
    let Some(cmd) = DISPLAY.with_borrow_mut(|d| d.phone.as_mut()?.action.take()) else {
        return std::ptr::null_mut();
    };
    let raw = cmd.to_string();
    unsafe {
        let f = &**env;
        let data = f.NewByteArray.unwrap()(env, raw.len() as i32);
        if !data.is_null() {
            f.SetByteArrayRegion.unwrap()(env, data, 0, raw.len() as i32, raw.as_ptr().cast());
        }
        data
    }
}

static CHILD: Mutex<Option<Child>> = Mutex::new(None);
fn stop(child: &mut Option<Child>) {
    if let Some(mut core) = child.take() {
        let _ = core.kill();
        let _ = core.wait();
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn Java_io_lumi_mecta_Tunnel_core(
    env: *mut JNIEnv,
    _: jclass,
    fd: i32,
    lib: jbyteArray,
    config: jbyteArray,
) -> i32 {
    let Ok(mut child) = CHILD.lock() else {
        return 0;
    };
    if fd == -1 {
        stop(&mut child);
        return 0;
    }
    if fd == -2 {
        if let Some(c) = child.as_mut()
            && matches!(c.try_wait(), Ok(None))
        {
            return 1;
        }
        stop(&mut child);
        if LAST_ERROR.lock().is_ok_and(|s| s.is_empty()) {
            set_error("Xray завершился. Проверьте конфигурацию сервера и разрешение VPN.".into());
        }
        return 0;
    }
    if (fd < 3 && fd != -3) || child.is_some() {
        return 0;
    }
    set_error(String::new());
    let Ok(path) = String::from_utf8(unsafe { bytes(env, lib) }) else {
        return 0;
    };
    let raw = unsafe { bytes(env, config) };
    let mut cmd = Command::new(&path);
    cmd.args(["run", "-format", "json", "-config", "stdin:"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if fd >= 3 {
        cmd.env("xray.tun.fd", fd.to_string());
    }
    // Only the child inherits the VPN descriptor. VpnService keeps its own
    // close-on-exec copy. No configuration is placed on disk or in argv.
    unsafe {
        let parent = libc::getpid();
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0
                || (fd >= 3 && libc::fcntl(fd, libc::F_SETFD, 0) < 0)
            {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let mut process = match cmd.spawn() {
        Ok(process) => process,
        Err(err) => {
            set_error(format!("xray spawn failed: {err}"));
            return 0;
        }
    };
    let sent = process
        .stdin
        .take()
        .is_some_and(|mut input| input.write_all(&raw).is_ok());
    if let Some(stderr) = process.stderr.take() {
        let _=std::thread::Builder::new().name("core-error".into()).spawn(move||{
            let mut diagnostic=String::new();
            let _=stderr.take(32*1024).read_to_string(&mut diagnostic);
            if diagnostic.is_empty(){return;}
            // Return fixed messages, keeping URLs, tokens and config fragments private.
            let message=if diagnostic.contains("address already in use"){
                "Порт занят другим приложением. Измените локальный порт в настройках."
            }else if diagnostic.contains("permission denied"){
                "Android запретил запуск ядра или доступ к VPN. Проверьте разрешение и установку приложения."
            }else if diagnostic.contains("config"){
                "Xray не принял конфигурацию. Обновите подписку или выберите другой сервер."
            }else{"Не удалось запустить Xray. Проверьте сервер и разрешение VPN."};
            set_error(message.into());
        });
    }
    *child = Some(process);
    if !sent {
        stop(&mut child);
    }
    i32::from(sent)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_lumi_mecta_MainActivity_capture(_: *mut JNIEnv, _: jclass) -> i32 {
    DISPLAY.with_borrow(|d| i32::from(d.phone.as_ref().is_some_and(|p| p.eggs.is_open())))
}

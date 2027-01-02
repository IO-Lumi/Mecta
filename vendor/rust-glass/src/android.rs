//! Android host for a SurfaceView. Own the native window until wgpu drops
//! its surface. Call from one render thread, releasing on surfaceDestroyed.
use crate::{
    App, Context, FrameInfo,
    app::run_ui,
    gpu::{Gpu, Renderer},
    input::Event,
    vec2,
};
use ndk::native_window::NativeWindow;
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};

struct Window(NativeWindow);
impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}
impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}

/// Vulkan renderer attached to one Android surface generation.
pub struct AndroidSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
    info: FrameInfo,
    /// UI state for this window.
    pub ctx: Context,
}

/// Extract the human-readable message from a caught panic payload.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

impl AndroidSurface {
    /// Create a new context after Android creates the surface.
    /// Uses OpenGL ES by default.
    pub fn new(window: NativeWindow, app: &mut dyn App) -> Result<Self, String> {
        Self::new_prefer(window, app, false).map(|(surface, _)| surface)
    }

    /// Create a new context. When `vulkan` is true, tries Vulkan first and
    /// falls back to OpenGL ES on failure. Returns the surface and whether
    /// Vulkan was actually used.
    pub fn new_prefer(
        window: NativeWindow,
        app: &mut dyn App,
        vulkan: bool,
    ) -> Result<(Self, bool), String> {
        let w = window.width().max(1) as u32;
        let h = window.height().max(1) as u32;
        let (first, first_vulkan, second, second_vulkan) = if vulkan {
            (wgpu::Backends::VULKAN, true, wgpu::Backends::GL, false)
        } else {
            (wgpu::Backends::GL, false, wgpu::Backends::VULKAN, true)
        };
        let label = |vulkan: bool| if vulkan { "Vulkan" } else { "OpenGL ES" };
        let mut errors = Vec::new();

        let mut attempt = |backends| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Self::try_new(&window, app, w, h, backends)
            }))
            .unwrap_or_else(|p| Err(format!("panic: {}", panic_message(p.as_ref()))))
        };

        match attempt(first) {
            Ok(surface) => return Ok((surface, first_vulkan)),
            Err(e) => errors.push(format!("{}: {e}", label(first_vulkan))),
        }

        match attempt(second) {
            Ok(surface) => Ok((surface, second_vulkan)),
            Err(e) => {
                errors.push(format!("{}: {e}", label(second_vulkan)));
                Err(errors.join("\n"))
            }
        }
    }

    fn try_new(
        window: &NativeWindow,
        app: &mut dyn App,
        w: u32,
        h: u32,
        backends: wgpu::Backends,
    ) -> Result<Self, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        if cfg!(not(debug_assertions)) {
            desc.flags = wgpu::InstanceFlags::empty();
        }
        let instance = wgpu::Instance::new(desc.with_env());
        let surface = instance
            .create_surface(Window(window.clone()))
            .map_err(|e| format!("create_surface: {e}"))?;
        let gpu = Gpu::new(instance, Some(&surface), true).map_err(|e| format!("device: {e}"))?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let mut config = surface
            .get_default_config(&gpu.adapter, w, h)
            .ok_or_else(|| format!("no default surface config (formats: {:?})", caps.formats))?;
        config.format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or_else(|| {
                caps.formats.iter().copied().find(|f| {
                    matches!(
                        f,
                        wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba8UnormSrgb
                    )
                })
            })
            .ok_or_else(|| format!("no surface format (formats: {:?})", caps.formats))?;
        config.desired_maximum_frame_latency = 2;

        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            surface.configure(&gpu.device, &config);
            let renderer = Renderer::new(&gpu, config.format);
            let mut ctx = Context::new();
            ctx.adapter = gpu.describe();
            app.setup(&mut ctx);
            (renderer, ctx)
        }));
        let validation = pollster::block_on(scope.pop());
        let (renderer, ctx) = built.map_err(|p| format!("panic: {}", panic_message(p.as_ref())))?;
        if let Some(err) = validation {
            return Err(format!("GPU validation: {err}"));
        }
        Ok(Self { surface, config, gpu, renderer, ctx, info: FrameInfo::default() })
    }

    /// Present one vsync. Return milliseconds to the requested wake, zero for
    /// next vsync, or -1 to sleep until the next platform event.
    pub fn frame(
        &mut self,
        app: &mut dyn App,
        size: [u32; 2],
        density: f32,
        time: f64,
        events: &[Event],
    ) -> i32 {
        let [w, h] = size;
        if w == 0 || h == 0 {
            return -1;
        }
        if (w, h) != (self.config.width, self.config.height) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        let stats = self.renderer.poll_stats();
        self.ctx.apply_stats(stats);
        let start = std::time::Instant::now();
        run_ui(&mut self.ctx, app, &self.info, vec2(w as f32, h as f32) / density, density, time, events);
        self.info.ui_ms = start.elapsed().as_secs_f32() * 1000.;
        self.renderer.set_quality(self.ctx.quality);
        for u in self.ctx.uploads.drain(..) {
            let id = self.renderer.add_image(u.w, u.h, &u.rgba);
            debug_assert_eq!(id, u.id);
        }
        for id in self.ctx.removed_images.drain(..) {
            self.renderer.remove_image(id);
        }
        self.renderer.upload_atlas(&mut self.ctx.text);
        use wgpu::CurrentSurfaceTexture as C;
        let frame = match self.surface.get_current_texture() {
            C::Success(t) => t,
            C::Suboptimal(t) => {
                self.config.width = 0;
                t
            }
            C::Lost | C::Outdated => {
                self.config.width = 0;
                return 16;
            }
            _ => return 100,
        };
        let view = frame.texture.create_view(&Default::default());
        self.renderer.render(&self.ctx.paint.data, &view, w, h);
        self.gpu.queue.present(frame);
        self.info.gpu = self.renderer.frame_stats;
        if let Some(error) = self.renderer.take_shader_error() {
            self.ctx.shader_error = Some(error);
        }
        if self.ctx.wants_repaint() {
            0
        } else {
            self.ctx.repaint_deadline().map_or(-1, |t| ((t - time) * 1000.).ceil().max(0.) as i32)
        }
    }
}

//! The shared, embedded app icon, optional illustrations and local details.
use crate::i18n::tr;
use rust_glass::prelude::*;
use std::time::Duration;

const LOGO_PNG: &[u8] = include_bytes!("../logo.png");
const MAX_SVG_EDGE: f32 = 1400.0;
const MAX_LOGO_EDGE: u32 = 256;
pub type Pixels = Result<(u32, u32, Vec<u8>), String>;

#[derive(Default)]
pub struct BrandAssets {
    pub logo: Option<ImageId>,
    pub hwid: Option<Result<String, String>>,
    pending: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
}

impl BrandAssets {
    pub fn ensure_about(&mut self, ctx: &mut Context) {
        if self.hwid.is_some() {
            return;
        }
        let rx = self.pending.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let wake = ctx.waker();
            std::thread::spawn(move || {
                let _ = tx.send(crate::subscription::hwid());
                if let Some(w) = wake {
                    w.wake();
                }
            });
            rx
        });
        let result = match rx.try_recv() {
            Ok(data) => data,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if ctx.waker().is_none() {
                    ctx.request_repaint_after(Duration::from_millis(32));
                }
                return;
            }
            Err(_) => Err(tr("Не удалось открыть сведения", "Could not load details").into()),
        };
        self.pending = None;
        self.hwid = Some(result);
        ctx.request_relayout();
    }
}

/// Decodes the embedded PNG and scales it down for the GPU texture.
pub fn decode_logo() -> Result<(u32, u32, Vec<u8>), String> {
    let decoded = image::load_from_memory(LOGO_PNG).map_err(|err| err.to_string())?;
    let rgba = decoded.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Err(tr("пустое изображение", "empty image").into());
    }
    let scaled = if w.max(h) > MAX_LOGO_EDGE {
        let scale = MAX_LOGO_EDGE as f32 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::CatmullRom)
    } else {
        rgba
    };
    let (width, height) = scaled.dimensions();
    Ok((width, height, scaled.into_raw()))
}

/// Parses and rasterizes SVG text into straight-alpha RGBA pixels.
pub fn render_svg(source: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(source, &options).map_err(|err| err.to_string())?;
    let size = tree.size();
    let sw = size.width().max(1.0);
    let sh = size.height().max(1.0);
    let scale = (MAX_SVG_EDGE / sw.max(sh)).clamp(0.05, 4.0);
    let width = (sw * scale).round().clamp(1.0, 4096.0) as u32;
    let height = (sh * scale).round().clamp(1.0, 4096.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| tr("не удалось создать холст", "could not create canvas").to_string())?;
    {
        let mut target = pixmap.as_mut();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut target,
        );
    }
    let mut rgba = pixmap.take();
    // tiny-skia stores premultiplied alpha; textures expect straight alpha.
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    Ok((width, height, rgba))
}

/// Horizontal offset of the shaking app name. Clicking starts a short damped
/// shake; `calm` disables it when reduced motion is requested.
pub fn shake_offset(ui: &mut Ui, id: Id, clicked: bool, calm: bool) -> f32 {
    if calm {
        return 0.0;
    }
    let now = ui.ctx.motion.time;
    let mut started: f64 = ui.ctx.get(id.with("shake-start"));
    if clicked {
        started = now;
        ui.ctx.set(id.with("shake-start"), started);
    }
    if started <= 0.0 {
        return 0.0;
    }
    let elapsed = now - started;
    const DURATION: f64 = 0.62;
    if elapsed < 0.0 || elapsed >= DURATION {
        ui.ctx.set(id.with("shake-start"), 0.0f64);
        return 0.0;
    }
    ui.ctx.request_repaint_after(Duration::from_millis(16));
    let t = elapsed as f32;
    let decay = (-7.5 * t).exp();
    7.0 * (t * 64.0).sin() * decay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_illustration_and_logo_decode() {
        let (w, h, rgba) =
            render_svg(include_str!("../assets/horizon.svg")).expect("illustration renders");
        assert!(w > 200 && h > 60);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        assert!(
            rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
            "illustration is not empty"
        );
        let (lw, lh, logo) = decode_logo().expect("logo decodes");
        assert!(lw > 0 && lh > 0);
        assert_eq!(logo.len(), (lw * lh * 4) as usize);
    }

    #[test]
    fn malformed_svg_is_rejected() {
        assert!(render_svg("<svg").is_err());
        let (w, h, rgba) = render_svg(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#FF8000"/></svg>"##,
        )
        .expect("custom svg renders");
        // Small artwork is rasterized at 4× for crisp HiDPI drawing.
        assert_eq!((w, h), (160, 80));
        assert_eq!(&rgba[..4], &[0xFF, 0x80, 0x00, 0xFF]);
    }
}

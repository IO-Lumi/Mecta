//! Brand artwork for the About block: the app logo, the custom SVG banner
//! and the shake animation of the app name.

use std::path::PathBuf;
use std::time::Duration;

use rust_glass::prelude::*;

use crate::i18n::tr;
use crate::state::config_dir;

/// Built-in banner used when no custom `about.svg` is found.
pub const TEMPLATE_SVG: &str = include_str!("../about.svg");
/// App icon shipped with the binary.
const LOGO_PNG: &[u8] = include_bytes!("../logo.png");
/// Name of the custom banner file looked up in the working and config folders.
pub const SVG_FILE_NAME: &str = "about.svg";
/// Longest edge of the rendered SVG texture, in pixels.
const MAX_SVG_EDGE: f32 = 1400.0;
/// Longest edge of the uploaded app logo, in pixels.
const MAX_LOGO_EDGE: u32 = 192;

/// An SVG rasterized and uploaded to the GPU. The banner is no longer drawn
/// in the About card, but custom artwork is still parsed and kept ready.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct LoadedSvg {
    /// Texture handle from [`Context::add_image`].
    pub image: ImageId,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

#[allow(dead_code)]
impl LoadedSvg {
    /// Width divided by height.
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }
}

/// Where the banner came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SvgSource {
    /// Built-in template from `about.svg` next to the sources.
    #[default]
    Template,
    /// A file from the working folder, the config folder or `MECTA_ABOUT_SVG`.
    Custom,
}

/// Artwork shown in the About block.
#[derive(Default)]
pub struct BrandAssets {
    /// Whether [`Self::load`] has run.
    pub loaded: bool,
    /// The app icon, if it decoded.
    pub logo: Option<ImageId>,
    /// The rasterized banner, if it rendered.
    pub svg: Option<LoadedSvg>,
    /// Where the banner came from.
    pub svg_source: SvgSource,
    /// The custom banner file that was picked up, if any.
    pub svg_path: Option<PathBuf>,
    /// Why a custom banner could not be shown, if it failed.
    pub svg_error: Option<String>,
}

impl BrandAssets {
    /// Decodes the logo and renders the SVG banner once at startup.
    pub fn load(ctx: &mut Context) -> Self {
        let mut assets = Self { loaded: true, ..Self::default() };
        match decode_logo() {
            Ok((width, height, rgba)) => {
                assets.logo = Some(ctx.add_image(width, height, rgba));
            }
            Err(err) => eprintln!("mecta: logo.png: {err}"),
        }

        let mut custom_ok = false;
        if let Some((path, source)) = find_custom_svg() {
            match render_svg(&source) {
                Ok((width, height, rgba)) => {
                    assets.svg = Some(LoadedSvg {
                        image: ctx.add_image(width, height, rgba),
                        width,
                        height,
                    });
                    assets.svg_source = SvgSource::Custom;
                    assets.svg_path = Some(path);
                    custom_ok = true;
                }
                Err(err) => {
                    let message = format!("{}: {err}", path.display());
                    eprintln!("mecta: about.svg: {message}");
                    assets.svg_error = Some(message);
                }
            }
        }
        if !custom_ok {
            match render_svg(TEMPLATE_SVG) {
                Ok((width, height, rgba)) => {
                    assets.svg = Some(LoadedSvg {
                        image: ctx.add_image(width, height, rgba),
                        width,
                        height,
                    });
                }
                Err(err) => eprintln!("mecta: built-in about.svg: {err}"),
            }
        }
        assets
    }
}

/// Finds a user-provided `about.svg`: the `MECTA_ABOUT_SVG` path, then
/// `about.svg` in the working folder, then in the config folder. A file with
/// the built-in template text is not treated as custom.
fn find_custom_svg() -> Option<(PathBuf, String)> {
    let mut candidates = Vec::new();
    if let Ok(path) = std::env::var("MECTA_ABOUT_SVG") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    candidates.push(PathBuf::from(SVG_FILE_NAME));
    candidates.push(config_dir().join(SVG_FILE_NAME));
    for path in candidates {
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(text) if !is_template(&text) => return Some((path, text)),
                Ok(_) => {}
                Err(err) => {
                    eprintln!("mecta: about.svg: {}: {err}", path.display());
                }
            }
        }
    }
    None
}

/// Whether `source` is just the built-in template (line endings ignored).
fn is_template(source: &str) -> bool {
    source.replace("\r\n", "\n").trim() == TEMPLATE_SVG.replace("\r\n", "\n").trim()
}

/// Decodes the embedded PNG and scales it down for the GPU texture.
fn decode_logo() -> Result<(u32, u32, Vec<u8>), String> {
    let decoded = image::load_from_memory(LOGO_PNG).map_err(|err| err.to_string())?;
    let rgba = decoded.to_rgba8();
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
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    Ok((width, height, rgba))
}

/// Draws `svg` inside `area`, centered and scaled to fit without stretching.
/// Returns the rectangle it occupied.
#[allow(dead_code)]
pub fn draw_svg(ui: &mut Ui, svg: &LoadedSvg, area: Rect, corner: f32) -> Rect {
    let aspect = svg.aspect();
    let mut width = area.width();
    let mut height = width / aspect;
    if height > area.height() {
        height = area.height();
        width = height * aspect;
    }
    let out = Rect::from_center_size(area.center(), vec2(width, height));
    {
        let mut p = ui.painter();
        p.shadow(out.translate(vec2(0.0, 3.0)), corner, 12.0, Color::black(0.28));
        p.image(out, corner, svg.image, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        p.stroke(out, corner, 1.0, Color::white(0.20));
    }
    out
}

/// Horizontal offset of the shaking app name. Clicking starts a short damped
/// shake; `calm` disables it when reduced motion is requested.
pub fn shake_offset(ui: &mut Ui, id: Id, clicked: bool, calm: bool) -> f32 {
    if calm {
        return 0.0;
    }
    let now = ui.ctx.time;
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
    fn embedded_template_and_logo_decode() {
        let (w, h, rgba) = render_svg(TEMPLATE_SVG).expect("template renders");
        assert!(w > 200 && h > 60);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        assert!(rgba.chunks_exact(4).any(|px| px[3] > 0), "template is not empty");
        let (lw, lh, logo) = decode_logo().expect("logo decodes");
        assert!(lw > 0 && lh > 0);
        assert_eq!(logo.len(), (lw * lh * 4) as usize);
    }

    #[test]
    fn template_is_recognized_and_bad_svg_is_rejected() {
        assert!(is_template(TEMPLATE_SVG));
        let crlf = TEMPLATE_SVG.replace("\r\n", "\n").replace('\n', "\r\n");
        assert!(is_template(&crlf));
        assert!(!is_template("<svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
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

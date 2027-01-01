//! Window background: gradient, solid color, a user-picked photo or a live field.

use std::path::{Path, PathBuf};

use image::ImageReader;
use image::imageops::FilterType;
use rust_glass::paint::Painter;
use rust_glass::prelude::*;

use crate::i18n::{self, tr};
use crate::state::{BackgroundMode, UiPrefs};

/// File extensions accepted by the photo picker.
pub const PHOTO_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Longest edge of an uploaded photo, in pixels. Bigger photos are scaled down
/// before they reach the GPU.
const MAX_PHOTO_EDGE: u32 = 2560;

/// A ready-made gradient offered in Settings.
pub struct GradientPreset {
    /// Human readable name.
    pub name: &'static str,
    /// Top-left color, `0xRRGGBB`.
    pub from: u32,
    /// Bottom-right color, `0xRRGGBB`.
    pub to: u32,
}

impl GradientPreset {
    /// Human readable name in the active language.
    pub fn localized_name(&self) -> &'static str {
        match self.name {
            "Аврора" => tr("Аврора", "Aurora"),
            "Закат" => tr("Закат", "Sunset"),
            "Океан" => tr("Океан", "Ocean"),
            "Лес" => tr("Лес", "Forest"),
            "Ирис" => tr("Ирис", "Iris"),
            "Графит" => tr("Графит", "Graphite"),
            other => other,
        }
    }
}

/// Gradients shown as chips in Settings. The first one is the default.
pub const GRADIENTS: [GradientPreset; 6] = [
    GradientPreset {
        name: "Аврора",
        from: 0x0A1233,
        to: 0x5B21B6,
    },
    GradientPreset {
        name: "Закат",
        from: 0x2D0B3E,
        to: 0xC2410C,
    },
    GradientPreset {
        name: "Океан",
        from: 0x041C2C,
        to: 0x0E7490,
    },
    GradientPreset {
        name: "Лес",
        from: 0x061F17,
        to: 0x047857,
    },
    GradientPreset {
        name: "Ирис",
        from: 0x1E1B4B,
        to: 0xBE185D,
    },
    GradientPreset {
        name: "Графит",
        from: 0x09090B,
        to: 0x3F3F46,
    },
];

/// A quick solid color offered in Settings.
pub struct SolidPreset {
    /// Human readable name.
    pub name: &'static str,
    /// Color, `0xRRGGBB`.
    pub color: u32,
}

impl SolidPreset {
    /// Human readable name in the active language.
    pub fn localized_name(&self) -> &'static str {
        match self.name {
            "Полночь" => tr("Полночь", "Midnight"),
            "Графит" => tr("Графит", "Graphite"),
            "Океан" => tr("Океан", "Ocean"),
            "Лес" => tr("Лес", "Forest"),
            "Бордо" => tr("Бордо", "Bordeaux"),
            "Слива" => tr("Слива", "Plum"),
            "Туман" => tr("Туман", "Mist"),
            other => other,
        }
    }
}

/// Solid colors shown as quick swatches in Settings.
pub const SOLIDS: [SolidPreset; 7] = [
    SolidPreset {
        name: "Полночь",
        color: 0x0B1020,
    },
    SolidPreset {
        name: "Графит",
        color: 0x18181B,
    },
    SolidPreset {
        name: "Океан",
        color: 0x082F49,
    },
    SolidPreset {
        name: "Лес",
        color: 0x052E16,
    },
    SolidPreset {
        name: "Бордо",
        color: 0x3B0712,
    },
    SolidPreset {
        name: "Слива",
        color: 0x2E1065,
    },
    SolidPreset {
        name: "Туман",
        color: 0xDDE3EE,
    },
];

/// A decoded and resized photo, ready to be uploaded.
pub struct PreparedPhoto {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Row-major RGBA pixels.
    pub rgba: Vec<u8>,
    /// Average brightness of the displayed photo, 0 is black, 1 is white.
    pub luminance: f32,
}

/// A photo uploaded to the GPU and used as the window background.
pub struct LoadedPhoto {
    /// Texture handle from [`Context::add_image`].
    pub image: ImageId,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// File the photo was decoded from.
    pub path: PathBuf,
    /// Average brightness, used to pick readable header text.
    pub luminance: f32,
}

/// Text colors for elements drawn directly on the background.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundInk {
    /// Titles and primary text.
    pub primary: Color,
    /// Captions and hints.
    pub secondary: Color,
    /// Whether the background is light and text on it is dark.
    pub on_light: bool,
}

/// Decodes an image file, scales it down to a sensible texture size and
/// measures its brightness. Runs on the calling thread.
pub fn prepare_photo(path: &Path) -> Result<PreparedPhoto, String> {
    let reader = ImageReader::open(path)
        .map_err(|err| {
            if i18n::is_english() {
                format!("failed to open file: {err}")
            } else {
                format!("не удалось открыть файл: {err}")
            }
        })?
        .with_guessed_format()
        .map_err(|err| {
            if i18n::is_english() {
                format!("failed to detect format: {err}")
            } else {
                format!("не удалось определить формат: {err}")
            }
        })?;
    let decoded = reader.decode().map_err(|err| {
        if i18n::is_english() {
            format!("format is not supported or the file is corrupted: {err}")
        } else {
            format!("формат не поддерживается или файл повреждён: {err}")
        }
    })?;
    let rgba = decoded.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Err(tr("пустое изображение", "empty image").into());
    }
    let resized = if w.max(h) > MAX_PHOTO_EDGE {
        let scale = MAX_PHOTO_EDGE as f32 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(&rgba, nw, nh, FilterType::CatmullRom)
    } else {
        rgba
    };
    let (width, height) = resized.dimensions();
    let raw = resized.into_raw();

    // Sample the pixels to find how bright the photo looks on average.
    let total = width as usize * height as usize;
    let stride = (total / 16_384).max(1);
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for px in raw.as_chunks::<4>().0.iter().step_by(stride) {
        let luma = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
        sum += luma as f64;
        count += 1;
    }
    let luminance = if count == 0 {
        0.0
    } else {
        (sum / count as f64 / 255.0) as f32
    };
    Ok(PreparedPhoto {
        width,
        height,
        rgba: raw,
        luminance,
    })
}

/// Capture only the inputs needed to draw a still image during a scene change.
/// The departing field keeps its old time and texture. Neither changing themes
/// nor going back to a photo requires capturing pixels from the window.
#[derive(Clone, Copy)]
enum Canvas {
    Live(ProceduralImage, Color),
    Static {
        mode: BackgroundMode,
        solid: u32,
        auto: bool,
        gradient: [Color; 2],
        ribbon: Option<[Color; 2]>,
    },
}

impl Canvas {
    fn new(ctx: &mut Context, prefs: &UiPrefs) -> Self {
        if prefs.background == BackgroundMode::Live {
            let field = crate::wallpaper::background(ctx, prefs);
            let extra = if prefs.increase_contrast || prefs.reduce_transparency {
                0.17
            } else {
                0.
            };
            let veil = if prefs.dark {
                Color::black(0.35 + extra)
            } else {
                Color::white(0.11 + extra)
            };
            return Self::Live(field, veil);
        }
        let fx = &prefs.effects;
        let automatic = prefs.background == BackgroundMode::Solid && prefs.solid_auto;
        let art = fx.atmosphere && (automatic || prefs.background == BackgroundMode::Gradient);
        let rich = art && fx.quality != 3 && !prefs.reduce_transparency;
        let colors = if !automatic {
            [prefs.gradient_from, prefs.gradient_to]
        } else if prefs.dark {
            [0x070D1D, 0x171C33]
        } else {
            [0xF5FAFF, 0xD8E6FA]
        };
        let [a, b] = colors.map(Color::hex);
        let a = crate::motion::color(ctx, Id::new("wallpaper-from"), a, fx.speed);
        let b = crate::motion::color(ctx, Id::new("wallpaper-to"), b, fx.speed);
        let ribbon = rich.then(|| {
            let strength = if prefs.dark { 0.46 } else { 0.19 };
            let strength = strength * fx.glow * if automatic { 1.0 } else { 0.72 };
            crate::scene::palette(ctx, prefs).map(|c| c.alpha(strength))
        });
        Self::Static {
            mode: prefs.background,
            solid: prefs.solid(),
            auto: automatic && art,
            gradient: [a, b],
            ribbon,
        }
    }

    fn key(self) -> usize {
        match self {
            Self::Static { mode, .. } => mode.index(),
            Self::Live(field, _) => 10 + field.slot as usize,
        }
    }

    fn paint(self, p: &mut Painter, screen: Rect, photo: Option<&LoadedPhoto>, opacity: f32) {
        // Applying opacity to the static layers independently would change the
        // brightness of the composition mid-fade. Static layers are always
        // painted first; the one procedural layer controls the actual fade.
        let full = screen.expand(64.);
        match self {
            Self::Live(field, veil) => {
                let area = screen.expand(1.);
                p.procedural(area, 0., field, opacity);
                p.fill(area, 0., veil.fade(opacity));
            }
            Self::Static {
                mode,
                solid,
                auto,
                gradient: [a, b],
                ribbon,
            } => {
                match (mode, photo) {
                    (BackgroundMode::Gradient, _) => draw_gradient(p, full, a, b),
                    (BackgroundMode::Solid, _) if auto => {
                        p.gradient(full, 0., a, b, vec2(0.48, 0.81))
                    }
                    (BackgroundMode::Photo, Some(img)) => draw_photo(p, full, img, solid),
                    _ => draw_solid(p, full, solid),
                }
                if let Some(colors) = ribbon {
                    p.ribbon(full, 0., colors, 0.75, 0.53, Vec2::ZERO);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Transition {
    current: Canvas,
    departing: Option<Canvas>,
    mix: f32,
}

impl Transition {
    fn advance(&mut self, next: Canvas, dt: f32, animate: bool) {
        if self.current.key() != next.key() {
            // A quick reversal should not jump to the end of the fade. A
            // third choice replaces the fainter layer to cap VRAM at two.
            if self.departing.is_some_and(|old| old.key() == next.key()) {
                self.mix = 1. - self.mix;
                self.departing = Some(self.current);
            } else {
                if self.mix >= 0.5 || self.departing.is_none() {
                    self.departing = Some(self.current);
                }
                self.mix = 0.;
            }
        }
        self.current = next;
        self.mix = (self.mix + dt / 0.39).min(1.);
        if !animate
            || self.mix >= 1.
            || matches!(
                (self.current, self.departing),
                (Canvas::Static { .. }, Some(Canvas::Static { .. }))
            )
        {
            self.departing = None;
            self.mix = 1.;
        }
    }
}

/// Paints the whole background for this frame.
pub fn draw(ctx: &mut Context, prefs: &UiPrefs, photo: Option<&LoadedPhoto>) {
    let next = Canvas::new(ctx, prefs);
    let id = Id::new("window-background");
    let mut scene = ctx.try_get(id).unwrap_or(Transition {
        current: next,
        departing: None,
        mix: 1.,
    });
    scene.advance(
        next,
        ctx.dt * prefs.effects.speed,
        !prefs.reduce_motion && prefs.effects.quality != 3 && prefs.effects.morph,
    );
    ctx.set(id, scene);
    let screen = ctx.screen;
    if let Some(previous) = scene.departing {
        if ctx.motion.rate() > 0. {
            ctx.request_repaint();
        }
        let k = scene.mix * scene.mix * (3. - 2. * scene.mix);
        let mut p = ctx.background();
        if matches!(next, Canvas::Static { .. }) {
            next.paint(&mut p, screen, photo, 1.);
            previous.paint(&mut p, screen, photo, 1. - k);
        } else {
            previous.paint(&mut p, screen, photo, 1.);
            next.paint(&mut p, screen, photo, k);
        }
    } else {
        scene
            .current
            .paint(&mut ctx.background(), screen, photo, 1.);
    }
}

fn draw_gradient(p: &mut Painter, full: Rect, from: Color, to: Color) {
    p.gradient(full, 0.0, from, to, vec2(0.85, 1.0));
    // Soft light spilling from the top-left corner, tinted by the first color.
    let bloom = from.lerp(Color::WHITE, 0.38);
    p.gradient(
        full,
        0.0,
        bloom.alpha(0.30),
        bloom.alpha(0.0),
        vec2(0.30, 0.62),
    );
    // A deeper corner at the bottom right so the glass has contrast to bend.
    let shade = to.lerp(Color::BLACK, 0.42);
    p.gradient(
        full,
        0.0,
        shade.alpha(0.0),
        shade.alpha(0.38),
        vec2(0.42, 0.88),
    );
    // A faint cool sheen across the top for an aurora feel.
    p.gradient(
        full,
        0.0,
        Color::WHITE.alpha(0.07),
        Color::WHITE.alpha(0.0),
        vec2(0.75, 0.28),
    );
}

fn draw_solid(p: &mut Painter, full: Rect, rgb: u32) {
    let base = Color::hex(rgb & 0x00FF_FFFF);
    p.fill(full, 0.0, base);
    // Very gentle lighting so a wall of one color still has depth.
    p.gradient(
        full,
        0.0,
        Color::WHITE.alpha(0.05),
        Color::WHITE.alpha(0.0),
        vec2(0.28, 0.55),
    );
    p.gradient(
        full,
        0.0,
        Color::BLACK.alpha(0.0),
        Color::BLACK.alpha(0.16),
        vec2(0.60, 0.95),
    );
}

fn draw_photo(p: &mut Painter, full: Rect, photo: &LoadedPhoto, fallback: u32) {
    p.fill(full, 0.0, Color::hex(fallback & 0x00FF_FFFF));
    let uv = cover_uv(photo.width, photo.height, full);
    p.image(full, 0.0, photo.image, uv, Color::WHITE);
    // A light veil keeps the glass and text readable on any photo.
    p.fill(full, 0.0, Color::black(0.10));
    p.gradient(
        full,
        0.0,
        Color::black(0.18),
        Color::black(0.0),
        vec2(0.0, 0.34),
    );
    p.gradient(
        full,
        0.0,
        Color::black(0.0),
        Color::black(0.24),
        vec2(0.0, 0.55),
    );
}

/// The part of the image that fills `rect` without stretching, cropped from
/// the center (CSS `object-fit: cover`).
pub(crate) fn cover_uv(image_w: u32, image_h: u32, area: Rect) -> Rect {
    let image_aspect = image_w as f32 / image_h.max(1) as f32;
    let rect_aspect = area.width() / area.height().max(1.0);
    if image_aspect > rect_aspect {
        // Wider than the window: trim the sides.
        let w = rect_aspect / image_aspect;
        let x = (1.0 - w) * 0.5;
        rect(x, 0.0, w, 1.0)
    } else {
        // Taller than the window: trim top and bottom.
        let h = image_aspect / rect_aspect;
        let y = (1.0 - h) * 0.5;
        rect(0.0, y, 1.0, h)
    }
}

fn gradient_luminance(from: u32, to: u32) -> f32 {
    let from = Color::hex(from & 0x00FF_FFFF);
    let to = Color::hex(to & 0x00FF_FFFF);
    // The top of the screen sits closer to the first color.
    from.luma() * 0.62 + to.luma() * 0.38
}

/// Effective brightness of whatever is currently painted behind the UI.
pub fn background_luminance(prefs: &UiPrefs, photo: Option<&LoadedPhoto>) -> f32 {
    match prefs.background {
        BackgroundMode::Live => {
            if prefs.dark {
                0.21
            } else {
                0.84
            }
        }
        BackgroundMode::Gradient => gradient_luminance(prefs.gradient_from, prefs.gradient_to),
        BackgroundMode::Solid => Color::hex(prefs.solid()).luma() * 0.97,
        BackgroundMode::Photo => match photo {
            Some(photo) => photo.luminance * 0.90,
            None => Color::hex(prefs.solid()).luma() * 0.97,
        },
    }
}

/// Picks readable text colors for a background of the given brightness.
pub fn ink(luminance: f32) -> BackgroundInk {
    if luminance > 0.56 {
        BackgroundInk {
            primary: Color::hex(0x10131B),
            secondary: Color::rgba(0.063, 0.075, 0.106, 0.74),
            on_light: true,
        }
    } else {
        BackgroundInk {
            primary: Color::WHITE,
            secondary: Color::white(0.78),
            on_light: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_uv_crops_the_longer_side() {
        let target = Rect::from_min_size(Vec2::ZERO, vec2(1000.0, 500.0));
        // Square photo on a wide window: trim top and bottom.
        let uv = cover_uv(100, 100, target);
        assert!((uv.width() - 1.0).abs() < 1e-5);
        assert!((uv.height() - 0.5).abs() < 1e-5);
        assert!((uv.min.y - 0.25).abs() < 1e-5);
        // Wide photo on a square-ish window: trim the sides.
        let uv = cover_uv(
            200,
            100,
            Rect::from_min_size(Vec2::ZERO, vec2(500.0, 500.0)),
        );
        assert!((uv.width() - 0.5).abs() < 1e-5);
        assert!((uv.min.x - 0.25).abs() < 1e-5);
        assert!((uv.height() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn ink_switches_on_bright_backgrounds() {
        assert!(!ink(0.1).on_light);
        assert!(ink(0.9).on_light);
        let prefs = UiPrefs {
            background: BackgroundMode::Solid,
            solid_color: 0xFFFFFF,
            solid_auto: false,
            ..UiPrefs::default()
        };
        assert!(background_luminance(&prefs, None) > 0.9);
    }
}

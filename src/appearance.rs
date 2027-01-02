//! Theme application and the accent palette.

use rust_glass::prelude::*;

use crate::i18n::tr;
use crate::state::{MaterialPreset, UiPrefs};

/// Accent color choices shown in settings.
pub const ACCENTS: [(Color, &str); 8] = [
    (Color::hex(0x0A84FF), "Синий"),
    (Color::hex(0xAF52DE), "Фиолетовый"),
    (Color::hex(0xFF2D6F), "Розовый"),
    (Color::hex(0xFF9500), "Оранжевый"),
    (Color::hex(0x34C759), "Зелёный"),
    (Color::hex(0x8E8E93), "Графит"),
    (Color::hex(0xFF683E), "Коралл"),
    (Color::hex(0x10A7D0), "Лазурь"),
];

/// English names matching [`ACCENTS`] by index.
pub const ACCENTS_EN: [&str; 8] = [
    "Blue", "Purple", "Pink", "Orange", "Green", "Graphite", "Coral", "Azure",
];

/// Localized accent name at `index`, clamped to the palette.
pub fn accent_name_at(index: usize) -> &'static str {
    let index = index.min(ACCENTS.len() - 1);
    tr(ACCENTS[index].1, ACCENTS_EN[index])
}

/// Returns the accent color at `index`, clamped to the palette.
pub fn accent_color(index: usize) -> Color {
    ACCENTS[index.min(ACCENTS.len() - 1)].0
}

/// Accent chosen in preferences, custom color included.
pub fn chosen_accent(prefs: &UiPrefs) -> Color {
    prefs
        .accent_custom
        .map(Color::hex)
        .unwrap_or_else(|| accent_color(prefs.accent))
}

/// Copies the user's preferences into the rust-glass theme for this frame.
pub fn apply(ctx: &mut Context, prefs: &UiPrefs) {
    let fx = &prefs.effects;
    ctx.frame_limit = if fx.quality == 3 && fx.frame_limit == 0 {
        30
    } else {
        fx.frame_limit
    };
    ctx.quality = [Quality::Auto, Quality::Full, Quality::Reduced, Quality::Low][fx.quality.min(3)];
    ctx.theme.reduce_motion = prefs.reduce_motion;
    let accent = crate::motion::color(ctx, Id::new("accent-ink"), chosen_accent(prefs), fx.speed);
    let theme = &mut ctx.theme;
    let adapt = |mut m: Material| {
        m.blur *= fx.blur;
        m.refraction *= fx.refraction;
        m.outer_refraction *= fx.refraction;
        m.pinch *= fx.refraction;
        m.rim *= fx.highlights;
        m.light_spill *= fx.highlights;
        m.inner_glow *= fx.highlights;
        m.dispersion *= fx.refraction;
        if prefs.reduce_transparency {
            m.glass_tint_response = 1.0;
        }
        m.shadow *= fx.shadows;
        m.liquidity = fx.liquidity;
        m
    };
    let (regular, thick, clear) = match fx.material {
        MaterialPreset::Regular => (Material::REGULAR, Material::THICK, Material::CLEAR),
        MaterialPreset::Thick => (Material::THICK, Material::THICK, Material::THICK),
        MaterialPreset::Clear => (Material::CLEAR, Material::CLEAR, Material::CLEAR),
        MaterialPreset::Lens => (Material::LENS, Material::LENS, Material::LENS),
    };
    theme.regular = adapt(regular);
    theme.thick = adapt(thick);
    theme.clear = adapt(clear);
    theme.lens = adapt(Material::LENS);
    theme.blob = adapt(Material::BLOB);
    theme.blob_labels = adapt(Material::BLOB_LABELS);
    theme.glass_text = fx.glass_text;
    theme.glass_labels = true;
    theme.body_size = fx.text_size;
    theme.caption_size = fx.text_size - 2.0;
    theme.pointer_light = fx.parallax && fx.highlights > 0. && fx.quality != 3;
    theme.dark = prefs.dark;
    theme.accent = accent;
    theme.color_fills = prefs.color_fills;
    theme.glass_tint = prefs.glass_tint.clamp(0.0, 1.0);
    theme.reduce_transparency = prefs.reduce_transparency;
    theme.increase_contrast = prefs.increase_contrast;
    theme.title_size = fx.text_size + 17.0;
    theme.control_height = 36.0;
}

/// Keep label weight legible even with a custom pale or saturated accent.
pub fn on_color(c: Color) -> Color {
    if c.luma() > 0.62 {
        Color::hex(0x101930)
    } else {
        Color::WHITE
    }
}

const PREFIX: &str = "mecta-look-v1:";
pub fn export(prefs: &UiPrefs) -> Result<String, serde_json::Error> {
    let mut portable = prefs.clone();
    portable.background_photo.clear();
    portable.power_photo.clear();
    if portable.background == crate::state::BackgroundMode::Photo {
        portable.background = crate::state::BackgroundMode::Solid;
    }
    Ok(format!("{PREFIX}{}", serde_json::to_string(&portable)?))
}
pub fn import(code: &str, current: &UiPrefs) -> Option<UiPrefs> {
    if code.len() > 8192 {
        return None;
    }
    let mut prefs: UiPrefs = serde_json::from_str(code.trim().strip_prefix(PREFIX)?).ok()?;
    if !prefs.power_photo.is_empty()
        || !prefs.background_photo.is_empty()
        || prefs.background == crate::state::BackgroundMode::Photo
    {
        return None;
    }
    prefs.background_photo = current.background_photo.clone();
    prefs.power_photo = current.power_photo.clone();
    prefs.language = current.language;
    let mut snapshot = crate::state::Persisted {
        prefs,
        ..Default::default()
    };
    snapshot.normalize_prefs();
    Some(snapshot.prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Effects;

    #[test]
    fn motion_preferences_reach_theme_and_springs() {
        let mut prefs = UiPrefs::default();
        let mut ctx = Context::new();
        apply(&mut ctx, &prefs);
        assert!(!ctx.theme.reduce_motion);
        prefs.reduce_motion = true;
        apply(&mut ctx, &prefs);
        assert!(ctx.theme.reduce_motion);

        let slow = Effects {
            speed: 0.5,
            liquidity: 0.0,
            ..Default::default()
        }
        .spring();
        let fast = Effects {
            speed: 1.6,
            liquidity: 1.0,
            ..Default::default()
        }
        .spring();
        assert!(fast.response < slow.response);
        assert!(fast.damping < slow.damping);

        let prefs = UiPrefs::default();
        apply(&mut ctx, &prefs);
        assert_eq!(ctx.theme.regular.liquidity, prefs.effects.liquidity);
    }

    #[test]
    fn color_fills_off_neutralizes_fills_but_keeps_accent() {
        let mut prefs = UiPrefs {
            color_fills: false,
            ..Default::default()
        };
        let mut ctx = Context::new();
        apply(&mut ctx, &prefs);
        let accent = ctx.theme.accent;
        assert_eq!(accent, chosen_accent(&prefs));
        let fill = ctx.theme.fill(accent);
        assert!((fill.r - fill.g).abs() < 1e-6);
        assert!((fill.g - fill.b).abs() < 1e-6);
        assert_eq!(fill.a, accent.a);
        assert_eq!(ctx.theme.fill(accent.alpha(0.4)).a, 0.4);

        prefs.color_fills = true;
        apply(&mut ctx, &prefs);
        assert_eq!(ctx.theme.fill(accent), accent);
    }

    #[test]
    fn lens_material_reaches_interface_surfaces() {
        let mut prefs = UiPrefs::default();
        let mut ctx = Context::new();
        apply(&mut ctx, &prefs);
        assert_eq!(ctx.theme.regular.blur, Material::REGULAR.blur);
        assert_eq!(ctx.theme.thick.blur, Material::THICK.blur);

        prefs.effects.material = MaterialPreset::Lens;
        apply(&mut ctx, &prefs);
        assert_eq!(ctx.theme.regular.blur, Material::LENS.blur);
        assert_eq!(ctx.theme.regular.dark_edge, Material::LENS.dark_edge);
        assert_eq!(ctx.theme.regular.glass_tint_response, 0.0);
        assert_eq!(ctx.theme.thick.dark_edge, Material::LENS.dark_edge);
        assert_eq!(ctx.theme.clear.glass_tint_response, 0.0);
    }
}

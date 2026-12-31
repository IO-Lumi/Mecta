//! Theme application and the accent palette.

use rust_glass::prelude::*;

use crate::i18n::tr;
use crate::state::UiPrefs;

/// Accent color choices shown in settings.
pub const ACCENTS: [(Color, &str); 6] = [
    (Color::hex(0x0A84FF), "Синий"),
    (Color::hex(0xAF52DE), "Фиолетовый"),
    (Color::hex(0xFF2D6F), "Розовый"),
    (Color::hex(0xFF9500), "Оранжевый"),
    (Color::hex(0x34C759), "Зелёный"),
    (Color::hex(0x8E8E93), "Графит"),
];

/// English names matching [`ACCENTS`] by index.
pub const ACCENTS_EN: [&str; 6] = [
    "Blue", "Purple", "Pink", "Orange", "Green", "Graphite",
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

/// Copies the user's preferences into the rust-glass theme for this frame.
pub fn apply(ctx: &mut Context, prefs: &UiPrefs) {
    let theme = &mut ctx.theme;
    theme.dark = prefs.dark;
    theme.accent = accent_color(prefs.accent);
    theme.glass_tint = prefs.glass_tint.clamp(0.0, 1.0);
    theme.reduce_transparency = prefs.reduce_transparency;
    theme.reduce_motion = prefs.reduce_motion;
    theme.increase_contrast = prefs.increase_contrast;
    theme.title_size = 34.0;
    theme.control_height = 36.0;
}

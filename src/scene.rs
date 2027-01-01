//! Artwork and colour recipes shared by the welcome screen, wallpaper,
//! connection control and palette previews. No time-based texture uploads.

use crate::appearance::{accent_color, chosen_accent};
use crate::i18n::tr;
use crate::state::{Ambience, BackgroundMode, Effects, UiPrefs};
use rust_glass::animation::Spring2d;
use rust_glass::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Scheme {
    names: [&'static str; 2],
    wallpaper: [u32; 2],
    accent: usize,
    pub dark: bool,
}

const fn scheme(
    ru: &'static str,
    en: &'static str,
    from: u32,
    to: u32,
    accent: usize,
    dark: bool,
) -> Scheme {
    Scheme {
        names: [ru, en],
        wallpaper: [from, to],
        accent,
        dark,
    }
}

pub const SCHEMES: [Scheme; 8] = [
    scheme("Полночь", "Midnight", 0x0B1330, 0x293461, 0, true),
    scheme("Хвоя", "Pine", 0x052128, 0x0D4744, 4, true),
    scheme("Закат", "Dusk", 0x1B101E, 0x51202D, 6, true),
    scheme("Графит", "Graphite", 0x101215, 0x353942, 5, true),
    scheme("Лёд", "Ice", 0xE2F8FF, 0xB9D2F6, 7, false),
    scheme("Сирень", "Lilac", 0xEADEFF, 0xC8D6FE, 1, false),
    scheme("Персик", "Peach", 0xFFF2D8, 0xFFCEBA, 3, false),
    scheme("Сакура", "Cherry", 0xFFF1FA, 0xF5C3D9, 2, false),
];

impl Scheme {
    pub fn name(self) -> &'static str {
        tr(self.names[0], self.names[1])
    }
    pub fn accent(self) -> Color {
        accent_color(self.accent)
    }
    pub fn inks(self) -> [Color; 2] {
        inks(self.accent())
    }

    pub fn selected(self, prefs: &UiPrefs) -> bool {
        !prefs.system_theme
            && prefs.dark == self.dark
            && prefs.accent_custom.is_none()
            && prefs.accent == self.accent
            && ((prefs.background == BackgroundMode::Gradient
                && [prefs.gradient_from, prefs.gradient_to] == self.wallpaper)
                || (self.accent == 0
                    && prefs.background == BackgroundMode::Solid
                    && prefs.solid_auto))
    }

    pub fn apply(self, prefs: &mut UiPrefs) {
        prefs.dark = self.dark;
        prefs.system_theme = false;
        prefs.accent = self.accent;
        prefs.accent_custom = None;
        prefs.background = BackgroundMode::Gradient;
        [prefs.gradient_from, prefs.gradient_to] = self.wallpaper;
    }
}

/// A related second hue gives the glass something to refract. Neutral
/// accents stay neutral. A custom swatch gets the same treatment.
pub fn inks(color: Color) -> [Color; 2] {
    let (h, s, _) = color.to_hsv();
    if s < 0.06 {
        return [
            color.lerp(Color::WHITE, 0.66),
            color.lerp(Color::hex(0x677688), 0.42),
        ];
    }
    let shift = if (0.32..0.76).contains(&h) {
        -0.105
    } else {
        0.09
    };
    let one = Color::from_hsv(h + shift, s.clamp(0.58, 0.91), 1.0);
    let two = Color::from_hsv(h - shift * 0.93, s.clamp(0.66, 0.94), 0.99);
    [one, two]
}

pub fn palette(ctx: &mut Context, prefs: &UiPrefs) -> [Color; 2] {
    let [a, b] = inks(chosen_accent(prefs)).map(|c| ctx.theme.fill(c));
    let speed = prefs.effects.speed;
    [
        crate::motion::color(ctx, Id::new("silk-light"), a, speed),
        crate::motion::color(ctx, Id::new("silk-shade"), b, speed),
    ]
}

#[derive(Clone, Copy, Default)]
struct Clock {
    phase: f32,
    last: f64,
    energy: f32,
    tilt: Spring2d,
}

#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub phase: f32,
    pub offset: Vec2,
}

impl Pose {
    /// Reactive mode eases to a complete stop after input. In particular a
    /// pointer parked over a control must never keep the renderer awake.
    pub fn sample(ctx: &mut Context, id: Id, area: Rect, fx: &Effects) -> Self {
        if ctx.theme.reduce_motion || fx.ambience == Ambience::Still || fx.quality == 3 {
            return Self::default();
        }
        let mut clock: Clock = ctx.try_get(id).unwrap_or(Clock {
            last: ctx.motion.time,
            energy: if fx.launch { 1.0 } else { 0.0 },
            ..Default::default()
        });
        let dt = (ctx.motion.time - clock.last).clamp(0.0, 0.075) as f32 * fx.speed;
        clock.last = ctx.motion.time;
        let mut tilt = Vec2::ZERO;
        if let Some(pos) = ctx.input.pointer.filter(|p| area.contains(*p)) {
            if ctx.input.pressed {
                clock.energy = 1.0;
            } else if ctx.input.delta.length() > 0.0 {
                clock.energy = clock.energy.max(0.57);
            }
            if fx.parallax {
                let d = pos - area.center();
                tilt = vec2(d.x / area.width(), d.y / area.height()) * 0.095;
            }
        }
        let drifting = fx.ambience == Ambience::Continuous;
        clock.energy = (clock.energy - dt * 0.65).max(0.0);
        let speed = if drifting { 0.36 } else { 0.0 } + clock.energy * 0.96;
        if speed > 0.0 && ctx.motion.rate() > 0. {
            clock.phase += dt * speed;
            ctx.request_repaint_after(Duration::from_millis(if fx.quality == 2 { 50 } else { 32 }));
        }
        if clock
            .tilt
            .step_within(tilt, Tuning::new(0.45, 0.88), dt, 0.00015)
        {
            ctx.request_repaint();
        }
        ctx.set(id, clock);
        Self {
            phase: clock.phase,
            offset: clock.tilt.value(),
        }
    }
}

/// A stable input target with its own floating reflection. Only the artwork
/// follows the pointer, so dragging away still reliably cancels the click.
pub struct Touch {
    pub hover: f32,
    pub press: f32,
    pub tilt: Vec2,
    pub pulse: f32,
}

impl Touch {
    pub fn sample(ui: &mut Ui, response: &Response, enabled: bool, fx: &Effects) -> Self {
        let id = response.id;
        let over = response.hovered && enabled;
        let still = ui.ctx.theme.reduce_motion;
        let hover = ui
            .ctx
            .animate_bool(id.with("hover"), over, Tuning::SNAP)
            .clamp(0., 1.);
        let press = ui
            .ctx
            .animate_bool(id.with("press"), response.held && enabled, fx.spring());
        let target = if !still && fx.parallax && over && fx.quality != 3 {
            let at = response.rect.center();
            (response.pointer.unwrap_or(at) - at) * (2. / response.rect.width().max(1.))
        } else {
            Vec2::ZERO
        };
        let tilt = vec2(
            ui.ctx.animate(id.with("tx"), target.x, Tuning::SNAP),
            ui.ctx.animate(id.with("ty"), target.y, Tuning::SNAP),
        );
        let at = id.with("pulse");
        if response.clicked() && enabled && !still {
            ui.ctx.set(at, ui.ctx.motion.time);
        }
        let pulse = if !still && let Some(start) = ui.ctx.try_get::<f64>(at) {
            let progress = ((ui.ctx.motion.time - start) as f32 * fx.speed / 0.64).clamp(0., 1.);
            if progress < 1. {
                ui.ctx.request_repaint();
            }
            progress
        } else {
            1.
        };
        Self {
            hover,
            press,
            tilt,
            pulse,
        }
    }

    pub fn scale(&self) -> f32 {
        1.0 - 0.095 * self.press + 0.042 * self.hover
    }
}

/// Render a clear, refracting control, then a soft reflection on its upper
/// surface. Small previews and the main control use the same material.
pub fn lens(ui: &mut Ui, id: Id, rect: Rect, tint: Color, touch: &Touch, fx: &Effects) {
    if !rect.intersects(&ui.clip) {
        return;
    }
    let radius = rect.width() * 0.5;
    let mut m = ui.ctx.theme.clear;
    m.magnify = 1. + (0.13 + 0.07 * touch.hover) * fx.refraction;
    m.depth = radius * 0.43;
    m.refraction *= (radius / 66.).clamp(0.48, 1.52);
    m.dispersion *= 0.71;
    m.blur *= 1.24;
    m.shadow *= 1.25;
    m.tint = Some(tint);
    let mut glass = Glass::new(rect, Corner::Capsule, m);
    ui.ctx.prepare_glass(id.with("lens"), &mut glass, false);
    let glow = fx.glow * (0.62 + touch.hover * 0.27 + touch.press * 0.22);
    if glow > 0. && fx.quality != 3 {
        glass.glow = Some((
            rect.center() + touch.tilt * radius,
            ((touch.hover * 0.52 + touch.press * 0.39) * glow).clamp(0., 1.),
        ));
    }
    let mut p = ui.painter();
    if glow > 0. && fx.quality != 3 {
        p.shadow(
            rect.expand(radius * 0.13),
            Corner::Capsule,
            radius * 0.57,
            tint.alpha(0.34 * glow),
        );
    }
    p.glass(&glass);
    p.gradient(
        rect,
        Corner::Capsule,
        Color::white(0.08),
        Color::black(0.22),
        vec2(0.26, 0.87),
    );
    if fx.highlights > 0. && fx.quality != 3 {
        p.catchlight(
            rect,
            tint.lerp(Color::WHITE, 0.47).alpha(fx.highlights.min(1.3)),
            touch.tilt,
        );
    }
    p.stroke(
        rect,
        Corner::Capsule,
        1.,
        Color::white(0.25 + 0.16 * touch.hover),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schemes_are_distinct_and_leave_other_settings_intact() {
        let mut prefs = UiPrefs {
            reduce_motion: true,
            background_photo: "photo.jpg".into(),
            ..Default::default()
        };
        for scheme in SCHEMES {
            scheme.apply(&mut prefs);
            assert!(scheme.selected(&prefs));
            assert_eq!(SCHEMES.iter().filter(|s| s.selected(&prefs)).count(), 1);
            assert!(prefs.reduce_motion);
            assert_eq!(prefs.background_photo, "photo.jpg");
        }
    }
}

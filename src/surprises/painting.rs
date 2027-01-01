//! Shared drawing primitives. Scenes use a 440 × 264 point aperture, centered
//! on (0,0), independently scaled from the surrounding text and controls.
use super::{Egg, Rarity, tr};
use rust_glass::{Painter, prelude::*};
use std::f32::consts::{PI, TAU};

pub(super) const ICE: Color = Color::hex(0x9fe5ff);
pub(super) const ROSE: Color = Color::hex(0xff83ac);
pub(super) const MINT: Color = Color::hex(0x7affd3);
pub(super) const GOLD: Color = Color::hex(0xffd686);
pub(super) const LILAC: Color = Color::hex(0xb9a3ff);
pub(super) const NIGHT: Color = Color::hex(0x0d152c);

pub(super) fn radial(angle: f32, radius: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    vec2(c, s) * radius
}

pub(super) fn disk(p: &mut Painter, pos: Vec2, r: f32, color: Color) {
    p.fill(
        Rect::from_center_size(pos, Vec2::splat(2. * r)),
        Corner::Capsule,
        color,
    );
}

pub(super) fn halo(p: &mut Painter, pos: Vec2, r: f32, color: Color) {
    p.shadow(
        Rect::from_center_size(pos, Vec2::splat(r)),
        Corner::Capsule,
        r,
        color,
    );
}

impl Rarity {
    pub fn color(self) -> Color {
        match self {
            Self::Spark => MINT,
            Self::Rare => ICE,
            Self::Epic => LILAC,
            Self::Infinity => GOLD,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Spark => tr("Искра", "Spark"),
            Self::Rare => tr("Редкость", "Rare"),
            Self::Epic => tr("Легенда", "Legend"),
            Self::Infinity => "Infinity",
        }
    }
}

pub(super) fn caption(ui: &mut Ui, pos: Vec2, text: &str, size: f32, color: Color) {
    let layout = ui.layout_text(text, &TextStyle::new(size).weight(Weight::Semibold));
    ui.painter()
        .text_centered(Rect::from_center_size(pos, layout.size), &layout, color, 1.);
}

pub(super) struct Board<'u, 'c> {
    pub ui: &'u mut Ui<'c>,
    pub mid: Vec2,
    pub scale: f32,
}

impl Board<'_, '_> {
    pub fn at(&self, x: Vec2) -> Vec2 {
        self.mid + x * self.scale
    }
    pub fn dot(&mut self, pos: Vec2, radius: f32, color: Color) {
        let v = self.at(pos);
        disk(&mut self.ui.painter(), v, radius * self.scale, color);
    }
    pub fn glow(&mut self, pos: Vec2, radius: f32, color: Color) {
        let v = self.at(pos);
        halo(&mut self.ui.painter(), v, radius * self.scale, color);
    }
    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let (a, b) = (self.at(a), self.at(b));
        self.ui.painter().line(a, b, width * self.scale, color);
    }
    pub fn ring(&mut self, x: Vec2, r: f32, w: f32, color: Color) {
        let rect = Rect::from_center_size(self.at(x), Vec2::splat(r * 2. * self.scale));
        self.ui
            .painter()
            .stroke(rect, Corner::Capsule, w * self.scale, color);
    }
    pub fn panel(&mut self, x: Vec2, size: Vec2, r: f32, color: Color) {
        let rect = Rect::from_center_size(self.at(x), size * self.scale);
        self.ui.painter().fill(rect, r * self.scale, color);
    }
    pub fn text(&mut self, pos: Vec2, text: &str, size: f32, color: Color) {
        let at = self.at(pos);
        caption(self.ui, at, text, size * self.scale, color);
    }
    pub fn icon(&mut self, pos: Vec2, size: f32, icon: Icon, color: Color) {
        let at = self.at(pos);
        self.ui.painter().icon(at, size * self.scale, icon, color);
    }
    pub fn orb(&mut self, pos: Vec2, r: f32, color: Color) {
        let at = self.at(pos);
        let area = Rect::from_center_size(at, Vec2::splat(r * 2. * self.scale));
        let mut p = self.ui.painter();
        p.gradient(
            area,
            Corner::Capsule,
            color.lerp(Color::WHITE, 0.42),
            color.lerp(NIGHT, 0.67),
            vec2(0.35, 1.),
        );
        p.catchlight(area, color, vec2(-0.15, -0.23));
        p.stroke(area, Corner::Capsule, 0.9, Color::white(0.6));
    }
}

// These are also replayable from the album. In the app, each is drawn over
// the moving component itself, never modifying the hit boxes underneath it.
pub(super) fn flourish(ui: &mut Ui, id: Egg, area: Rect, t: f32, replay: bool) {
    let c = area.center();
    let pointer = ui.ctx.pointer_or(c);
    let r = (area.width().min(area.height()) * 0.46).clamp(15., 87.);
    let d = (pointer - c) / r;
    let look = d.normalized() * d.length().min(1.);
    let angle = d.y.atan2(d.x);
    let a = area.height().min(78.);
    let mut p = ui.painter();
    match id {
        Egg::Orbit => {
            if replay {
                p.icon(c, r, Icon::Heart, ROSE);
            }
            for i in 0..28 {
                let x = i as f32 * TAU / 28. + t * 0.57;
                let s = x.sin();
                let h = vec2(
                    16. * s * s * s,
                    -13. * x.cos() + 5. * (x * 2.).cos() + 2. * (x * 3.).cos() + (x * 4.).cos(),
                );
                let at = c + h * (r * 0.063) + look * (r * 0.105 * (x * 2.).sin());
                disk(
                    &mut p,
                    at,
                    r * 0.027 + 0.9,
                    ROSE.lerp(Color::WHITE, s.abs()),
                );
            }
        }
        Egg::Etching => {
            for j in 0..5 {
                let width = area.width() * 0.49;
                let point = |v: f32| {
                    c + vec2(
                        width * v,
                        a * (0.39 + 0.037 * j as f32)
                            + (v * 12. + t * 3. + j as f32 * 0.74).sin()
                                * a
                                * 0.12
                                * (-(v - look.x).powi(2) * 2.).exp(),
                    )
                };
                for i in -28..28 {
                    let v = i as f32 / 28.;
                    p.line(
                        point(v),
                        point(v + 1. / 28.),
                        1.1,
                        MINT.lerp(LILAC, j as f32 * 0.25).fade(0.8),
                    );
                }
            }
        }
        Egg::Peek => {
            for sign in [-1., 1.] {
                let at = c + vec2(r * 0.30 * sign, -r * 0.02);
                let top = at + vec2(0., -r * 0.31);
                p.line(
                    top - vec2(r * 0.11, 0.),
                    top + vec2(r * 0.13, r * 0.05 * sign),
                    1.9,
                    NIGHT,
                );
                disk(&mut p, at, r * 0.24, Color::WHITE);
                disk(&mut p, at + look * (r * 0.106), r * 0.126, NIGHT);
                disk(
                    &mut p,
                    at + look * (r * 0.106) - Vec2::splat(r * 0.04),
                    r * 0.04,
                    Color::WHITE,
                );
            }
        }
        Egg::Compass => {
            for i in 0..48 {
                let x = angle + TAU * i as f32 / 48.;
                let major = i % 12 == 0;
                let ink = if i == 0 {
                    ROSE
                } else {
                    ICE.fade(if major { 1. } else { 0.64 })
                };
                p.line(
                    c + radial(x, r * 1.03),
                    c + radial(x, r * if major { 1.17 } else { 1.08 }),
                    if major { 2.3 } else { 1.2 },
                    ink,
                );
            }
            p.icon(c + radial(angle, r * 1.21), 16., Icon::Star, GOLD);
        }
        Egg::Bloom => {
            let from = vec2(area.center().x, area.min.y);
            let dir = vec2(look.x * 16., -34.);
            let mut last = from;
            for j in 1..=7 {
                let f = j as f32 / 7.;
                let h = from + dir * f + vec2((f * 6. + t * 2.).sin() * f * 3., 0.);
                p.line(last, h, 2., MINT);
                let to = h + vec2(if j % 2 == 0 { 1. } else { -1. }, -0.65) * (13. - f * 9.);
                p.line(h, to, 4., MINT.lerp(ICE, f));
                last = h;
            }
            for i in 0..6 {
                disk(
                    &mut p,
                    last + radial(t * 0.3 + i as f32 * TAU / 6., 5.),
                    3.,
                    ROSE,
                );
            }
            disk(&mut p, last, 3.8, GOLD);
        }
        Egg::Comet => {
            for j in 0..3 {
                for i in 0..16 {
                    let x = t * 2.35 + j as f32 * TAU / 3. - i as f32 * 0.046;
                    let at = c + radial(x, r * (1.16 + j as f32 * 0.22)) + look * r * 0.47;
                    let q = 1. - i as f32 / 16.;
                    disk(&mut p, at, q * 2.8, GOLD.lerp(ICE, j as f32 * 0.5).fade(q));
                }
            }
            if replay {
                p.icon(c, 34., Icon::Star, GOLD);
            }
        }
        Egg::Plane => {
            let to = c + (pointer - c).normalized() * (pointer - c).length().clamp(22., 156.);
            let f = (t * 0.54).fract();
            let at = |q: f32| c.lerp(to, q) + vec2(0., -(q * PI).sin() * r * 0.84);
            for j in 0..12 {
                let v = j as f32 / 12.;
                p.line(at(v), at(v + 0.04), 1.8, ICE.fade(0.62));
            }
            p.icon(at(f), 23., Icon::Plane, Color::WHITE);
        }
        Egg::Atlas => {
            let text = if pointer.x < c.x {
                "1.0.0"
            } else {
                concat!(env!("CARGO_PKG_VERSION"), "   ∞")
            };
            let at = vec2(c.x, area.max.y + 9.);
            p.fill(
                Rect::from_center_size(at, vec2(92., 25.)),
                Corner::Capsule,
                NIGHT,
            );
            caption(ui, at, text, 13., GOLD);
        }
        Egg::Thread => {
            let curve = |i: f32| {
                let x = i * TAU / 70.;
                let v = vec2(x.cos() * 1.23, x.sin() * 0.34);
                let (s, co) = (look.x * 0.43 - 0.21).sin_cos();
                c + vec2(v.x * co - v.y * s, v.y * co + v.x * s) * r
            };
            for i in 0..70 {
                p.line(
                    curve(i as f32),
                    curve((i + 1) as f32),
                    2.6,
                    LILAC.fade(if i < 35 { 0.87 } else { 0.26 }),
                );
            }
            disk(&mut p, curve(t * 11. + look.y * 4.), r * 0.091, GOLD);
            if replay {
                disk(&mut p, c, r * 0.63, LILAC.fade(0.28));
            }
        }
        Egg::Rain => {
            let chars =
                ["*", "@", "•", "/", "+"].map(|s| ui.layout_text(s, &TextStyle::new(13.).mono()));
            let mut p = ui.painter();
            for i in 0..17 {
                let x = area.min.x + (i as f32 + 0.5) * area.width() / 17.;
                let phase = (i as f32 * 0.708 + t * (0.47 + (i % 3) as f32 * 0.18)).fract();
                for j in 0..4 {
                    let v = (phase + 1. - j as f32 * 0.096).fract();
                    let at = vec2(x + look.x * (v - 0.5) * 26., area.min.y + v * area.height());
                    p.text_centered(
                        Rect::from_center_size(at, Vec2::splat(14.)),
                        &chars[(i + j) % 5],
                        MINT.fade(0.94 - 0.21 * j as f32),
                        1.,
                    );
                }
            }
        }
        Egg::Iris => {
            for i in 0..9 {
                let x = i as f32 * TAU / 9. + t * 0.42;
                let v = (0.27 + look.y * 0.18).clamp(0.07, 0.49);
                p.line(
                    c + radial(x, r),
                    c + radial(x + 1.39, r * v),
                    r * 0.15,
                    ICE.lerp(LILAC, i as f32 / 8.).fade(0.88),
                );
            }
        }
        Egg::Aurora => {
            for i in 0..6 {
                let phase = i as f32 * 0.61 + t * 2.;
                let pt = |j: f32| {
                    c + vec2(
                        j * r * 1.36,
                        (j * 4. + phase).sin() * r * 0.44 + r * look.y * (1. - j.abs()),
                    )
                };
                for j in -23..23 {
                    let v = j as f32 / 23.;
                    p.line(
                        pt(v),
                        pt(v + 1. / 23.),
                        1.6,
                        MINT.lerp(ROSE, i as f32 / 5.).fade(0.92 - v.abs() * 0.8),
                    );
                }
            }
        }
        Egg::Prism => {
            let at = c + vec2(look.x * r, 0.);
            let sweep = t.sin() * 0.18 + look.y * 0.35;
            let source = at - vec2(r * 2.4, r * sweep);
            p.line(source, at, 1.8, Color::WHITE);
            for (i, color) in [ROSE, GOLD, MINT, ICE, LILAC].into_iter().enumerate() {
                let v = radial(sweep + (i as f32 - 2.) * 0.16, r * 2.7);
                p.line(at, at + v, 1.6, color);
                disk(
                    &mut p,
                    at + v * (t * 0.85 + i as f32 * 0.18).fract(),
                    2.5,
                    color,
                );
            }
            p.glass(&Glass::new(
                Rect::from_center_size(at, Vec2::splat(r * 1.4)),
                Corner::Capsule,
                Material::LENS,
            ));
            p.stroke(
                Rect::from_center_size(at, Vec2::splat(r * 1.4)),
                Corner::Capsule,
                1.,
                ICE.fade(0.82),
            );
        }
        Egg::Parade => {
            for i in 0..4 {
                let phase = t * 9. - i as f32 * 1.6;
                let stride = phase.sin();
                let pos = c + vec2(
                    (1.45 * t - i as f32 * 0.98) * r,
                    r * (0.25 - 0.5 * stride.abs() + 0.55 * look.y),
                );
                let unit = r * (0.25 + 0.033 * i as f32);
                for sign in [-1., 1.] {
                    let foot = pos + vec2(sign * 0.61, 1. - stride * sign * 0.38) * unit;
                    p.line(foot, foot + vec2(unit * 0.62, 0.), 1.6, GOLD);
                }
                disk(&mut p, pos, unit, [MINT, ICE, ROSE, GOLD][i]);
                disk(
                    &mut p,
                    pos + vec2(0., -unit * 0.24) + look * unit * 0.46,
                    unit * 0.28,
                    NIGHT,
                );
            }
        }
        Egg::Chimes => {
            let span = area.width().min(190.) * 0.45;
            let cursor = (pointer.x - c.x).clamp(-span, span);
            for i in -5..=5 {
                let x = span * i as f32 / 5.;
                let weight = 1. / (1. + ((cursor - x) / (span * 0.25)).powi(2));
                let h = r * (0.23 + weight * (0.85 + 0.48 * (t * 8. + i as f32).sin()));
                let color = LILAC.lerp(MINT, weight);
                let top = c + vec2(x, -h);
                p.line(top, c + vec2(x, h), 2., color.fade(0.87));
                disk(&mut p, top, 2. + weight * 1.7, color);
            }
        }
        Egg::Skiff => {
            let span = area.width().clamp(82., 200.) * 0.5;
            let wave = |x: f32| c + vec2(x * span, r * (0.41 + 0.17 * (x * 7. + t * 4.).sin()));
            for i in -24..24 {
                p.line(wave(i as f32 / 24.), wave((i + 1) as f32 / 24.), 1.45, ICE);
            }
            let at = wave((t * 0.55 - 0.71 + look.x * 0.33).clamp(-0.88, 0.88));
            let mast = at + vec2(look.x * 0.23, -1.34) * r;
            p.line(at, mast, 1.5, GOLD);
            for i in 0..13 {
                let u = i as f32 / 12.;
                let seam = mast.lerp(at, u * 0.72);
                p.line(seam, seam + vec2(u * 0.75, 0.) * r, r * 0.096, Color::WHITE);
            }
            p.line(
                at - vec2(r * 0.48, r * 0.21),
                at + vec2(r * 0.68, -r * 0.21),
                r * 0.33,
                ROSE,
            );
        }
        Egg::Ligature => {
            let unit = (area.width() / 5.5).clamp(15., 37.);
            for (i, letter) in ["M", "e", "c", "t", "a"].iter().enumerate() {
                let x = unit * (i as f32 - 2.);
                let pull = (1. - ((pointer.x - c.x - x) / (unit * 1.7)).abs()).max(0.);
                let at = c + vec2(x, unit * (0.44 * (t * 4. + i as f32).sin() - pull * 0.75));
                let style = crate::widgets::display_style(unit * (1.1 + pull * 0.36));
                let glyph = ui.layout_text(letter, &style);
                ui.painter().glass_text(
                    at - glyph.size * 0.5,
                    &glyph,
                    ICE.lerp(Color::WHITE, pull),
                );
            }
        }
        Egg::Firefly => {
            for i in 0..3 {
                let a = t * 2.7 + i as f32 * TAU / 3.;
                let at =
                    c + vec2(
                        a.sin() * area.width().min(218.) * 0.36,
                        (2. * a).sin() * r * 0.83,
                    ) + look * r * 0.72;
                let color = [GOLD, MINT, ROSE][i];
                let wing = (t * 19. + i as f32).cos().abs();
                for sign in [-1., 1.] {
                    p.line(
                        at,
                        at + vec2(sign * (0.22 + wing * 0.33), -0.37) * r,
                        r * 0.24,
                        ICE.fade(0.68),
                    );
                }
                halo(&mut p, at, r * 0.72, color.fade(0.72));
                disk(&mut p, at, r * 0.18, color);
                disk(&mut p, at + look * r * 0.08, r * 0.075, Color::WHITE);
            }
        }
        _ => unreachable!("only inline art"),
    }
}

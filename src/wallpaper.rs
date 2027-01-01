//! Built-in wallpaper collection. Each family shares one GPU pipeline and
//! all previews run the same program as the window. No arbitrary shader input.
use std::time::Duration;

use rust_glass::accessibility::Role;
use rust_glass::animation::Spring2d;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::state::{Ambience, UiPrefs};
use crate::widgets::fit_text;

macro_rules! shader {
    ($family:literal) => {
        concat!(
            include_str!("wallpaper/common.wgsl"),
            include_str!(concat!("wallpaper/", $family, ".wgsl")),
            include_str!("wallpaper/finish.wgsl")
        )
    };
}

const FAMILIES: [(&str, &str, &str); 6] = [
    ("Тишина", "Quiet", shader!("quiet")),
    ("Земля", "Earth", shader!("earth")),
    ("Космос", "Space", shader!("space")),
    ("Поток", "Flow", shader!("flow")),
    ("Частицы", "Particles", shader!("particles")),
    ("Фракталы", "Fractals", shader!("fractal")),
];

const PER_FAMILY: usize = 5;
pub const COUNT: usize = FAMILIES.len() * PER_FAMILY;

// Stable storage order. The scene number in each family is an explicit WGSL
// branch; palette changes work independently of the shape and motion.
const SCENES: [(&str, &str, [u32; 2]); COUNT] = [
    ("Атлас", "Satin", [0x76E7FF, 0x6050DF]),
    ("Меридиан", "Meridian", [0xF5D49D, 0xC45A75]),
    ("Дымка", "Haze", [0x8EF5D2, 0x375DB5]),
    ("Призма", "Prism", [0xF39BD4, 0x6554CE]),
    ("Опал", "Opal", [0xFFD8B6, 0xDD597B]),
    ("Перевал", "Summit", [0xF6AF9B, 0x657AD2]),
    ("Фьорд", "Fjord", [0x58FCCD, 0x423BC0]),
    ("Дюны", "Dunes", [0xFFD78F, 0xAC455E]),
    ("Лагуна", "Lagoon", [0x7DF6D7, 0x1870B4]),
    ("Муссон", "Monsoon", [0xF8A8AB, 0x2457A1]),
    ("Орбита", "Orbit", [0xFCD5AA, 0x536AC9]),
    ("Спираль", "Spiral", [0xF5A0DA, 0x567CD8]),
    ("Вспышка", "Flare", [0xFFD785, 0xF04043]),
    ("Туманность", "Nebula", [0x75DEFD, 0x8653E0]),
    ("Персеиды", "Perseids", [0x89E6FF, 0x5050C6]),
    ("Волокно", "Threads", [0xFEAE8B, 0x8160FF]),
    ("Зыбь", "Ripples", [0xB9FDFF, 0x3455AC]),
    ("Хром", "Chrome", [0xFFFFE6, 0x789BBC]),
    ("Соты", "Cells", [0xBCFFED, 0x4C8DC7]),
    ("Вихрь", "Whorl", [0xFFDD77, 0xD94262]),
    ("Светлячки", "Fireflies", [0xFDFA87, 0x237464]),
    ("Сакура", "Cherry", [0xFF78AC, 0x7051C7]),
    ("Искры", "Embers", [0xFFBD6A, 0x9E213D]),
    ("Глубина", "Depths", [0x66F2EE, 0x17409B]),
    ("Иней", "Frost", [0xBFEAFF, 0x487AAD]),
    ("Жюлиа", "Julia", [0x75FADD, 0x9141CB]),
    ("Кристалл", "Crystal", [0xCDADFD, 0x5C42B2]),
    ("Дельта", "Delta", [0xFDF187, 0x148082]),
    ("Изолинии", "Contours", [0x94F8C9, 0x18639D]),
    ("Жемчуг", "Pearls", [0x8FF2FF, 0x6034CC]),
];

pub fn name(index: usize) -> &'static str {
    let (ru, en, _) = SCENES[index % COUNT];
    tr(ru, en)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Wallpaper {
    pub index: usize,
    pub speed: f32,
    pub detail: f32,
    pub quality: usize,
    // Preserve each scene's own pair when trying out other wallpapers.
    #[serde(skip_serializing_if = "no_custom_colors")]
    palettes: [Option<[u32; 2]>; COUNT],
}

fn no_custom_colors(colors: &[Option<[u32; 2]>; COUNT]) -> bool {
    colors.iter().all(Option::is_none)
}

impl Default for Wallpaper {
    fn default() -> Self {
        Self {
            index: 0,
            speed: 1.0,
            detail: 0.85,
            quality: 0,
            palettes: [None; COUNT],
        }
    }
}

impl Wallpaper {
    pub fn normalize(&mut self) {
        self.index = self.index.min(COUNT - 1);
        self.quality = self.quality.min(2);
        self.speed = self.speed.clamp(0.1, 2.0);
        self.detail = self.detail.clamp(0.1, 1.0);
        for pair in self.palettes.iter_mut().flatten() {
            *pair = pair.map(|rgb| rgb & 0xFFFFFF);
        }
    }

    pub fn colors(&self, index: usize) -> [Color; 2] {
        let i = index % COUNT;
        self.palettes[i].unwrap_or(SCENES[i].2).map(Color::hex)
    }

    pub fn recolor(&mut self, colors: Option<[Color; 2]>) {
        self.palettes[self.index % COUNT] =
            colors.map(|pair| pair.map(|rgb| rgb.to_hex() & 0xFFFFFF));
    }

    pub fn custom(&self) -> bool {
        self.palettes[self.index % COUNT].is_some()
    }
}

// One clock shared by the root and all visible samples. Quantize only the
// output, never dt: a 144 Hz window shouldn't double the animation speed or
// invalidate the wallpaper texture at every frame of a button press.
#[derive(Clone, Copy, Default)]
struct Clock {
    sampled: Option<u64>,
    phase: f64,
    energy: f32,
    tilt: Spring2d,
    next: f64,
    last: f64,
    pose: Pose,
}

#[derive(Clone, Copy, Default)]
struct Pose {
    t: f32,
    eye: Vec2,
}

fn sample(ctx: &mut Context, prefs: &UiPrefs, reduced: bool) -> Pose {
    let key = Id::new("wallpaper-clock");
    let mut clock: Clock = ctx.get(key);
    if clock.sampled == Some(ctx.frame) {
        return clock.pose;
    }
    clock.sampled = Some(ctx.frame);
    let fx = &prefs.effects;
    let now = ctx.motion.time;
    if !ctx.visible || prefs.reduce_motion || fx.quality == 3 || fx.ambience == Ambience::Still {
        clock.last = now;
        clock.energy = 0.;
        clock.tilt.set(Vec2::ZERO);
        clock.pose.eye = Vec2::ZERO;
        ctx.set(key, clock);
        return clock.pose;
    }
    let period = if reduced {
        1. / 18.
    } else if prefs.wallpaper.quality == 2 {
        1. / 48.
    } else {
        1. / 30.
    };
    let cursor = ctx.input.pointer.filter(|p| ctx.screen.contains(*p));
    let target = cursor.filter(|_| fx.parallax).map_or(Vec2::ZERO, |p| {
        let d = p - ctx.screen.center();
        vec2(
            d.x / ctx.screen.width().max(1.),
            d.y / ctx.screen.height().max(1.),
        )
    });
    let wake = cursor.is_some() && (ctx.input.pressed || ctx.input.delta.length() > 0.);
    let dt = (now - clock.last).max(0.).min(ctx.dt as f64) as f32;
    clock.last = now;
    if wake {
        clock.energy = 1.;
    }
    let moving = clock
        .tilt
        .step_within(target, Tuning::new(0.54, 0.93), dt, 0.0007);
    clock.energy = (clock.energy - dt * 0.52).max(0.);
    let continuous = fx.ambience == Ambience::Continuous;
    let rate = if continuous {
        1.
    } else {
        clock.energy * clock.energy * (3. - 2. * clock.energy)
    };
    clock.phase += f64::from(dt * rate * prefs.wallpaper.speed);
    let active = moving || rate > 0.;
    let playback = f64::from(ctx.motion.rate());
    if !active || now >= clock.next || playback == 0. {
        clock.pose = Pose {
            t: clock.phase as f32,
            eye: clock.tilt.value(),
        };
        clock.next = if !active {
            now
        } else if now - clock.next >= period {
            now + period
        } else {
            clock.next + period
        };
    }
    if active && playback > 0. {
        ctx.request_repaint_after(Duration::from_secs_f64(
            ((clock.next - now) / playback).clamp(0., 0.15),
        ));
    }
    ctx.set(key, clock);
    clock.pose
}

fn resolution(size: Vec2, ppp: f32, limit: u32) -> [u32; 2] {
    let ratio = ppp.min(limit as f32 / size.x.max(size.y).max(1.));
    [size.x, size.y].map(|v| (v * ratio).round().max(1.) as u32)
}

fn reduced(ctx: &mut Context, prefs: &UiPrefs) -> bool {
    prefs.effects.quality >= 2
        || prefs.wallpaper.quality == 1
        || (prefs.effects.quality == 0
            && matches!(
                ctx.get::<Quality>(Id::new("wallpaper-quality")),
                Quality::Reduced | Quality::Low
            ))
}

fn field(
    ctx: &mut Context,
    area: Rect,
    index: usize,
    prefs: &UiPrefs,
    slot: u16,
    limit: u32,
) -> ProceduralImage {
    let low = reduced(ctx, prefs);
    let pose = sample(ctx, prefs, low);
    let detail = prefs.wallpaper.detail;
    ProceduralImage {
        slot,
        source: FAMILIES[index % COUNT / PER_FAMILY].2,
        size: resolution(area.size(), ctx.pixels_per_point, limit),
        time: pose.t,
        detail: if low { detail.min(0.42) } else { detail },
        colors: prefs.wallpaper.colors(index),
        motion: [
            pose.eye.x,
            pose.eye.y,
            (index % PER_FAMILY) as f32,
            f32::from(!prefs.dark),
        ],
    }
}

pub fn background(ctx: &mut Context, prefs: &UiPrefs) -> ProceduralImage {
    let index = prefs.wallpaper.index % COUNT;
    let max_edge = if reduced(ctx, prefs) {
        672
    } else if prefs.wallpaper.quality == 2 {
        1920
    } else {
        1280
    };
    field(ctx, ctx.screen, index, prefs, 1 + index as u16, max_edge)
}

/// Preview used from Developer Mode, isolated from the gallery cache.
pub fn preview(ui: &mut Ui, area: Rect, index: usize, prefs: &UiPrefs) {
    if area.intersects(&ui.clip) {
        let image = field(ui.ctx, area, index, prefs, 200, 720);
        ui.painter().procedural(area, 16., image, 1.);
    }
}

pub fn gallery(ui: &mut Ui, prefs: &mut UiPrefs) {
    let width = ui.available_width();
    let mut group = prefs.wallpaper.index / PER_FAMILY;
    let labels = FAMILIES.map(|(ru, en, _)| tr(ru, en));
    let row = ui.allocate(vec2(width, 40.));
    let selector = Rect::from_min_size(row.min, vec2(168., 38.));
    ui.in_rect("collection", selector, |ui| {
        if ComboBox::new(&mut group, &labels)
            .width(selector.width())
            .show(ui)
        {
            prefs.wallpaper.index = group * PER_FAMILY;
            ui.ctx.request_relayout();
        }
    });
    let text = ui.layout_text(
        name(prefs.wallpaper.index),
        &TextStyle::new(16.).weight(Weight::Semibold),
    );
    let ink = ui.surface.text_color();
    ui.painter().text(
        vec2(row.max.x - text.size.x, row.center().y - text.size.y * 0.5),
        &text,
        ink,
    );
    let gap = 9.;
    let w = (width - gap * 4.) / 5.;
    let h = (w * 0.61).clamp(54., 104.);
    let strip = ui.allocate(vec2(width, h + 26.));
    for n in 0..PER_FAMILY {
        let i = group * PER_FAMILY + n;
        let id = ui.make_id(("wallpaper", i));
        let tile = Rect::from_min_size(strip.min + vec2(n as f32 * (w + gap), 0.), vec2(w, h));
        let hit = Rect::from_min_size(tile.min, vec2(w, h + 24.));
        let response = ui.interact(id, hit, Sense::Click);
        ui.ctx.focusable(id);
        let active = prefs.wallpaper.index == i;
        if let Some(node) = ui.access(id, Role::RadioButton, hit) {
            node.label(name(i)).selected(active);
        }
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if response.clicked() {
            prefs.wallpaper.index = i;
            ui.ctx.request_relayout();
        }
        if !hit.intersects(&ui.clip) {
            continue;
        }
        let press = ui
            .ctx
            .animate_bool(id.with("down"), response.held, Tuning::PRESS);
        let lift = ui
            .ctx
            .animate_bool(id.with("over"), response.hovered, Tuning::SNAP);
        let r = tile.shrink(2. * press).translate(vec2(0., -2. * lift));
        // A pressed thumbnail must not reallocate its render target.
        let image = field(ui.ctx, tile, i, prefs, 100 + i as u16, 256);
        let label = fit_text(ui, name(i), &TextStyle::new(12.5).weight(Weight::Medium), w);
        let accent = ui.ctx.theme.accent;
        let mut p = ui.painter();
        p.fill(r, 12., Color::black(0.18));
        p.procedural(r, 12., image, 1.);
        p.stroke(r, 12., 1., Color::white(0.17 + 0.22 * lift));
        if active {
            p.stroke(r.expand(2.), 14., 2., accent);
            let at = r.max - vec2(15., 15.);
            p.fill(
                Rect::from_center_size(at, Vec2::splat(18.)),
                Corner::Capsule,
                accent,
            );
            p.icon(at, 12., Icon::Check, crate::appearance::on_color(accent));
        }
        p.text_centered(
            Rect::from_center_size(vec2(r.center().x, tile.max.y + 14.), label.size),
            &label,
            ink.fade(if active { 1. } else { 0.78 }),
            1.,
        );
        ui.focus_ring(id, r.expand(3.), 15.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_tracks_scene_and_import_is_bounded() {
        let mut wp = Wallpaper::default();
        wp.recolor(Some([Color::WHITE, Color::BLACK]));
        wp.index = 99;
        wp.speed = 8.;
        wp.detail = 7.;
        wp.quality = 9;
        let mut wp: Wallpaper = serde_json::from_str(&serde_json::to_string(&wp).unwrap()).unwrap();
        wp.normalize();
        assert_eq!((wp.index, wp.speed, wp.detail, wp.quality), (29, 2., 1., 2));
        assert!(!wp.custom());
        assert_eq!(wp.colors(0), [Color::WHITE, Color::BLACK]);
        wp.index = 0;
        wp.recolor(None);
        assert_eq!(wp.colors(0), Wallpaper::default().colors(0));
    }
}

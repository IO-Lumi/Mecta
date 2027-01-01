//! Floating tab bar.

use crate::accessibility::Role;
use crate::animation::Tuning;
use crate::color::Color;
use crate::context::{Context, Cursor, Id, Order, Sense};
use crate::geometry::{Rect, Vec2, lerp, vec2};
use crate::icon::Icon;
use crate::input::Key;
use crate::material::{Corner, Glass};
use crate::paint::Feather;
use crate::text::{TextStyle, Weight};
use crate::ui::Ui;
use crate::widgets::thumb::{ThumbFlex, load_thumb, store_thumb, thumb_rect};

/// Presentation of a tab. Accessible names are kept in every mode.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum TabStyle {
    /// Icon and title, stacked in a narrow rail.
    #[default]
    Combined,
    /// Title without a symbol.
    Text,
    /// Round icon targets with an accessible title.
    Circle,
}

/// A floating glass tab bar. While the selection is dragged it lifts into a
/// clear blob that stands out from the bar.
pub struct TabBar<'a> {
    style: TabStyle,
    selected: &'a mut usize,
    tabs: &'a [(Icon, &'a str)],
}

impl<'a> TabBar<'a> {
    /// Creates a tab bar with an icon and a label per tab.
    pub fn new(selected: &'a mut usize, tabs: &'a [(Icon, &'a str)]) -> Self {
        Self { selected, tabs, style: TabStyle::Combined }
    }

    /// Changes the appearance without changing tab order or input.
    pub fn style(mut self, style: TabStyle) -> Self {
        self.style = style;
        self
    }

    /// Show a floating horizontal dock centered on the given point.
    pub fn show_at(self, ctx: &mut Context, id: Id, center: Vec2) -> bool {
        let layer = ctx.layer(id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, id, Rect::EVERYTHING);
        self.show(&mut ui, id, Some(center))
    }

    /// Place vertical tabs on an existing panel. The panel remains the
    /// optical backdrop, so the lens can extend past its edge during a drag.
    pub fn show_vertical(self, ui: &mut Ui, id: Id) -> bool {
        self.show(ui, id, None)
    }

    fn show(self, ui: &mut Ui, id: Id, dock: Option<Vec2>) -> bool {
        use TabStyle::*;
        let n = self.tabs.len();
        if n == 0 {
            return false;
        }
        let vertical = dock.is_none();
        let width = ui.available_width();
        let rail = vertical && width < 122.;
        let circle = self.style == Circle;
        let stacked = self.style == Combined && (rail || !vertical);
        let label_size = if stacked {
            10.5
        } else if rail {
            11.
        } else {
            14.
        };
        let style = TextStyle::new(label_size).weight(Weight::Semibold);
        let labels: Vec<_> = self.tabs.iter().map(|t| ui.layout_text(t.1, &style)).collect();
        let longest = labels.iter().map(|l| l.size.x).fold(0., f32::max);
        let tile = width.clamp(40., 66.);
        let pitch = if rail {
            tile + 5.
        } else if circle {
            58.
        } else if vertical {
            49.
        } else if stacked {
            77.
        } else {
            (longest + 29.).max(80.)
        };
        let pill = if rail {
            Vec2::splat(tile)
        } else if circle {
            Vec2::splat(48.)
        } else if vertical {
            vec2(width, pitch - 6.)
        } else if stacked {
            vec2(86., 54.)
        } else {
            vec2(pitch, 42.)
        };
        let count = (n - 1) as f32;
        let bar = if let Some(center) = dock {
            Rect::from_center_size(center, pill + vec2(pitch * count, 0.) + Vec2::splat(8.))
        } else {
            ui.allocate(vec2(width, pitch * count + pill.y))
        }
        .snap(ui.ctx.pixels_per_point);
        let center = bar.center();
        let axis = if vertical { vec2(0., 1.) } else { vec2(1., 0.) };
        let at = |i: usize| (i as f32 - count * 0.5) * pitch;
        let clamp = |x: f32| x.clamp(at(0), at(n - 1));
        let nearest = |x: f32| (((clamp(x) - at(0)) / pitch).round() as usize).min(n - 1);
        let before = *self.selected;
        *self.selected = before.min(n - 1);
        let mut drag = None;
        let mut hover = None;
        let mut focus = None;
        let mut cancel = ui.ctx.get::<bool>(id.with("cancel"));
        for (i, tab) in self.tabs.iter().enumerate() {
            let tid = id.with(("tab", i));
            let hit_size = if vertical {
                vec2(if circle { pitch } else { width }, pitch)
            } else {
                vec2(pitch, bar.height())
            };
            let cell = Rect::from_center_size(center + axis * at(i), hit_size);
            let r = ui.interact(tid, cell, Sense::Click);
            if let Some(node) = ui.access(tid, Role::Tab, cell) {
                node.label(tab.1).selected(*self.selected == i);
            }
            ui.ctx.focusable(tid);
            if r.hovered || r.held {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if r.hovered {
                hover = Some(i);
            }
            if r.pressed {
                cancel = false;
            }
            if r.held && ui.ctx.input.take_key(Key::Escape) {
                cancel = true;
            }
            if r.held
                && !cancel
                && let Some(p) = r.pointer
            {
                let x = (p - center).dot(axis);
                let mut off = ui.ctx.get::<f32>(id.with("grab"));
                if r.pressed {
                    off = (ui.ctx.input.press_origin - center).dot(axis) - at(i);
                    ui.ctx.set(id.with("grab"), off);
                }
                // Initially preserve the contact point. Let it converge to the
                // pointer before the next cell, even for an off-centre grab.
                let distance = (p - ui.ctx.input.press_origin).dot(axis).abs();
                let x = x - off * (1. - distance / (pitch * 0.5)).max(0.);
                drag = Some(clamp(x) + crate::widgets::press::rubber_band(x - clamp(x), 9.));
            }
            if r.released {
                // Commit the release coordinate, independent of spring lag.
                if !cancel && let Some(p) = r.pointer.filter(|p| bar.expand(12.).contains(*p)) {
                    *self.selected = nearest((p - center).dot(axis));
                }
                cancel = false;
            } else if r.clicked {
                *self.selected = i;
            }
            if ui.ctx.shows_focus(tid) {
                focus = Some((tid, i));
                let (prev, next) = if vertical { (Key::Up, Key::Down) } else { (Key::Left, Key::Right) };
                let to = if ui.ctx.input.take_key(prev) {
                    Some(i.saturating_sub(1))
                } else if ui.ctx.input.take_key(next) {
                    Some((i + 1).min(n - 1))
                } else {
                    None
                };
                if let Some(to) = to {
                    *self.selected = to;
                    ui.ctx.set_focus(Some(id.with(("tab", to))));
                }
            }
        }
        let ctx = &mut *ui.ctx;
        ctx.set(id.with("cancel"), cancel);
        let mut d = load_thumb(ctx, id);
        let changed = before != *self.selected;
        if changed && d.lift.value < 0.3 && !ctx.theme.reduce_motion {
            d.lift.value = 0.31;
        }
        let target = drag.unwrap_or(at(*self.selected));
        let held = drag.is_some();
        let follow = if held { Tuning::new(0.113, 0.93) } else { Tuning::new(0.30, 0.90) };
        let flex = ThumbFlex::BLOB.liquid(ctx.theme.blob.liquidity);
        let orient = |v: Vec2| if vertical { vec2(v.y, v.x) } else { v };
        let raised = if rail {
            pill + Vec2::splat(15.)
        } else if circle {
            Vec2::splat(67.)
        } else if vertical {
            pill + vec2(17., 15.)
        } else if stacked {
            vec2(112., 77.)
        } else {
            pill + vec2(20., 15.)
        };
        let mut f = d.step_flex(ctx, target, follow, held, orient(pill), orient(raised), flex);
        f.base = orient(f.base);
        f.size = if rail { Vec2::splat((f.size.x * f.size.y).sqrt()) } else { orient(f.size) };
        store_thumb(ctx, id, d);
        let lift = f.lift.clamp(0., 1.);
        let press = ctx.animate_bool(id.with("press"), held, Tuning::new(0.30, 0.74)).max(0.);
        let grow = if ctx.theme.reduce_motion || vertical { 0. } else { press };
        let body = bar.scale_from_center(1. + 0.040 * grow, 1. + 0.030 * grow);
        let pos = |x: f32| center + axis * x * (1. + 0.040 * grow);
        let drop = thumb_rect(ctx, pos(d.pos.value), &f);
        // Keep a square silhouette on a collapsed rail even while lifted.
        // The small change of radius follows the pressure, not the tab index.
        let resting_corner = if rail { Corner::Radius(tile * 0.258) } else { Corner::Capsule };
        let round = if rail {
            Corner::Radius(f.size.x.min(f.size.y) * lerp(0.258, 0.31, lift))
        } else {
            Corner::Stretched { base: f.base, power: if circle { 2. } else { lerp(2.18, 2.3, lift) } }
        };
        let glow = ctx.animate_bool(
            id.with("glow"),
            held,
            if held { Tuning::new(0.16, 1.) } else { Tuning::new(0.5, 1.) },
        );
        let mut glow_at: Vec2 = ctx.get(id.with("glow at"));
        if held && let Some(p) = ctx.input.pointer {
            glow_at = p.max(body.min).min(body.max) - center;
            ctx.set(id.with("glow at"), glow_at);
        }
        let glow_at = center + glow_at;
        let mut surface = ui.surface;
        if !vertical {
            let mut g = Glass::new(body, Corner::Capsule, ctx.theme.regular);
            let a = ctx.prepare_glass(id, &mut g, true);
            g = g.glow(glow_at, glow * lerp(0.5, 0.2, a.darkness));
            g.brightness = 0.03 * press;
            surface = a.surface();
            ui.painter().glass(&g);
        }
        let ctx = &mut *ui.ctx;
        let darkness = surface.darkness();
        let accent = ctx.theme.accent.lerp(surface.text_color(), if darkness > 0.5 { 0.52 } else { 0.28 });
        // At the clearest setting the blob is pure glass. Towards tinted it gets
        // a milky body under the labels and bends less.
        let veil = ctx.theme.tab_blob_veil();
        let mut m = ctx.theme.blob;
        m.refraction *= 1.0 - 0.55 * veil;
        m.pinch *= 1.0 - 0.6 * veil;
        m.dispersion *= 1.0 - 0.7 * veil;
        m.inner_glow += 0.10 * veil;
        m.rim *= 1.52;
        m.rim_width *= 1.35;
        m.rim_base = 0.22;
        m.depth *= 1.28;
        m.magnify += 0.048 * lift;
        m.shadow_tint = 0.64;
        m.shadow *= 1.34;
        m.saturation = 1.29;
        m.dark_edge = 0.24;
        m.dispersion *= 0.65;
        m.light_spill += 0.13 * m.rim;
        // The lens stays clear on dark glass, where light would turn it milky.
        let mut lens =
            Glass::new(drop, round, m).presence(lift).glow(glow_at, glow * lerp(0.45, 0.12, darkness));
        let contact = (glow_at - drop.center()) / drop.height().max(1.);
        let bend = f.bend
            + if ctx.theme.pointer_light && !ctx.theme.reduce_motion {
                glow * (contact.x * 0.87 - contact.y * 0.42).clamp(-0.74, 0.74)
            } else {
                0.
            };
        lens.light_bend = bend;
        lens.darkness = darkness;
        // The labels bend on their own, and only over the bar: the caps that
        // stand proud of it belong to the lens.
        let mut m = ctx.theme.blob_labels;
        if vertical || self.style != Combined {
            // The smaller vertical rail leaves less room for a clear edge.
            m = m.scaled(if circle {
                0.72
            } else if rail {
                0.34
            } else {
                0.52
            });
            m.sideways = 0.;
            m.dispersion *= 0.45;
        }
        m.refraction *= 1.0 - 0.55 * veil;
        m.dispersion *= 1.0 - 0.7 * veil;
        let mut warp = Glass::new(drop, round, m).presence(lift);
        warp.light_bend = bend;
        warp.darkness = darkness;
        let milk = Color::WHITE
            .lerp(ctx.theme.accent.lerp(Color::gray(0.16), 0.60), darkness)
            .alpha(veil * veil * lift);
        let shade = if vertical {
            ctx.theme.fill(ctx.theme.accent).alpha(lerp(0.12, 0.20, darkness))
        } else {
            Color::black(lerp(0.09, 0.50, darkness))
        };
        let base = if vertical && lift < 0.999 {
            let mut resting = ctx.theme.clear.scaled(0.72);
            resting.tint = Some(shade);
            resting.rim *= 0.84;
            resting.shadow *= 0.45;
            resting.inner_glow *= 0.65;
            Some(Glass::new(drop, round, resting).darkness(darkness).presence(1. - lift))
        } else {
            None
        };
        let mut p = ui.painter();
        if let Some(i) = hover.filter(|i| *i != *self.selected && !held) {
            p.fill(Rect::from_center_size(pos(at(i)), pill), resting_corner, surface.text_color().fade(0.07));
        }
        if let Some(rest) = base {
            p.glass(&rest);
        } else if !vertical {
            p.fill(drop, round, shade.fade((1. - lift * 1.5).max(0.)));
        }
        p.fill(drop, round, milk);
        let draw = |p: &mut crate::Painter, c: Color, k: f32| {
            for (i, label) in labels.iter().enumerate() {
                let at = pos(at(i));
                let lr = |v| Rect::from_center_size(v, label.size);
                let fit = |w: f32| k.min(w / label.size.x.max(1.));
                match self.style {
                    Circle => p.icon(at, 22. * k, self.tabs[i].0, c),
                    Text => p.text_centered(lr(at), label, c, fit(pill.x - 5.)),
                    Combined if stacked => {
                        p.icon(at - vec2(0., 7.5) * k, 22. * k, self.tabs[i].0, c);
                        p.text_centered(lr(at + vec2(0., 14.5) * k), label, c, fit(pill.x - 3.));
                    }
                    Combined => {
                        let left = at.x - pill.x * 0.5;
                        p.icon(vec2(left + 24., at.y), 19. * k, self.tabs[i].0, c);
                        p.text_centered(
                            lr(vec2(left + 45. + label.size.x * 0.5, at.y)),
                            label,
                            c,
                            fit(pill.x - 57.),
                        );
                    }
                }
            }
        };
        let out = p.add_mask(drop, round, true, Feather::default());
        p.with_mask(out, |p| draw(p, surface.text_color(), 1.));
        if lift > 0.001 {
            p.glass(&lens);
        }
        let inside = p.add_mask(drop, round, false, Feather::default());
        p.with_mask(inside, |p| draw(p, accent, 1. + lift * if rail || !stacked { 0.10 } else { 0.18 }));
        if lift > 0.001 {
            let over = p.add_mask(
                body.shrink(2.),
                if vertical { Corner::Radius(12.) } else { Corner::Capsule },
                false,
                Feather { left: 5., top: 5., right: 5., bottom: 5. },
            );
            p.with_mask(over, |p| p.glass(&warp));
        }
        if let Some((tid, i)) = focus {
            ui.focus_ring(tid, Rect::from_center_size(pos(at(i)), pill), resting_corner);
        }
        changed
    }
}

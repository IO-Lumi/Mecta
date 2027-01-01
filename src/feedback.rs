//! Transient, non-modal feedback. Only the most recent status is shown.
//! Errors also remain at their source, with an explicit way to retry.
use crate::{Mecta, i18n::tr, widgets::fit_text};
use rust_glass::accessibility::Role;
use rust_glass::prelude::*;
use std::time::Duration;

struct Notice {
    icon: Icon,
    text: String,
    until: f64,
    spring: Spring,
}
pub trait Notify {
    fn notify(&mut self, icon: Option<Icon>, message: impl Into<String>);
}
impl Notify for Context {
    fn notify(&mut self, icon: Option<Icon>, message: impl Into<String>) {
        let key = Id::new("notice");
        let prev: Option<Notice> = self.take(key);
        let spring = prev.map_or(Spring::new(0.0), |n| n.spring);
        let icon = icon.unwrap_or(Icon::Info);
        let until = self.time + if icon == Icon::Warning { 4.8 } else { 2.6 };
        self.set(
            key,
            Some(Notice {
                icon,
                text: message.into(),
                until,
                spring,
            }),
        );
        self.request_repaint();
    }
}

pub fn show(ctx: &mut Context, app: &Mecta) {
    let key = Id::new("notice");
    let pending: Option<Notice> = ctx.take(key);
    let failed = app.writer.error.lock().unwrap().is_some();
    let mut entry = if failed {
        Notice {
            icon: Icon::Warning,
            text: tr("Не удалось сохранить. Повторить", "Save failed. Retry").into(),
            until: ctx.time + 1.0,
            spring: Spring::new(1.0),
        }
    } else if let Some(n) = pending {
        n
    } else {
        return;
    };
    let remaining = entry.until - ctx.time;
    let visible = remaining > 0.0;
    if ctx.theme.reduce_motion {
        entry.spring.set(if visible { 1.0 } else { 0.0 });
    } else if entry.spring.step(
        if visible { 1.0 } else { 0.0 },
        if visible {
            app.state.prefs.effects.spring()
        } else {
            Tuning::SNAP
        },
        ctx.dt,
    ) {
        ctx.request_repaint();
    }
    if !visible && entry.spring.value <= 0.002 {
        return;
    }
    if visible && !failed {
        ctx.request_repaint_after(Duration::from_secs_f64(remaining));
    }
    let k = entry.spring.value;
    let screen = ctx.screen;
    let layer = ctx.layer(key, Order::Toast);
    let mut ui = Ui::new(ctx, layer, key, screen);
    let limit = (screen.width() - 110.0).min(510.0);
    let text = fit_text(
        &mut ui,
        &entry.text,
        &TextStyle::new(13.5).weight(Weight::Semibold),
        limit,
    );
    let w = text.size.x + 88.0;
    let dock = app.nav_dock.value.clamp(0.0, 1.0);
    let y = screen.max.y - (46.0 + 86.0 * dock) + (1.0 - k) * 36.0;
    let r = Rect::from_center_size(vec2(screen.center().x, y), vec2(w, 49.0));
    let mut glass = Glass::new(r, Corner::Capsule, ui.ctx.theme.thick).presence(k);
    let surface = ui
        .ctx
        .prepare_glass(key.with("surface"), &mut glass, false)
        .surface();
    let id = key.with("action");
    let resp = ui.interact(id, r, Sense::Click);
    if let Some(node) = ui.access(id, Role::Button, r) {
        node.label(entry.text.clone());
    }
    ui.ctx.focusable(id);
    if resp.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let icon_color = match entry.icon {
        Icon::Warning => crate::blocks::danger(surface.darkness() > 0.5),
        Icon::Check => {
            if surface.darkness() > 0.5 {
                Color::hex(0x54dfa9)
            } else {
                Color::hex(0x007653)
            }
        }
        _ => surface.text_color(),
    };
    ui.opacity = k.clamp(0.0, 1.0);
    let badge_fill = ui.ctx.theme.fill(icon_color.alpha(0.14));
    let mut p = ui.painter();
    p.glass(&glass);
    let badge = Rect::from_center_size(vec2(r.min.x + 26.0, y), Vec2::splat(30.0));
    p.fill(badge, Corner::Capsule, badge_fill);
    p.icon(badge.center(), 17.0, entry.icon, icon_color);
    p.text(
        vec2(r.min.x + 50.0, y - text.size.y * 0.5),
        &text,
        surface.text_color(),
    );
    p.icon(
        vec2(r.max.x - 19.0, y),
        14.0,
        if failed { Icon::Download } else { Icon::Close },
        surface.secondary_color(),
    );
    ui.focus_ring(id, r, Corner::Capsule);
    if resp.clicked {
        if failed {
            app.save();
        } else {
            entry.until = ui.ctx.time;
        }
        ui.ctx.request_repaint();
    }
    if !failed {
        ui.ctx.set(key, Some(entry));
    }
}

/// Droplets collapse into the actual brand mark. This never intercepts input
/// and never delays a ready screen. While waiting for disk, keep them moving.
pub fn drops(ctx: &mut Context, center: Vec2, size: f32, progress: f32, waiting: bool) {
    let t = progress.clamp(0.0, 1.0);
    if t >= 1.0 || ctx.theme.reduce_motion {
        return;
    }
    let time = ctx.time as f32;
    let layer = ctx.layer(Id::new("brand-drops"), Order::Popup);
    let k = 1.0 - rust_glass::geometry::smoothstep(0.06, 0.84, t);
    let shapes = (0..3)
        .map(|i| {
            let d = i as f32 - 1.0;
            let y = if waiting {
                (time * 5.0 + d * 1.8).sin() * 0.16
            } else {
                -(t * 4.5 + d).sin() * 0.34
            };
            let pos = center + vec2(d * size * 0.87, y * size) * k;
            GlassShape::new(
                Rect::from_center_size(pos, Vec2::splat(size * (0.5 + 0.48 * (1.0 - k)))),
                Corner::Capsule,
            )
        })
        .collect();
    let mut glass = Glass::group(shapes, ctx.theme.regular)
        .fuse(size * 0.52)
        .presence(1.0 - rust_glass::geometry::smoothstep(0.5, 1.0, t))
        .glow(center + vec2((t - 0.5) * size * 2.0, -size * 0.1), 0.7);
    ctx.prepare_glass(Id::new("drops-glass"), &mut glass, false);
    let screen = ctx.screen;
    ctx.painter(layer, screen).glass(&glass);
    ctx.request_repaint();
}

#[cfg(test)]
pub fn visible(ctx: &mut Context) -> bool {
    let notice: Option<Notice> = ctx.take(Id::new("notice"));
    let shown = notice.is_some();
    ctx.set(Id::new("notice"), notice);
    shown
}

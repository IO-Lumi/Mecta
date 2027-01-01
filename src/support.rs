//! Project support. The GitHub address is the only external destination.
use crate::feedback::Notify;
use crate::i18n::tr;
use crate::scene::{Pose, inks};
use crate::state::VERSION;
use crate::widgets::{GlassButton, fit_text};
use crate::{Mecta, motion};
use rust_glass::accessibility::Role;
use rust_glass::context::HostCommand;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::scroll_offset;

pub const REPOSITORY: &str = "https://github.com/IO-Lumi/Mecta";

pub fn page(ui: &mut Ui, app: &mut Mecta) {
    motion::begin(ui.ctx, &app.state.prefs);
    let compact = ui.available_width() < 710. || ui.available_height() < 620.;
    let primary = app.bg_ink().primary;
    let height = (ui.available_height() - 230.).clamp(268., 435.);
    ScrollArea::new()
        .id("support-scroll")
        .insets(14., 26.)
        .fade(8., 16.)
        .show(ui, |ui| {
            ui.with_max_width(920., |ui| {
                ui.spacing = if compact { 12. } else { 18. };
                let header = ui.allocate(vec2(ui.available_width(), 46.));
                let title = ui.layout_text(
                    "SUPPORT",
                    &crate::widgets::display_style(ui.ctx.theme.title_size),
                );
                let k = motion::reveal(ui.ctx, "support-head");
                motion::with_fade(ui, k, |ui| {
                    ui.painter().glass_text(
                        vec2(
                            header.min.x,
                            header.center().y - title.size.y * 0.5 + motion::rise(k),
                        ),
                        &title,
                        primary,
                    );
                });
                let area = ui.allocate(vec2(ui.available_width(), height));
                let k = motion::reveal(ui.ctx, "support-project");
                motion::with_fade(ui, k, |ui| {
                    project(ui, area.translate(vec2(0., motion::rise(k))), app, compact)
                });
                let area =
                    ui.allocate(vec2(ui.available_width(), if compact { 90. } else { 108. }));
                let k = motion::reveal(ui.ctx, "support-boosty");
                motion::with_fade(ui, k, |ui| {
                    coming_soon(ui, area.translate(vec2(0., motion::rise(k))), app)
                });
            });
        });
    let offset = scroll_offset(ui, "support-scroll").y;
    app.note_scroll(ui, offset);
}

fn project(ui: &mut Ui, area: Rect, app: &Mecta, small: bool) {
    let fx = &app.state.prefs.effects;
    let pose = Pose::sample(ui.ctx, ui.make_id("support-pose"), area, fx);
    let radius = fx.radius;
    let colors = inks(ui.ctx.theme.fill(ui.ctx.theme.accent));
    let pad = if small { 22. } else { 38. };
    let left = area.min.x + pad;
    let icon_size = (area.width() * 0.32).min(area.height() * 0.75);
    let art_center = vec2(area.max.x - icon_size * 0.57 - pad, area.center().y);
    let text_w = area.width() - pad * 2. - icon_size * 1.14 - 10.;
    let title = fit_text(
        ui,
        tr("Поддержать Mecta", "Support Mecta"),
        &TextStyle::new(if small { 26. } else { 37. }).weight(Weight::Bold),
        text_w,
    );
    let sub = ui.layout_text(
        tr(
            "Следите за релизами, сообщайте об ошибках и предлагайте идеи на GitHub.",
            "Follow releases, report bugs and suggest new ideas on GitHub.",
        ),
        &TextStyle::new(if small { 14. } else { 16. }).wrap(text_w.min(415.)),
    );
    let name = ui.layout_text(
        "IO-Lumi / Mecta",
        &TextStyle::new(13.5).weight(Weight::Semibold),
    );
    let top = area.center().y
        - (name.size.y + title.size.y + sub.size.y + if small { 100. } else { 124. }) * 0.5;
    crate::surprises::observe(
        ui,
        crate::surprises::Spot::Star,
        Rect::from_center_size(vec2(left + 9., top + name.size.y * 0.5), Vec2::splat(30.)),
    );
    let title_y = top + name.size.y + if small { 16. } else { 22. };
    crate::surprises::observe(
        ui,
        crate::surprises::Spot::Dedication,
        Rect::from_min_size(vec2(left, title_y), title.size),
    );
    let sub_y = title_y + title.size.y + 10.;
    let bottom = sub_y + sub.size.y + if small { 22. } else { 32. };
    {
        let mut p = ui.painter();
        p.ribbon(area, radius, colors, 1.35 + pose.phase, 0.5, pose.offset);
        p.gradient(
            area,
            radius,
            Color::hex(0x04081a).alpha(0.9),
            Color::hex(0x04081a).alpha(0.02),
            vec2(1.13, 0.),
        );
        p.stroke(area, radius, 1., Color::white(0.21));
        p.icon(
            vec2(left + 9., top + name.size.y * 0.5),
            17.,
            Icon::Star,
            Color::hex(0xffcc66),
        );
        p.text(vec2(left + 25., top), &name, Color::white(0.87));
        p.glass_text(vec2(left, title_y), &title, Color::WHITE);
        p.text(vec2(left, sub_y), &sub, Color::white(0.85));
    }
    if let Some(node) = ui.access(ui.make_id("support-about"), Role::Label, area) {
        node.label(format!("Mecta {VERSION} · IO-Lumi · GitHub"));
    }
    heart(ui, app, art_center, icon_size, pose);
    let w = if small { 176. } else { 214. };
    let buttons = Rect::from_min_size(vec2(left, bottom), vec2(w + 65., 49.));
    ui.in_rect("support-actions", buttons, |ui| {
        ui.horizontal(|ui| {
            let open = tr("Открыть GitHub", "Open GitHub");
            let button = GlassButton::new(open).icon(Icon::Share).width(w);
            let button = if small { button } else { button.large() };
            if ui
                .add(button.tinted(Color::WHITE))
                .on_hover_text(ui, REPOSITORY)
                .clicked()
            {
                ui.ctx
                    .host_commands
                    .push(HostCommand::OpenUrl(REPOSITORY.into()));
            }
            let copy = tr("Копировать ссылку GitHub", "Copy GitHub link");
            let button = GlassButton::icon_only(Icon::Copy);
            let response = ui
                .add(if small { button } else { button.large() })
                .on_hover_text(ui, copy);
            ui.ctx.access_label(response.id, copy);
            if response.clicked() {
                ui.ctx.copy_text(REPOSITORY);
                ui.ctx
                    .notify(Some(Icon::Check), tr("Ссылка скопирована", "Link copied"));
            }
        });
    });
}

fn coming_soon(ui: &mut Ui, area: Rect, app: &Mecta) {
    let surface = ui.glass(
        ui.make_id("support-upcoming"),
        area,
        app.state.prefs.effects.radius,
        ui.ctx.theme.thick,
        false,
    );
    let ink = surface.text_color();
    let sub = surface.secondary_color();
    let center = vec2(area.min.x + 46., area.center().y);
    let title = ui.layout_text("Boosty", &TextStyle::new(19.).weight(Weight::Semibold));
    let note = ui.layout_text(
        tr("Поддержка автора", "Support the creator"),
        &TextStyle::new(13.),
    );
    let tag = tr("Скоро", "Coming soon");
    let badge = ui.layout_text(tag, &TextStyle::new(13.).weight(Weight::Semibold));
    if let Some(node) = ui.access(ui.make_id("boosty-status"), Role::Label, area) {
        node.label(format!("Boosty · {tag}"));
    }
    let chip = Rect::from_center_size(
        vec2(area.max.x - 35. - badge.size.x * 0.5, center.y),
        vec2(badge.size.x + 22., 28.),
    );
    crate::surprises::observe(ui, crate::surprises::Spot::Soon, chip);
    let orange = ui.ctx.theme.fill(Color::hex(0xff803e));
    let mut p = ui.painter();
    p.fill(
        Rect::from_center_size(center, Vec2::splat(46.)),
        15.,
        orange.alpha(0.17),
    );
    p.icon(center, 24., Icon::Heart, orange);
    p.text(
        vec2(center.x + 40., center.y - title.size.y - 1.),
        &title,
        ink,
    );
    p.text(vec2(center.x + 40., center.y + 3.), &note, sub);
    p.fill(chip, Corner::Capsule, ink.fade(0.09));
    p.text_centered(chip, &badge, sub, 1.);
}

fn heart(ui: &mut Ui, app: &Mecta, at: Vec2, diameter: f32, pose: Pose) {
    use std::f32::consts::{PI, TAU};
    let fx = &app.state.prefs.effects;
    let id = ui.make_id("project-heart");
    let area = Rect::from_center_size(at, Vec2::splat(diameter * 0.82));
    crate::surprises::observe(ui, crate::surprises::Spot::Heart, area);
    let response = ui.interact(id, area, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::Button, area) {
        node.label(tr("Сердце Mecta", "Mecta heart"));
    }
    if response.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let touch = crate::scene::Touch::sample(ui, &response, true, fx);
    let still = ui.ctx.theme.reduce_motion || fx.quality == 3;
    let mut state: bool = ui.ctx.get(id.with("orbit"));
    if response.clicked() && crate::surprises::sequence(ui.ctx, id.with("beats"), 7) {
        state = !state;
        ui.ctx.set(id.with("orbit"), state);
    }
    let over = id.with("over");
    if response.hovered && !ui.ctx.get::<bool>(over) {
        ui.ctx.set(id.with("awake"), ui.ctx.motion.time);
    }
    ui.ctx.set(over, response.hovered);
    let entrance = ui.ctx.try_get::<f64>(id.with("awake")).map_or(1., |start| {
        ((ui.ctx.motion.time - start) as f32 * fx.speed / 0.76).min(1.)
    });
    if entrance < 1. && !still {
        ui.ctx.request_repaint();
    }
    let beat = if still {
        0.
    } else {
        let t = entrance.min(touch.pulse);
        let thump = |at: f32, width: f32| {
            ((1. - ((t - at) / width).abs()).max(0.) * PI * 0.5)
                .sin()
                .powi(2)
        };
        thump(0.17, 0.17) + 0.65 * thump(0.44, 0.21)
    };
    let center = at + (touch.tilt * 0.032 - pose.offset * 0.48) * diameter;
    let size = diameter * 0.73 * touch.scale() * (1. + beat * 0.036);
    let ball = Rect::from_center_size(center, Vec2::splat(size));
    let rose = ui.ctx.theme.fill(Color::hex(0xff517d));
    let blue = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let accent = blue.lerp(
        rose,
        if state {
            0.92
        } else {
            0.18 + touch.hover * 0.48
        },
    );
    crate::scene::lens(ui, id, ball, accent.alpha(0.21), &touch, fx);
    let icon_size = size * (0.51 + 0.087 * beat);
    let mut p = ui.painter();
    let fill = if state {
        rose.lerp(Color::WHITE, 0.24)
    } else {
        Color::WHITE.lerp(rose, touch.hover * 0.17)
    };
    let anchor = center - touch.tilt * (icon_size * 0.042);
    p.icon(
        anchor + vec2(0., icon_size * 0.024),
        icon_size,
        Icon::Heart,
        accent.alpha(0.72),
    );
    p.icon(anchor, icon_size, Icon::Heart, fill);
    if state || (!still && touch.pulse < 1.) {
        let t = if still { 1. } else { touch.pulse };
        for i in 0..if state { 12 } else { 7 } {
            let n = i as f32;
            let density = if state { 12. } else { 7. };
            let angle = n * TAU / density - PI * 0.47
                + (1. - t).powi(2) * if state { 2.65 } else { 0.33 }
                + pose.phase * 0.37;
            let q = (i % 3) as f32;
            let distance = (0.24 + 0.22 * (1. - (1. - t).powi(3)) + 0.019 * q) * diameter;
            let xy = center + vec2(angle.cos(), angle.sin()) * distance;
            let opacity = if state { 0.92 } else { (PI * t).sin().max(0.) };
            let size = diameter * (0.035 + 0.013 * q);
            p.icon(
                xy,
                size,
                Icon::Heart,
                rose.lerp(Color::WHITE, 0.12 + 0.39 * q).alpha(opacity),
            );
        }
    }
    ui.focus_ring(id, area, Corner::Capsule);
}

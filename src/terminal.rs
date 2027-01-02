//! Interactive About panel. The wordmark and the rotating trefoil are
//! painted in a fixed cell grid, even when the OS lacks a monospace font.

use crate::feedback::Notify;
use crate::i18n::tr;
use crate::state::{APP_NAME, VERSION, config_path};
use crate::widgets::fit_text;
use crate::{Mecta, about, motion};
use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use std::f32::consts::TAU;
use std::time::Duration;

use crate::support::REPOSITORY;

include!("identity_art.rs");

fn mono(ui: &mut Ui, r: Rect, text: &str, size: f32, color: Color) {
    let layout = fit_text(
        ui,
        text,
        &TextStyle::new(size).mono().weight(Weight::Medium),
        r.width(),
    );
    ui.painter().text(
        vec2(r.min.x, r.center().y - layout.size.y * 0.5),
        &layout,
        color,
    );
}

fn action(ui: &mut Ui, r: Rect, name: &str, text: &str, ink: Color) -> bool {
    let id = ui.make_id(("terminal-action", name));
    let response = ui.interact(id, r, Sense::Click);
    if let Some(node) = ui.access(id, Role::Button, r) {
        node.label(name);
    }
    ui.ctx.focusable(id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("press"), response.held, Tuning::PRESS);
    let title = fit_text(
        ui,
        text,
        &TextStyle::new(12.).mono().weight(Weight::Semibold),
        r.width() - 6.,
    );
    let button = r.shrink(press);
    let mut p = ui.painter();
    p.fill(button, 8., ink.alpha(0.075 + 0.15 * hover));
    p.stroke(button, 8., 1., ink.alpha(0.18 + 0.38 * hover));
    p.text_centered(button, &title, ink, 1.);
    ui.focus_ring(id, r, 8.);
    response.clicked()
}

#[derive(Default, Clone, Copy)]
struct Session {
    frame: u64,
    time: f32,
    start: f64,
    paused: bool,
    revealed: bool,
    wire: bool,
}

/// Keep the product mark distinct from the monospaced, interactive print.
fn identity(ui: &mut Ui, app: &Mecta) -> bool {
    use crate::surprises::{Spot, observe};
    let width = ui.available_width();
    let small = width < 670.;
    let dark = app.bg_ink();
    let row = ui.allocate(vec2(width, if small { 106. } else { 142. }));
    let edge = if small { 74. } else { 104. };
    let center = vec2(row.min.x + 14. + edge * 0.5, row.center().y);
    let logo = Rect::from_center_size(center, Vec2::splat(edge));
    let id = ui.make_id("identity");
    let r = ui.interact(id, logo, Sense::Click);
    let touch = crate::scene::Touch::sample(ui, &r, true, &app.state.prefs.effects);
    let pulse = (std::f32::consts::PI * touch.pulse).sin().max(0.);
    let art = Rect::from_center_size(
        center + touch.tilt * 3.,
        Vec2::splat(edge * (touch.scale() + 0.055 * pulse)),
    );
    ui.ctx.focusable(id);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(n) = ui.access(id, Role::Button, logo) {
        n.label(tr("Логотип Mecta", "Mecta logo"));
    }
    observe(ui, Spot::Logo, logo);
    crate::onboarding::draw_app_icon(ui, app, art);
    let color = ui.ctx.theme.fill(Color::hex(0xff912e));
    if pulse > 0. {
        ui.painter().stroke(
            art.expand(4. + 14. * touch.pulse),
            art.width() * 0.32,
            1.8,
            color.alpha(pulse * 0.78),
        );
    }
    ui.focus_ring(id, logo, edge * 0.27);
    let x = logo.max.x + if small { 16. } else { 24. };
    let name = ui.layout_text(
        APP_NAME,
        &crate::widgets::display_style(if small { 27. } else { 36. }),
    );
    let version = format!("v{VERSION}   ·   Fushiguro megumi");
    let desc = ui.layout_text(
        &version,
        &TextStyle::new(if small { 14. } else { 16. }).weight(Weight::Medium),
    );
    let y = center.y - (name.size.y + desc.size.y + 4.) * 0.5;
    let version_rect = Rect::from_min_size(vec2(x, y + name.size.y + 4.), desc.size);
    observe(
        ui,
        Spot::Wordmark,
        Rect::from_min_size(vec2(x, y), name.size),
    );
    observe(ui, Spot::Version, version_rect);
    if let Some(n) = ui.access(id.with("version"), Role::Label, version_rect) {
        n.label(version);
    }
    let mut p = ui.painter();
    p.glass_text(vec2(x, y), &name, dark.primary);
    p.text(version_rect.min, &desc, dark.primary.fade(0.82));
    r.clicked()
}

pub fn page(ui: &mut Ui, app: &mut Mecta) {
    let replay = identity(ui, app);
    app.brand.ensure_about(ui.ctx);
    let id = ui.make_id("ascii-terminal");
    let mut state: Session = ui.ctx.get(id);
    if state.frame == 0 || state.frame + 1 < ui.ctx.frame {
        state = Session {
            start: ui.ctx.motion.time,
            ..Default::default()
        };
    }
    state.frame = ui.ctx.frame;
    let fx = &mut app.state.prefs.effects;
    let reduced = ui.ctx.theme.reduce_motion || fx.quality == 3;
    let width = ui.available_width();
    let small = width < 680.;
    let head_h = 48.;
    let art_h = if small { 152. } else { 198. };
    let card = ui.allocate(vec2(width, head_h + art_h + 144.));
    let radius = fx.radius;
    let margin = if small { 14. } else { 22. };
    let panel = card;
    let inner = panel.shrink2(vec2(margin, 0.));
    let head = Rect::from_min_size(inner.min, vec2(inner.width(), head_h));
    let art = Rect::from_min_size(head.min + vec2(0., head_h), vec2(inner.width(), art_h));
    let tones = [
        Color::hex(0x54f4bd),
        Color::hex(0xffb565),
        Color::hex(0x81d8ff),
        Color::hex(0xd0a6ff),
    ];
    let ink = motion::color(
        ui.ctx,
        id.with("phosphor"),
        tones[fx.terminal_tone],
        fx.speed,
    );
    let white = ink.lerp(Color::WHITE, 0.87);
    let muted = white.fade(if ui.ctx.theme.increase_contrast {
        0.91
    } else {
        0.68
    });
    let bg = Color::hex(0x050a11);
    {
        let mut p = ui.painter();
        p.gradient(panel, radius - 4., bg.lerp(ink, 0.06), bg, vec2(0.52, 0.75));
        p.stroke(panel, radius - 4., 1., ink.alpha(0.24));
        for y in [head.max.y, art.max.y] {
            p.line(
                vec2(inner.min.x, y),
                vec2(inner.max.x, y),
                1.,
                ink.alpha(0.17),
            );
        }
    }
    let top = head.min.x;
    mono(
        ui,
        head,
        if small {
            ">_  mecta"
        } else {
            ">_  mecta  --about"
        },
        14.,
        ink,
    );
    let colors_x = head.max.x - 132. - if reduced { 0. } else { 44. };
    for (i, (tone, title)) in tones
        .into_iter()
        .zip([
            tr("Мята", "Mint"),
            tr("Янтарь", "Amber"),
            tr("Лазурь", "Azure"),
            tr("Лаванда", "Lavender"),
        ])
        .enumerate()
    {
        let target = Rect::from_center_size(
            vec2(colors_x + 16. + 32. * i as f32, head.center().y),
            Vec2::splat(30.),
        );
        let key = id.with(("tone", i));
        let resp = ui.interact(key, target, Sense::Click);
        ui.ctx.focusable(key);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let active = fx.terminal_tone == i;
        if let Some(node) = ui.access(key, Role::RadioButton, target) {
            node.label(title).selected(active);
        }
        let pop = ui
            .ctx
            .animate_bool(key, active || resp.hovered, fx.spring());
        let dot = Rect::from_center_size(target.center(), Vec2::splat(12. + 2. * pop));
        ui.painter().fill(dot, Corner::Capsule, tone);
        if active {
            ui.painter()
                .stroke(dot.expand(4.), Corner::Capsule, 1.5, tone);
        }
        ui.focus_ring(key, target, Corner::Capsule);
        if resp.clicked() {
            fx.terminal_tone = i;
        }
    }
    if !reduced {
        let button =
            Rect::from_center_size(vec2(head.max.x - 18., head.center().y), vec2(36., 28.));
        let label = if state.paused {
            tr("Продолжить вращение", "Resume rotation")
        } else {
            tr("Приостановить вращение", "Pause rotation")
        };
        if action(
            ui,
            button,
            label,
            if state.paused { ">" } else { "II" },
            ink,
        ) {
            state.paused = !state.paused;
        }
    }
    let size = (art.height() - 10.).min(art.width() * 0.32);
    let object = Rect::from_center_size(
        vec2(art.max.x - size * 0.5, art.center().y),
        Vec2::splat(size),
    );
    let left_w = object.min.x - top - if small { 4. } else { 22. };
    let mark = Rect::from_center_size(
        vec2(
            top + left_w * 0.5,
            art.center().y - if small { 21. } else { 29. },
        ),
        vec2(left_w, art.height() * 0.50),
    );
    crate::surprises::observe(ui, crate::surprises::Spot::Mark, mark);
    crate::surprises::observe(ui, crate::surprises::Spot::Knot, object);
    let name_id = id.with("wordmark");
    let response = ui.interact(name_id, mark, Sense::Click);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    ui.ctx.focusable(name_id);
    if let Some(node) = ui.access(name_id, Role::Button, mark) {
        node.label(APP_NAME)
            .value(format!("{} {VERSION}", tr("Версия", "Version")));
    }
    if replay || response.clicked() {
        state.start = ui.ctx.motion.time;
        if response.clicked() && crate::surprises::sequence(ui.ctx, name_id, 5) {
            state.wire = !state.wire;
        }
    }
    let elapsed = (ui.ctx.motion.time - state.start) as f32 * fx.speed;
    let progress = if reduced {
        1.
    } else {
        (elapsed / 0.82).clamp(0., 1.)
    };
    let shake = about::shake_offset(ui, name_id, response.clicked(), reduced);
    wordmark(ui, mark.translate(vec2(shake, 0.)), ink, progress);
    ui.focus_ring(name_id, mark, 10.);
    if art.intersects(&ui.clip) {
        if !reduced && !state.paused && ui.ctx.motion.rate() > 0. {
            state.time += ui.ctx.dt * fx.speed;
            ui.ctx
                .request_repaint_after(Duration::from_millis(if fx.quality == 2 {
                    66
                } else {
                    41
                }));
        }
        if progress < 1. {
            ui.ctx.request_repaint();
        }
        draw_knot(ui, object, state.time, ink, state.wire);
    }
    let desc = format!(
        "v{VERSION}   /   {}  {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let line = Rect::from_min_size(vec2(top, mark.max.y + 2.), vec2(left_w, 21.));
    mono(ui, line, &desc, if small { 12. } else { 14. }, white);
    mono(
        ui,
        line.translate(vec2(0., 24.)),
        "Rust  +  wgpu  +  Rust Glass",
        if small { 11. } else { 13. },
        muted,
    );
    if let Some(node) = ui.access(id.with("version"), Role::Label, line) {
        node.label(desc);
    }
    let w = if small { 112. } else { 148. };
    let y = art.max.y + 26.;
    let button =
        |i: f32| Rect::from_center_size(vec2(inner.max.x - w * 0.5, y + i * 45.), vec2(w, 31.));
    let label = |i: f32| {
        Rect::from_center_size(
            vec2(top + (inner.width() - w - 14.) * 0.5, y + i * 45.),
            vec2(inner.width() - w - 14., 36.),
        )
    };
    let field_size = if small { 11.5 } else { 13. };
    mono(ui, label(0.), "git   IO-Lumi/Mecta", field_size, white);
    if action(
        ui,
        button(0.),
        tr("Скопировать ссылку", "Copy link"),
        tr("[ копировать ]", "[ copy ]"),
        ink,
    ) {
        ui.ctx.copy_text(REPOSITORY);
        ui.ctx
            .notify(Some(Icon::Check), tr("Ссылка скопирована", "Link copied"));
    }
    let file = label(1.);
    let display = "file  config.json";
    mono(ui, file, display, field_size, muted);
    if action(
        ui,
        button(1.),
        tr("Копировать путь", "Copy path"),
        tr("[ копировать ]", "[ copy ]"),
        ink,
    ) {
        ui.ctx.copy_text(config_path().display().to_string());
        ui.ctx
            .notify(Some(Icon::Check), tr("Путь скопирован", "Path copied"));
    }
    let hw = label(2.);
    match &app.brand.hwid {
        Some(Ok(value)) => {
            let show_id = id.with("show-hwid");
            let r = ui.interact(show_id, hw, Sense::Click);
            ui.ctx.focusable(show_id);
            if r.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if r.clicked() {
                state.revealed = !state.revealed;
            }
            let hint = if state.revealed {
                tr("Скрыть HWID", "Hide HWID")
            } else {
                tr("Показать HWID", "Show HWID")
            };
            if let Some(node) = ui.access(show_id, Role::Button, hw) {
                node.label(hint);
                if state.revealed {
                    node.value(value);
                }
            }
            let display = if state.revealed {
                format!("HWID  {value}")
            } else {
                format!("HWID  ********  [ {} ]", tr("показать", "reveal"))
            };
            mono(
                ui,
                hw,
                &display,
                field_size,
                if r.hovered { ink } else { muted },
            );
            ui.focus_ring(show_id, hw, 6.);
            if action(
                ui,
                button(2.),
                tr("Копировать HWID", "Copy HWID"),
                tr("[ копировать ]", "[ copy ]"),
                ink,
            ) {
                ui.ctx.copy_text(value.clone());
                ui.ctx
                    .notify(Some(Icon::Check), tr("HWID скопирован", "HWID copied"));
            }
        }
        Some(Err(message)) => mono(ui, hw, message, field_size, Color::hex(0xff9a81)),
        None => mono(ui, hw, "HWID  ...", field_size, muted),
    }
    ui.ctx.set(id, state);
    let credits = if small {
        "IO-Lumi · IO Lumi License 1.1\nrust-glass · MasterKPG · MIT / Apache-2.0"
    } else {
        "IO-Lumi   ·   IO Lumi License 1.1           rust-glass   ·   MasterKPG   ·   MIT / Apache-2.0"
    };
    let ink = app.bg_ink().primary;
    ui.space(2.);
    ui.styled_text(credits, TextStyle::new(12.5).wrap(width), ink.fade(0.79));
    update_controls(ui);
}

#[derive(Default)]
enum UpdateCheck {
    #[default]
    Idle,
    Waiting(std::sync::mpsc::Receiver<Result<Option<crate::updates::Release>, ()>>),
    Ready(Option<crate::updates::Release>),
    Failed,
}

fn check_release() -> Result<Option<crate::updates::Release>, ()> {
    use std::io::Read;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(concat!("Mecta/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut body = String::new();
    agent
        .get(crate::updates::FEED)
        .call()
        .map_err(|_| ())?
        .body_mut()
        .as_reader()
        .take(2 * 1024 * 1024)
        .read_to_string(&mut body)
        .map_err(|_| ())?;
    let asset = if cfg!(windows) {
        "Mecta-Setup-x64.exe"
    } else {
        "Mecta-Setup-linux-x64.run"
    };
    crate::updates::latest(&body, VERSION, asset).map_err(|_| ())
}

fn update_controls(ui: &mut Ui) {
    use UpdateCheck::*;
    use std::sync::mpsc::{TryRecvError, channel};
    let id = ui.make_id("release-check");
    let mut state: UpdateCheck = ui.ctx.take(id);
    if let Waiting(rx) = &state {
        match rx.try_recv() {
            Ok(Ok(release)) => state = Ready(release),
            Err(TryRecvError::Empty) => ui.ctx.request_repaint_after(Duration::from_millis(300)),
            _ => state = Failed,
        }
    }
    match &state {
        Waiting(_) => {
            ui.caption(tr("Проверяем обновления…", "Checking for updates…"));
        }
        Ready(Some(release)) => {
            ui.hyperlink(
                &format!(
                    "{} {}",
                    tr("Скачать Mecta", "Download Mecta"),
                    release.version
                ),
                &release.url,
            );
            ui.caption(tr(
                "Установите поверх текущей версии. Профили сохранятся.",
                "Install over this version to keep your profiles.",
            ));
        }
        _ => {
            if matches!(state, Ready(None)) {
                ui.caption(tr("Новых сборок нет", "No newer builds available"));
            }
            if matches!(state, Failed) {
                ui.caption(tr("Проверка не удалась", "Update check failed"));
            }
            if ui
                .button(tr("Проверить обновления", "Check for updates"))
                .clicked()
            {
                let (tx, rx) = channel();
                let wake = ui.ctx.waker();
                state = Waiting(rx);
                let _ = std::thread::Builder::new()
                    .name("release-check".into())
                    .spawn(move || {
                        let _ = tx.send(check_release());
                        if let Some(w) = wake {
                            w.wake();
                        }
                    });
                ui.ctx.request_repaint();
            }
        }
    }
    ui.ctx.set(id, state);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ascii_frames_have_depth_and_change_with_rotation() {
        let a = knot(0.);
        let b = knot(1.);
        assert_ne!(a, b);
        assert!(a.iter().all(|c| *c <= RAMP.len() as u8));
        assert!(a.iter().filter(|c| **c > 0).count() > 150);
        assert!(a.contains(&1) && a.contains(&(RAMP.len() as u8)));
        assert!(MARK.iter().all(|s| s.is_ascii()));
    }
}

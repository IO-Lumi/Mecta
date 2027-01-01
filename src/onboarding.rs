//! First launch: a live colour preview, one profile, and optional Pro setup.
//! All three stages share one backdrop. No artificial loading interval.

use std::net::IpAddr;
use std::time::Duration;

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::geometry::smoothstep;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::Mecta;
use crate::blocks;
use crate::hello_paths::{HELLO_VECTORS, Lettering};
use crate::i18n::{self, Language, tr};
use crate::motion;
use crate::scene::{self, Pose, SCHEMES};
use crate::state::{APP_NAME, ConnectionMode, DnsMode, Engine, Experience, Persisted, Profile};
use crate::widgets::{GlassButton, fit_text};

const GREETING_STEP: f64 = 3.0;
const DRAW_TIME: f64 = 1.14;
const LEAVE: f32 = 0.145;
pub const APP_VEIL_TIME: f64 = 0.36;
const STEP_HELLO: u8 = 0;
const STEP_PROFILE: u8 = 1;
const STEP_SETUP: u8 = 2;
const STEP_DONE: u8 = 3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Transition {
    to: u8,
    start: f64,
}

#[derive(Default)]
pub(crate) struct HelloCache {
    word: Option<(usize, Lettering)>,
}

pub fn screen(ctx: &mut Context, app: &mut Mecta) {
    let now = ctx.motion.time;
    let speed = app.state.prefs.effects.speed;
    let calm = ctx.theme.reduce_motion || !app.state.prefs.effects.morph;
    let mut exit = 0.;
    let mut direction = 1.;
    if let Some(t) = app.onboarding_transition {
        exit = if calm {
            1.
        } else {
            smoothstep(0., LEAVE, (now - t.start) as f32 * speed)
        };
        if t.to < app.onboarding_step {
            direction = -1.;
        }
        if exit >= 1. {
            app.onboarding_transition = None;
            if t.to == STEP_DONE {
                complete_finish(app, now);
                if calm {
                    app.onboarding_veil_at = None;
                }
                app.hello_cache = Default::default();
                motion::reset(ctx);
                ctx.request_relayout();
                return;
            }
            if app.onboarding_step == STEP_SETUP && t.to == STEP_PROFILE {
                if let Some(original) = app.onboarding_original.take() {
                    app.state.connection = original;
                }
                app.dns_draft = None;
                app.dns_error = None;
                app.port_error = None;
            }
            app.onboarding_step = t.to;
            if t.to == STEP_HELLO {
                app.onboarding_hello_at = now;
            } else if t.to == STEP_SETUP {
                app.onboarding_original = Some(app.state.connection.clone());
                app.port_draft = app.state.connection.port.to_string();
                app.port_error = None;
                app.dns_error = None;
                app.dns_draft = (app.state.connection.dns == DnsMode::Custom)
                    .then(|| app.state.connection.dns_custom.clone());
            }
            exit = 0.;
            motion::reset(ctx);
            ctx.request_relayout();
        } else {
            ctx.request_repaint();
        }
    }

    motion::begin(ctx, &app.state.prefs);
    let screen = ctx.screen;
    let layer = ctx.layer(Id::new("onboarding"), Order::Modal);
    let prefs = &app.state.prefs;
    let fx = &prefs.effects;
    let pose = Pose::sample(ctx, Id::new("welcome-pose"), screen, fx);
    let inks = scene::palette(ctx, prefs);
    let focal = ctx.animate(
        Id::new("welcome-focus"),
        if app.onboarding_step == STEP_HELLO {
            0.52
        } else {
            0.36
        },
        fx.spring(),
    );
    let light = ctx
        .animate_bool(Id::new("welcome-light"), !prefs.dark, Tuning::SNAP)
        .clamp(0., 1.);
    {
        let mut p = ctx.background();
        p.gradient(
            screen,
            0.,
            Color::hex(0x05091a),
            inks[1].lerp(Color::BLACK, 0.68),
            vec2(0.35, 0.72),
        );
        if fx.landscape {
            p.ribbon(screen, 0., inks, pose.phase, focal, pose.offset);
        }
        let veil = if app.onboarding_step == STEP_HELLO {
            0.06
        } else {
            0.19
        };
        p.fill(screen, 0., Color::black(veil));
        if light > 0. {
            p.gradient(
                screen,
                0.,
                Color::hex(0xf5f9ff).alpha(0.91 * light),
                Color::WHITE.alpha(0.61 * light),
                vec2(0.22, 0.83),
            );
        }
    }

    let interactive = app.onboarding_transition.is_none();
    let mut ui = Ui::new(
        ctx,
        layer,
        Id::new("onboarding-ui"),
        screen.translate(vec2(-exit * 22. * direction, 0.)),
    );
    ui.spacing = 0.;
    ui.opacity = 1. - exit;
    ui.enabled = interactive;
    match app.onboarding_step {
        STEP_PROFILE => profile_step(&mut ui, app, interactive),
        STEP_SETUP => setup_step(&mut ui, app, interactive),
        _ => hello_step(&mut ui, app, interactive),
    }
    if interactive
        && app.onboarding_step != STEP_HELLO
        && app.onboarding_transition.is_none()
        && ui.ctx.input.take_key(Key::Escape)
    {
        begin_transition(app, now, app.onboarding_step - 1);
        ui.ctx.set_focus(None);
    }
    if app.onboarding_transition.is_some() {
        ui.ctx.request_repaint();
        if calm {
            ui.ctx.request_relayout();
        }
    }
}

fn begin_transition(app: &mut Mecta, now: f64, to: u8) {
    app.onboarding_transition = Some(Transition { to, start: now });
}

fn hello_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let compact = screen.height() < 660. || screen.width() < 760.;
    let bar_y = screen.min.y + if compact { 36. } else { 50. };
    let side = if compact { 22. } else { 36. };
    let title = ui.layout_text(
        APP_NAME,
        &crate::widgets::display_style(if compact { 19. } else { 22. }),
    );
    let ink = ui.surface.text_color();
    let mark = Rect::from_center_size(
        vec2(screen.min.x + side + 20., bar_y),
        Vec2::splat(if compact { 34. } else { 40. }),
    );
    let k = motion::reveal(ui.ctx, "welcome-brand");
    motion::with_fade(ui, k, |ui| {
        if !crate::feedback::arrival(ui.ctx, app, mark, false) {
            draw_app_icon(ui, app, mark);
        }
        ui.painter().glass_text(
            vec2(mark.max.x + 11., bar_y - title.size.y * 0.5),
            &title,
            ink,
        );
    });
    let lang = Rect::from_center_size(vec2(screen.max.x - side - 98., bar_y), vec2(196., 36.));
    let mut idx = app.state.prefs.language.index();
    let mut used = false;
    ui.in_rect("onboarding-language", lang, |ui| {
        let response = ui.add(Segmented::new(&mut idx, &Language::LABELS).width(lang.width()));
        used |= ui.ctx.shows_focus(response.id);
        if response.changed() && interactive {
            let language = Language::from_index(idx);
            app.state.prefs.language = language;
            i18n::set(language);
            app.onboarding_hello_at = ui.ctx.motion.time;
            app.save();
            ui.ctx.request_relayout();
            used = true;
        }
    });
    let pause = Rect::from_center_size(vec2(lang.min.x - 30., bar_y), Vec2::splat(36.));
    ui.in_rect("intro-motion", pause, |ui| {
        let off = app.state.prefs.reduce_motion;
        let label = if off {
            tr("Включить анимации", "Enable animations")
        } else {
            tr("Отключить анимации", "Disable animations")
        };
        let r = ui
            .add(GlassButton::icon_only(if off {
                Icon::Play
            } else {
                Icon::Pause
            }))
            .on_hover_text(ui, label);
        ui.ctx.access_label(r.id, label);
        used |= ui.ctx.shows_focus(r.id);
        if r.clicked() && interactive {
            app.state.prefs.reduce_motion = !off;
            app.onboarding_hello_at = ui.ctx.motion.time;
            app.save();
            ui.ctx.request_relayout();
            used = true;
        }
    });

    let word = Rect::from_center_size(
        screen.min + vec2(screen.width() * 0.5, screen.height() * 0.372),
        vec2(
            (screen.width() * 0.64).min(675.),
            (screen.height() * 0.192).min(172.),
        ),
    );
    let k = motion::reveal(ui.ctx, "welcome-word");
    motion::with_fade(ui, k, |ui| {
        greeting(ui, app, word.translate(vec2(0., motion::rise(k))))
    });
    let y = screen.min.y + screen.height() * 0.545;
    let heading = ui.layout_text(
        tr("Настройте Mecta под себя", "Make Mecta yours"),
        &TextStyle::new(if compact { 19. } else { 25. })
            .weight(Weight::Semibold)
            .tracking(-0.02),
    );
    let k = motion::reveal(ui.ctx, "welcome-title");
    motion::with_fade(ui, k, |ui| {
        let r = Rect::from_center_size(vec2(screen.center().x, y + motion::rise(k)), heading.size);
        ui.painter().glass_text(r.min, &heading, ink);
    });
    let palette_y = screen.min.y + screen.height() * 0.667;
    let k = motion::reveal(ui.ctx, "welcome-palette");
    used |= motion::with_fade(ui, k, |ui| {
        palette_row(
            ui,
            app,
            vec2(screen.center().x, palette_y + motion::rise(k)),
        )
    });
    let go_y = screen.min.y + screen.height() * 0.838;
    let k = motion::reveal(ui.ctx, "welcome-start");
    let r = Rect::from_center_size(
        vec2(screen.center().x, go_y + motion::rise(k)),
        vec2(if compact { 186. } else { 218. }, 49.),
    );
    let start = motion::with_fade(ui, k, |ui| {
        ui.in_rect("continue", r, |ui| {
            let res = ui.add(
                GlassButton::new(tr("Начать", "Get started"))
                    .icon(Icon::ChevronRight)
                    .large()
                    .width(r.width())
                    .prominent(),
            );
            ui.ctx
                .access_label(res.id, tr("Начать знакомство", "Start the tour"));
            res.clicked()
        })
    });
    if interactive
        && (start
            || !used && (ui.ctx.input.take_key(Key::Enter) || ui.ctx.input.take_key(Key::Space)))
    {
        begin_transition(app, ui.ctx.motion.time, STEP_PROFILE);
        ui.ctx.set_focus(None);
    }
}

fn greeting(ui: &mut Ui, app: &mut Mecta, area: Rect) {
    let prefs = &app.state.prefs;
    let calm = prefs.reduce_motion || prefs.effects.quality == 3;
    let speed = f64::from(prefs.effects.speed);
    let local = if calm {
        DRAW_TIME + 0.1
    } else {
        ((ui.ctx.motion.time - app.onboarding_hello_at) * speed).max(0.)
    };
    let i = (local / GREETING_STEP).floor() as usize % HELLO_VECTORS.len();
    let i = if i < 2 && prefs.language == Language::Russian {
        1 - i
    } else {
        i
    };
    let word = &HELLO_VECTORS[i];
    let seconds = local % GREETING_STEP;
    let draw = smoothstep(0., 1., (seconds / DRAW_TIME) as f32);
    let leave = smoothstep(0.86, 1., (seconds / GREETING_STEP) as f32);
    let key = ui.make_id("welcome-greeting");
    if let Some(node) = ui.access(key, Role::Image, area) {
        node.label(format!("{} ({})", word.label, word.lang));
    }
    let cached = &mut app.hello_cache.word;
    if cached.as_ref().is_none_or(|(idx, _)| *idx != i) {
        *cached = Some((i, Lettering::new(word)));
    }
    let ink = ui.surface.text_color().fade(1. - leave);
    let glow = ui
        .ctx
        .theme
        .fill(ui.ctx.theme.accent)
        .alpha(prefs.effects.glow * 0.55);
    if let Some((_, path)) = cached {
        path.draw(
            &mut ui.painter(),
            area.translate(vec2(0., -leave * 12.)),
            draw,
            ink,
            glow,
        );
    }
    if !calm {
        let wait = if seconds < DRAW_TIME || leave > 0. {
            0.016
        } else {
            ((0.86 * GREETING_STEP - seconds) / speed).max(0.016)
        };
        ui.ctx.request_repaint_after(Duration::from_secs_f64(wait));
    }
}

fn palette_row(ui: &mut Ui, app: &mut Mecta, center: Vec2) -> bool {
    let step = if ui.max_rect.height() < 660. {
        39.
    } else {
        46.
    };
    let area = Rect::from_center_size(center, vec2(SCHEMES.len() as f32 * step + 18., step + 16.));
    let mut material = ui.ctx.theme.regular;
    material.blur *= 1.5;
    let surface = ui.glass(
        ui.make_id("welcome-palette"),
        area,
        Corner::Capsule,
        material,
        false,
    );
    let mut used = false;
    let mut pick = None;
    let mut caption = None;
    for (i, scheme) in SCHEMES.into_iter().enumerate() {
        let key = ui.make_id(("intro-scheme", i));
        let active = scheme.selected(&app.state.prefs);
        let c = vec2(area.min.x + 9. + step * (i as f32 + 0.5), center.y);
        let r = Rect::from_center_size(c, Vec2::splat(step));
        let resp = ui.interact(key, r, Sense::Click);
        ui.ctx.focusable(key);
        if let Some(node) = ui.access(key, Role::RadioButton, r) {
            node.label(scheme.name()).selected(active);
        }
        let focus = ui.ctx.shows_focus(key);
        used |= focus;
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if resp.hovered || focus || (active && caption.is_none()) {
            caption = Some(scheme.name());
        }
        let spring = app.state.prefs.effects.spring();
        let k = ui.ctx.animate_bool(key.with("active"), active, spring);
        let hover = ui.ctx.animate_bool(key.with("hover"), resp.hovered, spring);
        let size = step * 0.59 + hover * 3.;
        let dot = Rect::from_center_size(c, Vec2::splat(size));
        let [a, b] = scheme.inks();
        let mut p = ui.painter();
        p.gradient(dot, Corner::Capsule, a, b, vec2(0.48, 0.64));
        if !scheme.dark {
            p.fill(dot, Corner::Capsule, Color::white(0.38));
        }
        p.stroke(dot, Corner::Capsule, 1., Color::white(0.55));
        if k > 0.001 {
            p.stroke(
                dot.expand(4. * k),
                Corner::Capsule,
                2.,
                surface.text_color().fade(k.min(1.)),
            );
        }
        ui.focus_ring(key, r, Corner::Capsule);
        if resp.clicked() {
            pick = Some(scheme);
        }
    }
    if let Some(scheme) = pick {
        used = true;
        scheme.apply(&mut app.state.prefs);
        app.save();
        ui.ctx.request_relayout();
    }
    if let Some(name) = caption {
        let label = ui.layout_text(name, &TextStyle::new(13.5).weight(Weight::Medium));
        let r = Rect::from_center_size(vec2(center.x, area.max.y + 16.), label.size);
        let ink = ui.surface.text_color().fade(0.88);
        ui.painter().text_centered(r, &label, ink, 1.);
    }
    used
}

/// Small brand tile shown at the top of the setup cards.
pub(crate) fn draw_app_icon(ui: &mut Ui, app: &Mecta, area: Rect) {
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let brand_end = ui.ctx.theme.fill(Color::hex(0x7C3AED));
    let brand_ink = if ui.ctx.theme.color_fills {
        Color::WHITE
    } else {
        crate::appearance::on_color(accent_fill)
    };
    let radius = area.width() * 0.25;
    let mut p = ui.painter();
    p.shadow(
        area.translate(vec2(0.0, 7.0)),
        radius,
        22.0,
        Color::black(0.34),
    );
    if let Some(image) = app.brand.logo {
        let uv = rust_glass::geometry::rect(0.0, 0.0, 1.0, 1.0);
        p.image(area, radius, image, uv, Color::WHITE);
        p.gradient(
            area,
            radius,
            Color::white(0.18),
            Color::white(0.0),
            vec2(0.3, 0.7),
        );
        p.stroke(area, radius, 1.1, Color::white(0.32));
    } else {
        p.gradient(
            area,
            radius,
            accent_fill.lerp(Color::WHITE, 0.26),
            brand_end,
            vec2(0.25, 1.0),
        );
        p.stroke(area, radius, 1.0, Color::white(0.32));
        p.icon(area.center(), area.width() * 0.50, Icon::Flash, brand_ink);
    }
}

fn draw_glass_card(ui: &mut Ui, card: Rect, key: &str) {
    let mut m = ui.ctx.theme.thick;
    m.shadow *= 1.18;
    m.blur *= 1.25;
    m.rim_width = 1.25;
    m.dark_range = (0.055, 0.42);
    ui.surface = ui.glass(ui.make_id(key), card, 32., m, false);
    let mut p = ui.painter();
    p.gradient(
        card,
        32.,
        Color::white(0.06),
        Color::white(0.),
        vec2(0.3, 1.),
    );
    p.stroke(card.shrink(0.5), 32., 1., Color::white(0.13));
}

fn profile_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let compact = screen.width() < 760. || screen.height() < 610.;
    let w = (screen.width() - 48.).min(690.);
    let pad = if compact { 22. } else { 32. };
    let gap = if compact { 14. } else { 22. };
    let header = if compact { 45. } else { 56. };
    let mode_h = if compact { 78. } else { 140. };
    let modes_h = if compact { mode_h * 2. + 10. } else { mode_h };
    let content = w - pad * 2.;
    let card_h = pad * 2. + header + gap * 3. + 65. + 46. + modes_h + 36.;
    let k = motion::reveal(ui.ctx, "profile-panel");
    let card = Rect::from_center_size(screen.center() + vec2(0., motion::rise(k)), vec2(w, card_h));
    motion::with_fade(ui, k, |ui| draw_glass_card(ui, card, "profile-card"));
    let fg = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let left = card.min.x + pad;
    let top = card.min.y + pad;
    let title = ui.layout_text(
        tr("Ваш первый профиль", "Your first profile"),
        &TextStyle::new(if compact { 22. } else { 28. }).weight(Weight::Bold),
    );
    let sub = fit_text(
        ui,
        tr(
            "Имя и режим можно изменить в настройках.",
            "You can change the name and mode in Settings.",
        ),
        &TextStyle::new(if compact { 13. } else { 14. }),
        content - 80.,
    );
    let k = motion::reveal(ui.ctx, "profile-heading");
    motion::with_fade(ui, k, |ui| {
        let y = top + motion::rise(k) * 0.45;
        draw_app_icon(
            ui,
            app,
            Rect::from_min_size(vec2(left, y), Vec2::splat(header)),
        );
        let x = left + header + 16.;
        ui.painter().text(vec2(x, y - 2.), &title, fg);
        ui.painter()
            .text(vec2(x, y + title.size.y + 2.), &sub, secondary);
    });
    let y = top + header + gap;
    let label = ui.layout_text(
        tr("Название профиля", "Profile name"),
        &TextStyle::new(13.5).weight(Weight::Semibold),
    );
    let k = motion::reveal(ui.ctx, "profile-name");
    let enter = motion::with_fade(ui, k, |ui| {
        let y = y + motion::rise(k);
        ui.painter().text(vec2(left + 1., y), &label, fg);
        let field = Rect::from_min_size(vec2(left, y + 24.), vec2(content, 38.));
        ui.in_rect("first-profile", field, |ui| {
            let r = ui.add(
                TextEdit::new(&mut app.onboarding_name)
                    .icon(Icon::User)
                    .hint(tr("Мой профиль", "My profile"))
                    .width(content),
            );
            ui.ctx
                .access_label(r.id, tr("Название профиля", "Profile name"));
            r.focused && ui.ctx.input.key(Key::Enter)
        })
    });
    let y = y + 65. + gap;
    let k = motion::reveal(ui.ctx, "profile-mode-title");
    motion::with_fade(ui, k, |ui| {
        let title = ui.layout_text(
            tr("Выберите режим", "Choose a mode"),
            &TextStyle::new(if compact { 16. } else { 18. }).weight(Weight::Semibold),
        );
        let note = ui.layout_text(
            tr(
                "Нажмите на карточку, чтобы продолжить.",
                "Choose a card to continue.",
            ),
            &TextStyle::new(13.),
        );
        ui.painter()
            .glass_text(vec2(left, y + motion::rise(k)), &title, fg);
        ui.painter()
            .text(vec2(left, y + motion::rise(k) + 23.), &note, secondary);
    });
    let y = y + 46. + gap * 0.5;
    let mut chosen = None;
    for (i, mode) in Experience::ALL.into_iter().enumerate() {
        let w = if compact {
            content
        } else {
            (content - 14.) * 0.5
        };
        let pos = if compact {
            vec2(left, y + i as f32 * (mode_h + 10.))
        } else {
            vec2(left + i as f32 * (w + 14.), y)
        };
        let k = motion::reveal(ui.ctx, ("profile-mode", i));
        let r = Rect::from_min_size(pos + vec2(0., motion::rise(k)), vec2(w, mode_h));
        if motion::with_fade(ui, k, |ui| mode_card(ui, mode, r, compact, app)) {
            chosen = Some(mode);
        }
    }
    let back = Rect::from_min_size(vec2(left, y + modes_h + gap * 0.5), vec2(110., 36.));
    let back_clicked = ui.in_rect("profile-back", back, |ui| {
        ui.add(GlassButton::new(tr("Назад", "Back")).icon(Icon::ChevronLeft))
            .clicked()
    });
    if interactive {
        if back_clicked {
            begin_transition(app, ui.ctx.motion.time, STEP_HELLO);
        } else if let Some(mode) = chosen.or_else(|| enter.then_some(app.state.experience)) {
            app.state.experience = mode;
            app.pro_mode_toggle = mode.is_pro();
            begin_transition(
                app,
                ui.ctx.motion.time,
                if mode.is_pro() { STEP_SETUP } else { STEP_DONE },
            );
        }
        if app.onboarding_transition.is_some() {
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        }
    }
}

fn mode_card(ui: &mut Ui, mode: Experience, r: Rect, compact: bool, app: &Mecta) -> bool {
    let id = ui.make_id(("onboarding-mode", mode.index()));
    let response = ui.interact(id, r, Sense::Click);
    let selected = mode == app.state.experience;
    let name = Experience::localized_labels()[mode.index()];
    if let Some(node) = ui.access(id, Role::RadioButton, r) {
        node.label(name)
            .selected(selected)
            .value(Experience::localized_details()[mode.index()]);
    }
    ui.ctx.focusable(id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let fx = &app.state.prefs.effects;
    let hover = ui.ctx.animate_bool(
        id.with("hover"),
        response.hovered || ui.ctx.shows_focus(id),
        fx.spring(),
    );
    let press = ui
        .ctx
        .animate_bool(id.with("down"), response.held, fx.spring());
    let r = r.translate(vec2(0., -hover * 2.)).shrink(press * 1.6);
    let fg = ui.surface.text_color();
    let muted = ui.surface.secondary_color();
    let accent = ui.ctx.theme.accent;
    let tint = ui.ctx.theme.fill(if mode.is_pro() {
        Color::hex(0x9167ff)
    } else {
        accent
    });
    let size = if compact { 37. } else { 40. };
    let icon = if mode.is_pro() {
        Icon::Sliders
    } else {
        Icon::Flash
    };
    let tile = Rect::from_min_size(
        vec2(
            r.min.x + 16.,
            if compact {
                r.center().y - size * 0.5
            } else {
                r.min.y + 16.
            },
        ),
        Vec2::splat(size),
    );
    let tx = tile.max.x + 12.;
    let title = ui.layout_text(name, &TextStyle::new(17.).weight(Weight::Semibold));
    let text = if mode.is_pro() {
        tr(
            "Самостоятельный выбор движка, режима, DNS и порта.",
            "Choose your engine, mode, DNS and port.",
        )
    } else {
        tr(
            "Быстрый старт со стандартными настройками.",
            "Start quickly with the default settings.",
        )
    };
    let detail = ui.layout_text(
        text,
        &TextStyle::new(13.5).wrap(r.width() - if compact { 114. } else { 34. }),
    );
    let title_y = if compact {
        r.center().y - (title.size.y + detail.size.y + 4.) * 0.5
    } else {
        tile.center().y - title.size.y * 0.5
    };
    let desc = if compact {
        vec2(tx, title_y + title.size.y + 4.)
    } else {
        vec2(tile.min.x, tile.max.y + 13.)
    };
    let mut m = ui.ctx.theme.regular;
    m.shadow *= 0.58;
    m.tint = Some(tint.alpha(0.08 + hover * 0.11));
    ui.glass(id, r, 20., m, false);
    let mut p = ui.painter();
    p.stroke(r, 20., 1., tint.alpha(0.14 + hover * 0.52));
    p.gradient(
        tile,
        12.,
        tint.lerp(Color::WHITE, 0.24),
        tint,
        vec2(0.08, 1.),
    );
    p.icon(tile.center(), 22., icon, crate::appearance::on_color(tint));
    p.text(vec2(tx, title_y), &title, fg);
    p.text(desc, &detail, muted);
    p.icon(
        vec2(r.max.x - 22. + hover * 2., tile.center().y),
        16.,
        Icon::ChevronRight,
        fg,
    );
    ui.focus_ring(id, r, 20.);
    response.clicked()
}

/// One labeled segmented control in the Pro setup card, aligned to the right.
fn segment_row(
    ui: &mut Ui,
    area: Rect,
    label: &str,
    compact: bool,
    width: f32,
    selected: &mut usize,
    labels: &[&str],
) -> bool {
    let label_l = ui.layout_text(
        label,
        &TextStyle::new(if compact { 13.0 } else { 14.0 }).weight(Weight::Medium),
    );
    let control = Rect::from_center_size(
        vec2(area.max.x - width * 0.5, area.center().y),
        vec2(width, 34.0),
    );
    let fg = ui.surface.text_color();
    ui.painter().text(
        vec2(area.min.x + 2.0, area.center().y - label_l.size.y * 0.5),
        &label_l,
        fg,
    );
    let before = *selected;
    ui.in_rect(("onboarding-seg", label), control, |ui| {
        ui.spacing = 0.0;
        ui.add(Segmented::new(selected, labels).width(width));
    });
    *selected != before
}

/// Step 3: engine, mode, DNS and local proxy port for people who want the
/// full connection surface right away.
fn setup_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let compact = screen.width() < 760.0 || screen.height() < 640.0;

    let card_w = (screen.width() - if compact { 28.0 } else { 56.0 }).clamp(320.0, 760.0);
    let pad_x = if compact { 20.0 } else { 34.0 };
    let pad_y = if compact { 16.0 } else { 24.0 };
    let content_w = card_w - pad_x * 2.0;

    let icon_size = if compact { 32.0 } else { 42.0 };
    let gap_title = if compact { 6.0 } else { 10.0 };
    let gap_sub = if compact { 2.0 } else { 4.0 };
    let gap_section = if compact { 10.0 } else { 18.0 };
    let row_h = if compact { 38.0 } else { 44.0 };
    let gap_row = if compact { 6.0 } else { 8.0 };
    let custom_h = if compact { 36.0 } else { 38.0 };
    let note_h = if compact { 30.0 } else { 34.0 };
    let gap_note = if compact { 4.0 } else { 6.0 };
    let gap_footer = if compact { 10.0 } else { 14.0 };
    let footer_h = 49.0;

    let title = ui.layout_text(
        tr("Настройте подключение", "Set up your connection"),
        &TextStyle::new(if compact { 21.0 } else { 28.0 }).weight(Weight::Bold),
    );
    let sub = ui.layout_text(
        tr(
            "Движок, режим, DNS и порт. Всё это можно изменить позже в настройках.",
            "Engine, mode, DNS and port. You can change these later in Settings.",
        ),
        &TextStyle::new(if compact { 12.5 } else { 14.5 })
            .wrap(content_w * 0.88)
            .align(TextAlign::Center),
    );

    let content_h = icon_size
        + gap_title
        + title.size.y
        + gap_sub
        + sub.size.y
        + gap_section
        + row_h
        + gap_row
        + row_h
        + gap_row
        + row_h
        + custom_h
        + gap_row
        + row_h
        + gap_note
        + note_h
        + gap_footer
        + footer_h;
    let card_h_total = content_h + pad_y * 2.0;
    let strip_room = if compact { 10.0 } else { 26.0 };
    let top = screen.min.y + ((screen.height() - strip_room - card_h_total) * 0.5).max(8.0);
    let base_card = Rect::from_min_size(
        vec2(screen.center().x - card_w * 0.5, top),
        vec2(card_w, card_h_total),
    );

    let k_card = if interactive {
        motion::reveal(ui.ctx, "onboarding-setup-card")
    } else {
        1.0
    };
    let card_rect = base_card.translate(vec2(0.0, motion::rise(k_card)));

    let engine_w = (content_w - 120.0).clamp(160.0, 260.0);
    let mode_w = (content_w - 100.0).clamp(180.0, 330.0);
    let dns_w = (content_w - 84.0).clamp(220.0, 430.0);

    let mut back_clicked = false;
    let mut continue_clicked = false;

    motion::with_fade(ui, k_card, |ui| {
        draw_glass_card(ui, card_rect, "onboarding-setup");
        let fg = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let cx = card_rect.center().x;
        let left = card_rect.min.x + pad_x;
        let mut y = card_rect.min.y + pad_y;

        let k_icon = if interactive {
            motion::reveal(ui.ctx, "setup-icon")
        } else {
            1.0
        };
        let icon_rect = Rect::from_center_size(
            vec2(cx, y + icon_size * 0.5 + motion::rise(k_icon)),
            Vec2::splat(icon_size),
        );
        motion::with_fade(ui, k_icon, |ui| draw_app_icon(ui, app, icon_rect));
        y += icon_size + gap_title;

        let k_title = if interactive {
            motion::reveal(ui.ctx, "setup-title")
        } else {
            1.0
        };
        let title_rect = Rect::from_center_size(
            vec2(cx, y + title.size.y * 0.5 + motion::rise(k_title)),
            title.size,
        );
        motion::with_fade(ui, k_title, |ui| {
            ui.painter().glass_text(title_rect.min, &title, fg);
        });
        y += title.size.y + gap_sub;

        let k_sub = if interactive {
            motion::reveal(ui.ctx, "setup-sub")
        } else {
            1.0
        };
        let sub_rect = Rect::from_center_size(
            vec2(cx, y + sub.size.y * 0.5 + motion::rise(k_sub)),
            sub.size,
        );
        motion::with_fade(ui, k_sub, |ui| {
            ui.painter().text(sub_rect.min, &sub, secondary);
        });
        y += sub.size.y + gap_section;

        // Engine.
        let mut engine_idx = app.state.connection.engine.index();
        let k_engine = if interactive {
            motion::reveal(ui.ctx, "setup-engine")
        } else {
            1.0
        };
        let row = Rect::from_min_size(
            vec2(left, y + motion::rise(k_engine)),
            vec2(content_w, row_h),
        );
        let changed = motion::with_fade(ui, k_engine, |ui| {
            segment_row(
                ui,
                row,
                tr("Движок", "Engine"),
                compact,
                engine_w,
                &mut engine_idx,
                &Engine::LABELS,
            )
        });
        if changed {
            app.state.connection.engine = Engine::from_index(engine_idx);
            app.runner.clear_error();
            ui.ctx.request_relayout();
        }
        y += row_h + gap_row;

        // Connection mode.
        let mut mode_idx = app.state.connection.mode.index();
        let mode_labels = ConnectionMode::localized_labels();
        let k_mode = if interactive {
            motion::reveal(ui.ctx, "setup-mode")
        } else {
            1.0
        };
        let row = Rect::from_min_size(vec2(left, y + motion::rise(k_mode)), vec2(content_w, row_h));
        let changed = motion::with_fade(ui, k_mode, |ui| {
            segment_row(
                ui,
                row,
                tr("Режим", "Mode"),
                compact,
                mode_w,
                &mut mode_idx,
                &mode_labels,
            )
        });
        if changed {
            app.state.connection.mode = ConnectionMode::from_index(mode_idx);
            app.runner.clear_error();
            ui.ctx.request_relayout();
        }
        y += row_h + gap_row;

        // DNS server.
        let dns_current = if app.dns_draft.is_some() {
            DnsMode::Custom
        } else {
            app.state.connection.dns
        };
        let mut dns_idx = dns_current.index();
        let dns_labels = DnsMode::localized_labels();
        let k_dns = if interactive {
            motion::reveal(ui.ctx, "setup-dns")
        } else {
            1.0
        };
        let row = Rect::from_min_size(vec2(left, y + motion::rise(k_dns)), vec2(content_w, row_h));
        let changed = motion::with_fade(ui, k_dns, |ui| {
            segment_row(ui, row, "DNS", compact, dns_w, &mut dns_idx, &dns_labels)
        });
        if changed {
            app.dns_error = None;
            let selected = DnsMode::from_index(dns_idx);
            if selected == DnsMode::Custom {
                app.state.connection.dns = DnsMode::Custom;
                if app.dns_draft.is_none() {
                    app.dns_draft = Some(app.state.connection.dns_custom.clone());
                }
            } else {
                app.state.connection.dns = selected;
                app.dns_draft = None;
            }
            ui.ctx.request_relayout();
        }
        y += row_h;

        // Custom DNS field, or a quiet summary for the built-in resolvers.
        let k_custom = if interactive {
            motion::reveal(ui.ctx, "setup-dns-extra")
        } else {
            1.0
        };
        let custom_rect = Rect::from_min_size(
            vec2(left, y + motion::rise(k_custom)),
            vec2(content_w, custom_h),
        );
        let custom_dns = app.state.connection.dns == DnsMode::Custom;
        motion::with_fade(ui, k_custom, |ui| {
            if custom_dns {
                let field_w = dns_w.min(content_w);
                let field_rect = Rect::from_center_size(
                    vec2(custom_rect.max.x - field_w * 0.5, custom_rect.center().y),
                    vec2(field_w, 36.0),
                );
                let default_custom = app.state.connection.dns_custom.clone();
                let changed_draft = {
                    let draft = app.dns_draft.get_or_insert(default_custom);
                    let resp = ui.in_rect("onboarding-dns", field_rect, |ui| {
                        ui.spacing = 0.0;
                        ui.add(
                            TextEdit::new(draft)
                                .hint(tr("IP-адрес DNS", "DNS IP address"))
                                .icon(Icon::Link)
                                .width(field_w),
                        )
                    });
                    ui.ctx.access_label(resp.id, tr("Адрес DNS", "DNS address"));
                    resp.changed()
                };
                if changed_draft {
                    app.dns_error = None;
                }
            } else {
                let info = format!(
                    "{}  ·  {}",
                    tr("DNS через прокси", "DNS via proxy"),
                    app.state.connection.dns_server()
                );
                let info_l =
                    ui.layout_text(&info, &TextStyle::new(if compact { 12.0 } else { 12.5 }));
                let pos = vec2(
                    custom_rect.max.x - info_l.size.x - 2.0,
                    custom_rect.center().y - info_l.size.y * 0.5,
                );
                ui.painter().text(pos, &info_l, secondary);
            }
        });
        y += custom_h + gap_row;

        // Local proxy port.
        let k_port = if interactive {
            motion::reveal(ui.ctx, "setup-port")
        } else {
            1.0
        };
        let port_row =
            Rect::from_min_size(vec2(left, y + motion::rise(k_port)), vec2(content_w, row_h));
        let port_label = ui.layout_text(
            tr("Порт", "Port"),
            &TextStyle::new(if compact { 13.0 } else { 14.0 }).weight(Weight::Medium),
        );
        let field_w: f32 = if compact { 132.0 } else { 168.0 };
        let field_w = field_w.min((content_w - port_label.size.x - 24.0).max(90.0));
        motion::with_fade(ui, k_port, |ui| {
            ui.painter().text(
                vec2(
                    port_row.min.x + 2.0,
                    port_row.center().y - port_label.size.y * 0.5,
                ),
                &port_label,
                fg,
            );
            let field_rect = Rect::from_center_size(
                vec2(port_row.max.x - field_w * 0.5, port_row.center().y),
                vec2(field_w, 36.0),
            );
            let changed_draft = {
                let resp = ui.in_rect("onboarding-port", field_rect, |ui| {
                    ui.spacing = 0.0;
                    ui.add(
                        TextEdit::new(&mut app.port_draft)
                            .hint("7890")
                            .icon(Icon::Sliders)
                            .width(field_w),
                    )
                });
                ui.ctx.access_label(resp.id, tr("Порт", "Port"));
                resp.changed()
            };
            if changed_draft {
                app.port_error = None;
            }
        });
        y += row_h + gap_note;

        // One quiet line for a hint or a validation message.
        let k_note = if interactive {
            motion::reveal(ui.ctx, "setup-note")
        } else {
            1.0
        };
        let note_rect = Rect::from_min_size(
            vec2(left + 2.0, y + motion::rise(k_note)),
            vec2(content_w - 4.0, note_h),
        );
        motion::with_fade(ui, k_note, |ui| {
            let error = match (&app.port_error, &app.dns_error) {
                (Some(a), Some(b)) => Some(format!("{a}  ·  {b}")),
                (Some(a), None) => Some(a.clone()),
                (None, Some(b)) => Some(b.clone()),
                (None, None) => None,
            };
            let is_error = error.is_some();
            let (text, color) = if let Some(err) = error {
                let danger = blocks::danger_color(ui);
                (err, danger)
            } else {
                let hint = match app.state.connection.engine {
                    Engine::Xray => tr(
                        "Xray занимает порт и порт + 1 для SOCKS и HTTP.",
                        "Xray uses port and port + 1 for SOCKS and HTTP.",
                    ),
                    Engine::SingBox => tr(
                        "Локальный SOCKS/HTTP-прокси на 127.0.0.1.",
                        "Local SOCKS/HTTP proxy on 127.0.0.1.",
                    ),
                };
                (hint.to_string(), secondary)
            };
            let style = TextStyle::new(if compact { 11.5 } else { 12.0 })
                .weight(if is_error {
                    Weight::Medium
                } else {
                    Weight::Regular
                })
                .wrap(note_rect.width());
            let layout = ui.layout_text(&text, &style);
            ui.painter().text(
                vec2(note_rect.min.x, note_rect.center().y - layout.size.y * 0.5),
                &layout,
                color,
            );
        });
        y += note_h + gap_footer;

        // Footer: Back and Continue.
        let back_w = if compact { 104.0 } else { 122.0 };
        let continue_w = if compact { 150.0 } else { 178.0 };
        let k_back = if interactive {
            motion::reveal(ui.ctx, "setup-back")
        } else {
            1.0
        };
        let back_rect =
            Rect::from_min_size(vec2(left, y + motion::rise(k_back)), vec2(back_w, footer_h));
        back_clicked = motion::with_fade(ui, k_back, |ui| {
            ui.in_rect("onboarding-setup-back", back_rect, |ui| {
                ui.spacing = 0.0;
                ui.align = Align::Center;
                ui.add(GlassButton::new(tr("Назад", "Back")).large().width(back_w))
                    .clicked()
            })
        });
        let k_continue = if interactive {
            motion::reveal(ui.ctx, "setup-continue")
        } else {
            1.0
        };
        let continue_rect = Rect::from_min_size(
            vec2(
                card_rect.max.x - pad_x - continue_w,
                y + motion::rise(k_continue),
            ),
            vec2(continue_w, footer_h),
        );
        continue_clicked = motion::with_fade(ui, k_continue, |ui| {
            ui.in_rect("onboarding-setup-continue", continue_rect, |ui| {
                ui.spacing = 0.0;
                ui.align = Align::Center;
                ui.add(
                    GlassButton::new(tr("Продолжить", "Continue"))
                        .icon(Icon::ChevronRight)
                        .prominent()
                        .large()
                        .width(continue_w),
                )
                .clicked()
            })
        });
    });

    if interactive {
        let now = ui.ctx.motion.time;
        if back_clicked && app.onboarding_transition.is_none() {
            begin_transition(app, now, STEP_PROFILE);
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        } else if continue_clicked && app.onboarding_transition.is_none() {
            if validate_setup(app) {
                begin_transition(app, now, STEP_DONE);
                ui.ctx.set_focus(None);
            }
            ui.ctx.request_relayout();
        }
    }
}

/// Checks the Pro setup fields and stores them into the connection prefs.
fn validate_setup(app: &mut Mecta) -> bool {
    let mut ok = true;
    let port = app
        .port_draft
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| (1024..=65534).contains(port));
    match port {
        Some(_) => app.port_error = None,
        None => {
            app.port_error = Some(
                tr(
                    "Порт должен быть числом от 1024 до 65534.",
                    "Port must be a number from 1024 to 65534.",
                )
                .into(),
            );
            ok = false;
        }
    }
    let mut custom_dns = None;
    if app.state.connection.dns == DnsMode::Custom {
        let draft = app
            .dns_draft
            .clone()
            .unwrap_or_else(|| app.state.connection.dns_custom.clone());
        match draft.trim().parse::<IpAddr>() {
            Ok(ip) => {
                app.dns_error = None;
                custom_dns = Some(ip.to_string());
            }
            Err(_) => {
                app.dns_error = Some(
                    tr(
                        "Введите адрес IPv4 или IPv6.",
                        "Enter an IPv4 or IPv6 address.",
                    )
                    .into(),
                );
                ok = false;
            }
        }
    } else {
        app.dns_error = None;
    }
    if !ok {
        return false;
    }
    if let Some(port) = port {
        app.state.connection.port = port;
    }
    if app.state.connection.dns == DnsMode::Custom
        && let Some(ip) = custom_dns
    {
        app.state.connection.dns_custom = ip;
        app.dns_draft = None;
    }
    app.runner.clear_error();
    true
}

/// Commits the chosen mode, profile name, language and connection settings
/// after the closing animation.
fn complete_finish(app: &mut Mecta, now: f64) {
    let name = app.onboarding_name.trim().to_string();
    let name = if name.is_empty() {
        tr("Мой профиль", "My profile").to_string()
    } else {
        name
    };
    let id = app.state.next_profile_id();
    let experience = app.state.experience;
    let prefs = app.state.prefs.clone();
    let connection = app.state.connection.clone();
    app.state = Persisted {
        experience,
        onboarded: true,
        prefs,
        connection: connection.clone(),
        ..Persisted::default()
    };
    app.state.profiles = vec![Profile {
        id,
        name,
        connection,
        ..Profile::default()
    }];
    let first = app.state.profiles[0].clone();
    app.state.adopt_profile(&first);
    app.onboarding_step = STEP_HELLO;
    app.onboarding_transition = None;
    app.onboarding_original = None;
    app.onboarding_name.clear();
    app.port_error = None;
    app.dns_error = None;
    app.dns_draft = None;
    app.pro_mode_toggle = app.state.experience.is_pro();
    app.profile_name_draft = app
        .state
        .active_profile()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
    app.save();
    app.port_draft = app.state.connection.port.to_string();
    app.tab = 0;
    app.onboarding_hello_at = now;
    app.onboarding_veil_at = Some(now);
}

/// Applies the chosen mode and profile name immediately.
#[allow(dead_code)]
pub fn finish(app: &mut Mecta) {
    let now = 0.0;
    complete_finish(app, now);
}

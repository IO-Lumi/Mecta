//! Home tab: connection switch, subscription list and the add/edit sheet.

use crate::feedback::Notify;
use rust_glass::accessibility::Role;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::scroll_offset;

use crate::background::BackgroundInk;
use crate::blocks;
use crate::config;
use crate::i18n::{self, tr};
use crate::links::{self, Scheme};
use crate::motion;
use crate::state::{APP_NAME, ConnectionMode, Engine, Subscription, TileSize};
use crate::widgets::{
    GlassButton, TILE_HEIGHT, TileAction, fit_text, server_name_without_country, server_row,
    subscription_tile,
};
use crate::{Editor, Mecta, short};

/// What the user did in the add/edit sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorOutcome {
    /// The sheet is still open or just animating.
    None,
    /// The fields were submitted and are valid.
    Save,
    /// The user cancelled.
    Cancel,
}

/// The list has its own viewport. Resizing the window never changes the
/// selected server, the filter, or the user's preferred order.
pub fn page(ui: &mut Ui, app: &mut Mecta) {
    motion::begin(ui.ctx, &app.state.prefs);
    let ink = app.bg_ink();
    let height = ui.available_height();
    let home = app.state.prefs.home;
    let gap = if app.state.prefs.effects.compact {
        12.
    } else {
        16.
    };
    ScrollArea::new()
        .id("home-scroll")
        .insets(14., 16.)
        .fade(8., 10.)
        .show(ui, |ui| {
            let empty = app.state.subscriptions.is_empty();
            ui.with_max_width(
                if home.wide {
                    if empty { 1050. } else { 1480. }
                } else {
                    960.
                },
                |ui| {
                    ui.spacing = gap;
                    header(ui, app, ink);
                    if empty {
                        app.resize_id = None;
                        first_home(ui, app, height - 76. - gap);
                        return;
                    }
                    let width = ui.available_width();
                    let stacked = width < if home.options { 780. } else { 640. };
                    let total = (height - 76. - gap).clamp(405., 838.);
                    let left = if stacked {
                        width
                    } else if home.options {
                        (width * 0.49).clamp(390., 636.)
                    } else {
                        (width * 0.34).clamp(320., 460.)
                    };
                    // The current-server card is only meaningful once a
                    // subscription exists; without one the hero uses its space.
                    let has_current = app.state.active_subscription().is_some();
                    let footer = if !has_current {
                        0.
                    } else if stacked {
                        94.
                    } else {
                        (total * 0.24).clamp(110., 166.)
                    };
                    let top = if stacked {
                        (height * 0.47).clamp(246., 320.)
                    } else if has_current {
                        total - footer - gap
                    } else {
                        total
                    };
                    let main = ui.allocate(vec2(
                        width,
                        top + if has_current { gap + footer } else { 0. },
                    ));
                    let x = main.min.x;
                    let y = main.min.y;
                    let controls = if home.options {
                        ((left - gap) * 0.46).clamp(174., 270.)
                    } else {
                        0.
                    };
                    let pw = if home.options {
                        left - controls - gap
                    } else {
                        left
                    };
                    let px = if home.power_right { x + left - pw } else { x };
                    let power_area = Rect::from_min_size(vec2(px, y), vec2(pw, top));
                    let k = motion::reveal(ui.ctx, "home-power");
                    motion::with_fade(ui, k, |ui| {
                        let shift = vec2(0., motion::rise(k));
                        let scene = if home.options && home.style == 5 {
                            Rect::from_min_size(main.min, vec2(left, top))
                        } else {
                            power_area
                        };
                        connection_panel(
                            ui,
                            power_area.translate(shift),
                            scene.translate(shift),
                            app,
                        );
                    });
                    if home.options {
                        let cx = if home.power_right { x } else { x + pw + gap };
                        let k = motion::reveal(ui.ctx, "home-options");
                        motion::with_fade(ui, k, |ui| {
                            connection_options(
                                ui,
                                Rect::from_min_size(vec2(cx, y), vec2(controls, top))
                                    .translate(vec2(0.0, motion::rise(k))),
                                app,
                            );
                        });
                    }
                    if has_current {
                        let k = motion::reveal(ui.ctx, "home-current");
                        motion::with_fade(ui, k, |ui| {
                            current(
                                ui,
                                Rect::from_min_size(vec2(x, y + top + gap), vec2(left, footer))
                                    .translate(vec2(0.0, motion::rise(k))),
                                app,
                            );
                        });
                    }
                    let list = if stacked {
                        ui.allocate(vec2(width, (height - 100.).max(366.)))
                    } else {
                        Rect::from_min_size(
                            vec2(x + left + gap, y),
                            vec2(width - left - gap, total),
                        )
                    };
                    let k = motion::reveal(ui.ctx, "home-list");
                    let shown = list.translate(vec2(0.0, motion::rise(k)));
                    motion::with_fade(ui, k, |ui| {
                        ui.in_rect("subscriptions", shown, |ui| {
                            if home.cards {
                                ScrollArea::new()
                                    .id("cards")
                                    .height(shown.height())
                                    .show(ui, |ui| subscriptions(ui, app, ink));
                            } else {
                                expanded(ui, shown, app);
                            }
                        });
                    });
                    if let Some(message) = app.runner.last_error() {
                        ui.styled_text(
                            message,
                            TextStyle::new(13.5).weight(Weight::Medium).wrap(width),
                            blocks::danger(!ink.on_light),
                        );
                    }
                },
            );
        });
    let offset = scroll_offset(ui, "home-scroll").y;
    app.note_scroll(ui, offset);
}

fn header(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let area = ui.allocate(vec2(ui.available_width(), 46.));
    let k = motion::reveal(ui.ctx, "home-header");
    let shown = area.translate(vec2(0.0, motion::rise(k)));
    let title = ui.layout_text(
        tr("Главная", "Home"),
        &crate::widgets::display_style(ui.ctx.theme.title_size),
    );
    let at = vec2(shown.min.x, shown.center().y - title.size.y * 0.5);
    crate::surprises::observe(
        ui,
        crate::surprises::Spot::Masthead,
        Rect::from_min_size(at, title.size),
    );
    motion::with_fade(ui, k, |ui| {
        ui.painter().glass_text(at, &title, ink.primary);
    });
    let add = if app.is_pro() {
        tr("Добавить подписку", "Add subscription")
    } else {
        tr("Добавить VPN", "Add VPN")
    };
    motion::with_fade(ui, k, |ui| {
        ui.in_rect("header", shown.shrink2(vec2(0., 5.)), |ui| {
            ui.horizontal_right(|ui| {
                ui.spacing = 9.;
                if !app.state.subscriptions.is_empty()
                    && ui
                        .add(GlassButton::new(add).icon(Icon::Plus).prominent())
                        .on_hover_text(ui, "Ctrl+N")
                        .clicked()
                {
                    app.open_add();
                }
                let label = tr("Настроить главную", "Customize Home");
                let button = if shown.width() > 600. {
                    GlassButton::new(tr("Настроить", "Customize")).icon(Icon::Sliders)
                } else {
                    GlassButton::icon_only(Icon::Sliders)
                };
                let edit = ui.add(button).on_hover_text(ui, label);
                ui.ctx.access_label(edit.id, label);
                if edit.clicked() {
                    app.customize_open = true;
                    ui.ctx.request_relayout();
                }
            })
        });
    });
}

/// A single, stable hit target. Its lens and reflection may move independently
/// without changing pointer capture or the keyboard focus rectangle.
fn power(ui: &mut Ui, area: Rect, app: &Mecta, ready: bool, busy: bool, live: bool) -> bool {
    let id = ui.make_id("power");
    crate::surprises::observe(ui, crate::surprises::Spot::Dial, area);
    let r = ui.interact(id, area, Sense::Click);
    let enabled = !busy || app.state.enabled;
    if let Some(node) = ui.access(id, if ready { Role::Switch } else { Role::Button }, area) {
        if ready {
            node.label(tr("Подключение", "Connection"))
                .toggled(app.state.enabled);
        } else if busy {
            node.label(tr("Загрузка серверов", "Loading servers"));
        } else if app.state.active.is_some() {
            node.label(tr("Повторить загрузку", "Retry download"));
        } else {
            node.label(tr("Добавить подписку", "Add subscription"));
        }
        node.disabled = !enabled;
    }
    if enabled {
        ui.ctx.focusable(id);
    }
    if r.hovered && enabled {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    let touch = crate::scene::Touch::sample(ui, &r, enabled, &app.state.prefs.effects);
    let active = ui
        .ctx
        .animate_bool(id.with("live"), live, Tuning::SMOOTH)
        .clamp(0., 1.);
    let symbol = if ready || busy {
        None
    } else if app.state.active.is_some() {
        Some(Icon::Download)
    } else {
        Some(Icon::Plus)
    };
    let ink = if app.state.prefs.home.style == 4 {
        app.bg_ink().primary
    } else {
        Color::WHITE
    };
    Dial {
        area,
        id,
        touch,
        active,
        symbol,
        ink,
        busy,
    }
    .draw(ui, &app.state.prefs.home, &app.state.prefs.effects);
    ui.focus_ring(id, area.expand(5.), Corner::Capsule);
    enabled && r.clicked()
}

/// The customization preview uses the same drawing path as Home. It has no
/// connection action and cannot change the active server.
pub(crate) struct Dial {
    pub id: Id,
    pub area: Rect,
    pub touch: crate::scene::Touch,
    pub active: f32,
    pub symbol: Option<Icon>,
    pub ink: Color,
    pub busy: bool,
}

impl Dial {
    pub fn draw(self, ui: &mut Ui, home: &crate::customize::HomePrefs, fx: &crate::state::Effects) {
        use std::f32::consts::TAU;
        let Self {
            id,
            area,
            touch,
            active,
            symbol,
            ink,
            busy,
        } = self;
        let radius = area.width() * 0.5;
        let center = area.center() + touch.tilt * (radius * 0.047);
        let size = radius * touch.scale();
        let button = Rect::from_center_size(center, Vec2::splat(size * 2.));
        let color = ui
            .ctx
            .theme
            .fill(ui.ctx.theme.accent.lerp(Color::hex(0x10ce9f), active));
        let rim = if active > 0. {
            ink.lerp(Color::hex(0x62ffcf), active)
        } else {
            ink
        };
        let angle = if busy && !ui.ctx.theme.reduce_motion {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(16));
            (ui.ctx.motion.time as f32 * 4.4) % TAU
        } else {
            -TAU * 0.25
        };
        let ring = size * 1.16;
        let mut p = ui.painter();
        if !home.clear_lens {
            p.fill(
                button.expand(size * 0.10),
                Corner::Capsule,
                Color::black(0.13),
            );
        }
        if home.ring != 2 && !busy {
            let outer = Rect::from_center_size(center, Vec2::splat(ring * 2.));
            if home.ring == 1 {
                // Hour marks leave a brighter arc around the upper shoulder.
                for i in 0..36 {
                    let a = i as f32 * TAU / 36.;
                    let v = vec2(a.sin(), -a.cos());
                    let major = i % 3 == 0;
                    let len = if major { size * 0.10 } else { size * 0.044 };
                    p.line(
                        center + v * ring,
                        center + v * (ring + len),
                        if major { 1.8 } else { 1. },
                        rim.fade(if major { 0.78 } else { 0.40 }),
                    );
                }
            } else {
                p.stroke(
                    outer,
                    Corner::Capsule,
                    1.,
                    rim.fade(0.27 + touch.hover * 0.17),
                );
                let start = 0.74 * TAU + touch.tilt.x * 0.74;
                for origin in [start, start + TAU * 0.5] {
                    p.arc(
                        center,
                        ring,
                        1.65,
                        origin - 1.08,
                        1.08,
                        rim.fade(0.),
                        rim.fade(0.88),
                    );
                    p.arc(
                        center,
                        ring,
                        1.65,
                        origin,
                        0.44,
                        rim.fade(0.88),
                        rim.fade(0.),
                    );
                }
            }
        }
        if touch.pulse < 1. && fx.quality != 3 {
            let extent = size * (1.02 + 0.32 * (1. - (1. - touch.pulse).powi(3)));
            p.stroke(
                Rect::from_center_size(center, Vec2::splat(extent * 2.)),
                Corner::Capsule,
                2.,
                rim.fade(0.76 * (1. - touch.pulse).powi(2)),
            );
        }
        if !home.clear_lens {
            crate::scene::lens(
                ui,
                id,
                button,
                color.alpha(0.27 + active * 0.34),
                &touch,
                fx,
            );
        } else {
            p.stroke(
                button,
                Corner::Capsule,
                2.,
                ink.fade(0.65 + 0.32 * touch.hover),
            );
        }
        let mut p = ui.painter();
        if busy {
            p.arc(center, ring, 3.2, angle, 4.4, ink.fade(0.02), ink);
        } else if active > 0.01 {
            p.stroke(
                button.expand(size * 0.076),
                Corner::Capsule,
                2.4,
                Color::hex(0x61ffc5).alpha(active),
            );
        }
        let glyph = size * 0.408;
        let at = center - touch.tilt * (radius * 0.042);
        if let Some(icon) = symbol {
            p.icon(at, glyph * 2.58, icon, ink);
        } else {
            // The ring closes a little when the connection is on.
            let sweep = (0.80 + 0.047 * active) * TAU;
            let width = (size * 0.087).max(2.);
            p.arc(
                at + vec2(0., size * 0.032),
                glyph,
                width,
                0.25 * TAU - sweep * 0.5,
                sweep,
                ink,
                ink,
            );
            p.line(at - vec2(0., glyph * 1.07), at + vec2(0., 0.5), width, ink);
        }
    }
}

fn connection_panel(ui: &mut Ui, hero: Rect, canvas: Rect, app: &mut Mecta) {
    let fx = &app.state.prefs.effects;
    let home = app.state.prefs.home;
    let rad = fx.radius;
    let active = app.state.active_subscription();
    let ready = active
        .and_then(|s| s.selected_server())
        .is_some_and(|s| s.is_valid());
    let loading = active.is_some_and(|s| app.fetching.contains_key(&s.id)) && !ready;
    let live = app.state.enabled && app.runner.is_connected();
    let starting = app.state.enabled && !live;
    let error = app.runner.last_error().is_some()
        || !ready && active.is_some_and(|s| app.fetch_errors.contains_key(&s.id));
    let status = if live {
        tr("Движок запущен", "Engine running")
    } else if starting && app.state.connection.mode.uses_tun() {
        tr("Запуск TUN…", "Starting TUN…")
    } else if starting {
        tr("Подключение…", "Connecting…")
    } else if loading {
        tr("Загрузка…", "Loading…")
    } else if error {
        tr("Ошибка", "Error")
    } else if active.is_none() {
        tr("Новый профиль", "New profile")
    } else if !ready {
        tr("Нет серверов", "No servers")
    } else {
        tr("Отключено", "Disconnected")
    };
    let action = if app.state.enabled {
        tr("Отключить", "Disconnect")
    } else if ready {
        tr("Подключить", "Connect")
    } else if loading {
        tr("Загрузка…", "Loading…")
    } else if active.is_some() {
        tr("Обновить", "Refresh")
    } else {
        tr("Открыть редактор", "Open editor")
    };
    let ink = if home.style == 4 {
        app.bg_ink().primary
    } else {
        Color::WHITE
    };
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let dot = if live {
        Color::hex(0x52edbb)
    } else if error {
        Color::hex(0xff846b)
    } else if starting || loading {
        Color::hex(0xffca71)
    } else {
        ink.fade(0.7)
    };
    let image = match home.style {
        0 => app.aurora.map(|id| (id, rect(0., 0., 1., 1.))),
        2 => app.horizon.map(|id| (id, rect(0.42, 0., 0.36, 1.))),
        3 => app.power_photo.image.as_ref().map(|p| {
            (
                p.image,
                crate::background::cover_uv(p.width, p.height, hero),
            )
        }),
        _ => None,
    };
    let pose = if home.style == 5 && hero.intersects(&ui.clip) {
        crate::scene::Pose::sample(ui.ctx, Id::new("hero-pose"), hero, fx)
    } else {
        Default::default()
    };
    let compact = hero.height() < 310.;
    let y = if compact {
        31.
    } else {
        (hero.height() * 0.104).max(41.)
    };
    let state = fit_text(
        ui,
        status,
        &TextStyle::new(fx.text_size).weight(Weight::Semibold),
        hero.width() - 40.,
    );
    let label = fit_text(
        ui,
        action,
        &TextStyle::new(if compact { 17. } else { 20. }).weight(Weight::Bold),
        hero.width() - 18.,
    );
    let show_timer = home.timer && (starting || live);
    let elapsed = app
        .running_since
        .filter(|_| live)
        .map(|start| (ui.ctx.time - start).max(0.) as u64)
        .unwrap_or_default();
    let time = format!(
        "{:02}:{:02}:{:02}",
        elapsed / 3600,
        elapsed / 60 % 60,
        elapsed % 60
    );
    let timer = ui.layout_text(&time, &TextStyle::new(14.).mono().weight(Weight::Medium));
    let caption = hero.max.y - y - if show_timer { 11. } else { 0. };
    let center = vec2(hero.center().x, (hero.min.y + y + caption) * 0.5);
    let diameter = home
        .power_size
        .min(hero.width() - 56.)
        .min(caption - hero.min.y - y - 76.)
        .max(84.);
    let id = ui.make_id("connection-status");
    if let Some(node) = ui.access(id, Role::Label, hero) {
        node.label(status);
    }
    {
        let mut p = ui.painter();
        if home.style != 4 {
            if fx.shadows > 0. {
                p.shadow(
                    canvas.translate(vec2(0., 6.)),
                    rad,
                    20.,
                    Color::black(fx.shadows * 0.22),
                );
            }
            if home.style == 5 {
                p.ribbon(
                    canvas,
                    rad,
                    crate::scene::inks(accent_fill),
                    pose.phase,
                    0.43,
                    pose.offset,
                );
            } else if let Some((id, uv)) = image {
                p.image(hero, rad, id, uv, Color::WHITE);
                if home.style >= 2 {
                    p.fill(hero, rad, Color::black(0.43));
                }
            } else {
                p.gradient(
                    hero,
                    rad,
                    Color::hex(0x101932),
                    accent_fill.lerp(Color::hex(0x12223b), 0.46),
                    vec2(0.5, 1.),
                );
            }
            if canvas != hero {
                let d = if home.power_right { -1. } else { 1. };
                p.gradient(
                    canvas,
                    rad,
                    Color::black(0.),
                    Color::hex(0x040a18).alpha(0.83),
                    vec2(d, 0.),
                );
            }
            p.stroke(canvas.shrink(0.5), rad, 1., Color::white(0.16));
        }
        let sx = hero.center().x - state.size.x * 0.5 + 8.;
        let chip = Rect::from_center_size(
            vec2(hero.center().x, hero.min.y + y),
            vec2(state.size.x + 43., if compact { 28. } else { 32. }),
        );
        let light = home.style == 4 && ink.luma() < 0.45;
        if home.style != 5 {
            p.fill(
                chip,
                Corner::Capsule,
                if light {
                    Color::white(0.46)
                } else {
                    Color::black(0.24)
                },
            );
        }
        p.fill(
            Rect::from_center_size(vec2(sx - 13., hero.min.y + y), Vec2::splat(8.)),
            Corner::Capsule,
            dot,
        );
        p.text(vec2(sx, hero.min.y + y - state.size.y * 0.5), &state, ink);
        p.text(
            vec2(center.x - label.size.x * 0.5, caption - label.size.y * 0.5),
            &label,
            ink,
        );
        if show_timer {
            p.text(
                vec2(
                    center.x - timer.size.x * 0.5,
                    caption + 23. - timer.size.y * 0.5,
                ),
                &timer,
                ink.fade(0.78),
            );
        }
    }
    if power(
        ui,
        Rect::from_center_size(center, Vec2::splat(diameter)),
        app,
        ready,
        starting || loading,
        live,
    ) {
        if ready || app.state.enabled {
            app.runner.clear_error();
            app.state.enabled = !app.state.enabled;
            app.save();
        } else if let Some(sub) = active {
            app.start_fetch(ui.ctx, sub.id);
        } else {
            app.open_add();
        }
        ui.ctx.request_relayout();
    }
}

fn connection_options(ui: &mut Ui, area: Rect, app: &mut Mecta) {
    let fx = &app.state.prefs.effects;
    let joined = app.state.prefs.home.style == 5;
    let surface = if joined {
        Surface::Content { dark: true }
    } else {
        ui.content_surface(area, fx.radius)
    };
    let fg = surface.text_color();
    let secondary = surface.secondary_color();
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let mut mode = app.state.connection.mode.index();
    let mut engine = app.state.connection.engine.index();
    let inner = area.shrink2(vec2(
        if joined { 16. } else { 11. },
        if joined { 18. } else { 12. },
    ));
    let advanced = app.is_pro() && inner.height() >= 315.;
    let space = ((inner.height() - 240.) / 260.).clamp(0., 1.);
    let title_h = 24. + space * 14.;
    let gap = 8. + space * 17.;
    let row = (inner.height() - 2. * title_h - gap - if advanced { 36. + gap } else { 0. }) / 5.;
    let mut y = inner.min.y;
    for (group, (title, choices, value, icons)) in [
        (
            tr("Движок", "Engine"),
            &Engine::LABELS[..],
            &mut engine,
            [Icon::Layers, Icon::Flash, Icon::Gear],
        ),
        (
            tr("Режим", "Mode"),
            &ConnectionMode::localized_labels()[..],
            &mut mode,
            [Icon::Grid, Icon::Window, Icon::Link],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let heading = ui.layout_text(title, &TextStyle::new(13.).weight(Weight::Semibold));
        ui.painter().text(
            vec2(inner.min.x + 11., y + title_h * 0.41 - heading.size.y * 0.5),
            &heading,
            secondary,
        );
        y += title_h;
        let plate = Rect::from_min_size(
            vec2(inner.min.x, y),
            vec2(inner.width(), row * choices.len() as f32),
        );
        let current = ui
            .ctx
            .animate(
                ui.make_id(("selected-slide", group)),
                *value as f32,
                fx.spring(),
            )
            .clamp(-0.04, choices.len() as f32 - 0.96);
        let slider = Rect::from_min_size(
            plate.min + vec2(3.5, current * row + 3.5),
            vec2(inner.width() - 7., row - 7.),
        );
        let radius = (slider.height() * 0.40).min(15.);
        let glint = fx.highlights;
        let dark = surface.darkness() > 0.5;
        let mut p = ui.painter();
        if !joined {
            p.fill(
                plate,
                radius + 4.,
                if dark {
                    Color::black(0.13)
                } else {
                    Color::black(0.045)
                },
            );
        }

        p.shadow(
            slider.translate(vec2(0., 2.)),
            radius,
            7.,
            Color::black(0.16 * fx.shadows),
        );
        p.fill(
            slider,
            radius,
            if joined {
                Color::white(0.105)
            } else {
                accent_fill.alpha(if dark { 0.30 } else { 0.19 })
            },
        );
        p.gradient(
            slider,
            radius,
            Color::white(if dark { 0.10 } else { 0.44 }),
            Color::white(0.025),
            vec2(0.24, 0.95),
        );
        p.stroke(slider, radius, 1., Color::white(0.18 * glint));
        for (index, label) in choices.iter().enumerate() {
            let r = Rect::from_min_size(
                vec2(inner.min.x + 3.5, y + 3.5),
                vec2(inner.width() - 7., row - 7.),
            );
            let id = ui.make_id(("connection-option", group, index));
            let selected = *value == index;
            let response = ui.interact(id, r.expand(2.), Sense::Click);
            ui.ctx.focusable(id);
            if let Some(node) = ui.access(id, Role::Tab, r) {
                node.label(*label).selected(selected);
            }
            if response.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            }
            let over = ui.ctx.animate_bool(
                id.with("hover"),
                response.hovered || response.held,
                Tuning::SNAP,
            );
            let amount = (1. - (current - index as f32).abs()).clamp(0., 1.);
            let narrow = r.width() < 154.;
            let left = if narrow { 11. } else { 38. };
            let name = fit_text(
                ui,
                label,
                &TextStyle::new(fx.text_size.min(if narrow { 13. } else { 16. }))
                    .weight(Weight::Semibold),
                r.width() - left - 27.,
            );
            let mut p = ui.painter();
            if over > 0. {
                p.fill(r, radius, fg.fade(0.075 * over));
            }
            if !narrow {
                p.icon(
                    vec2(r.min.x + 21., r.center().y),
                    18.,
                    icons[index],
                    secondary.lerp(fg, amount),
                );
            }
            if amount > 0. {
                let mark = vec2(r.max.x - 17., r.center().y);
                p.icon(mark, 15., Icon::Check, fg.fade(amount));
            }
            p.text(
                vec2(r.min.x + left, r.center().y - name.size.y * 0.5),
                &name,
                fg.fade(0.78 + 0.22 * amount),
            );
            ui.focus_ring(id, r, radius);
            if response.clicked() {
                *value = index;
            }
            y += row;
        }
        y += gap;
    }
    if advanced {
        let r = Rect::from_min_size(
            vec2(inner.min.x, inner.max.y - 36.),
            vec2(inner.width(), 36.),
        );
        let more = ui.in_rect("network-options", r, |ui| {
            ui.surface = surface;
            ui.add(
                GlassButton::new(tr("DNS и порт", "DNS and port"))
                    .icon(Icon::Sliders)
                    .width(r.width()),
            )
        });
        if more.clicked() {
            app.settings_section = 3;
            app.tab = 1;
            motion::reset(ui.ctx);
            rust_glass::widgets::scroll::set_scroll_offset(ui, "settings-scroll", Vec2::ZERO);
            ui.ctx.request_relayout();
        }
    }
    if mode != app.state.connection.mode.index() || engine != app.state.connection.engine.index() {
        app.state.connection.mode = ConnectionMode::from_index(mode);
        app.state.connection.engine = Engine::from_index(engine);
        app.runner.clear_error();
        app.save();
        ui.ctx.request_relayout();
    }
}

fn current(ui: &mut Ui, area: Rect, app: &mut Mecta) {
    let prefs = &app.state.prefs;
    let fx = &prefs.effects;
    let sub = app.state.active_subscription();
    let server = sub.and_then(|s| s.selected_server());
    let title = if let Some(s) = server {
        server_name_without_country(&s.name).to_string()
    } else if let Some(sub) = sub {
        sub.name.clone()
    } else {
        APP_NAME.to_string()
    };
    let id = ui.make_id("current-server");
    let card = ui.interact(id, area, Sense::Click);
    if card.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
    }
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::Button, area) {
        node.label(tr("Текущий сервер", "Current server"))
            .value(title.clone());
    }
    let surface = ui.glass(
        ui.make_id("selected"),
        area,
        fx.radius,
        ui.ctx.theme.thick,
        false,
    );
    let compact = area.height() < 130.;
    let inner = area.shrink2(vec2(
        if compact { 14. } else { 18. },
        if compact { 12. } else { 15. },
    ));
    let fg = surface.text_color();
    let secondary = surface.secondary_color();
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), card.hovered, Tuning::SNAP)
        .clamp(0., 1.);
    let accent = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let flag = server
        .filter(|_| prefs.home.flags)
        .and_then(|s| crate::widgets::country_code_prefix(&s.name));
    let image = if compact { 41. } else { 50. };
    let has_ping = fx.quick_ping && server.is_some_and(|s| s.is_valid());
    let x = inner.min.x + image + 14.;
    let w = inner.max.x - x - if compact && has_ping { 142. } else { 26. };
    let name = fit_text(
        ui,
        &title,
        &TextStyle::new(if compact { 17. } else { 22. }).weight(Weight::Bold),
        w,
    );
    let info = if let (Some(s), Some(sub)) = (server, sub) {
        let mut info = sub.name.clone();
        if prefs.home.protocol {
            info.push_str("  ·  ");
            info.push_str(s.kind.label());
        }
        if fx.show_details {
            info.push_str("  ·  ");
            info.push_str(&s.address());
        }
        info
    } else if sub.is_some_and(|sub| sub.servers.is_empty()) {
        tr(
            "Нажмите «Обновить», чтобы загрузить серверы",
            "Press Refresh to load servers",
        )
        .to_owned()
    } else {
        tr("Нажмите, чтобы выбрать сервер", "Click to choose a server").to_owned()
    };
    let detail = fit_text(ui, &info, &TextStyle::new(13.), w);
    let center = if compact {
        area.center().y
    } else {
        inner.min.y + (inner.height() - 42.) * 0.5
    };
    let tile = Rect::from_center_size(vec2(inner.min.x + image * 0.5, center), Vec2::splat(image));
    let tile_rad = image * 0.34;
    let hint = if !compact && area.height() > 149. {
        Some(ui.layout_text(
            tr("Текущий сервер", "Current server"),
            &TextStyle::new(12.5).weight(Weight::Semibold),
        ))
    } else {
        None
    };
    let title_y = center - (name.size.y + detail.size.y + 3.) * 0.5
        + hint.as_ref().map_or(0., |h| (h.size.y + 3.) * 0.5);
    {
        let mut p = ui.painter();
        if hover > 0. {
            p.stroke(area.shrink(0.75), fx.radius, 1.3, fg.fade(0.26 * hover));
        }
        p.gradient(
            tile,
            tile_rad,
            fg.fade(0.15 + hover * 0.08),
            accent.alpha(0.12),
            vec2(0.14, 0.93),
        );
        p.stroke(tile, tile_rad, 1., fg.fade(0.13));
        if let Some(code) = flag.as_deref() {
            crate::widgets::draw_server_flag(
                &mut p,
                code,
                Rect::from_center_size(tile.center(), vec2(image * 0.63, image * 0.45)),
            );
        } else {
            p.icon(tile.center(), image * 0.53, Icon::Layers, fg);
        }
        if let Some(hint) = hint {
            p.text(vec2(x, title_y - hint.size.y - 3.), &hint, secondary);
        }
        p.text(vec2(x, title_y), &name, fg);
        p.text(vec2(x, title_y + name.size.y + 3.), &detail, secondary);
        p.icon(
            vec2(inner.max.x - 9. + hover * 2., center),
            19.,
            Icon::ChevronRight,
            fg.fade(0.68 + 0.32 * hover),
        );
    }
    if !compact {
        let prompt = cfg!(target_os = "linux")
            && app.state.enabled
            && app.state.connection.mode.uses_tun()
            && !app.runner.is_connected();
        let text = if prompt {
            tr(
                "Подтвердите доступ в окне Polkit, если оно появится",
                "Approve the Polkit prompt if shown",
            )
            .to_owned()
        } else if server.is_none() || !prefs.home.options || !fx.show_details {
            format!(
                "{}  ·  {}",
                app.state.connection.engine.label(),
                app.state.connection.mode.label()
            )
        } else {
            config::proxy_hint(&app.state.connection)
        };
        let line = fit_text(
            ui,
            &text,
            &TextStyle::new(12.5),
            inner.width() - if has_ping { 111. } else { 0. },
        );
        let mut p = ui.painter();
        p.line(
            vec2(inner.min.x, inner.max.y - 41.),
            vec2(inner.max.x, inner.max.y - 41.),
            1.,
            fg.fade(0.105),
        );
        p.text(
            vec2(inner.min.x, inner.max.y - 16. - line.size.y * 0.5),
            &line,
            secondary,
        );
    }
    let ping_pos = if compact {
        vec2(inner.max.x - 128., center - 18.)
    } else {
        vec2(inner.max.x - 100., inner.max.y - 34.)
    };
    if fx.quick_ping
        && let Some(sub) = sub
        && let Some(j) = sub.selected_index()
        && sub.servers[j].is_valid()
    {
        use crate::latency::Reading;
        let key = (sub.id, sub.servers[j].id);
        let reading = app.timings.get(key);
        let ping = crate::latency::label(ui.ctx, ("quick", key), reading, fx.spring());
        let label = ping.text.clone();
        let region = Rect::from_min_size(ping_pos, vec2(100., 36.));
        let check = ui.in_rect("quick-ping", region, |ui| {
            ui.surface = surface;
            ui.enabled = reading != Some(Reading::Pending);
            ui.add(
                GlassButton::new(&label)
                    .width(region.width())
                    .label_motion(ping.scale, ping.alpha),
            )
            .on_hover_text(ui, reading.unwrap_or(Reading::Pending).hint())
        });
        ui.ctx.access_label(
            check.id,
            format!("{} · {label}", tr("Текущий сервер", "Current server")),
        );
        if check.clicked() && reading != Some(Reading::Pending) {
            app.timings.enqueue(sub, j);
            ui.ctx.request_repaint();
        }
    }
    ui.focus_ring(id, area, fx.radius);
    if card.clicked {
        if app.state.subscriptions.is_empty() {
            app.open_add();
        } else {
            app.picker.open();
            app.server_sheet_open = true;
        }
        ui.ctx.request_relayout();
    }
}

/// The two views share the same index implementation and keep independent filters.
fn expanded(ui: &mut Ui, area: Rect, app: &mut Mecta) {
    let prefs = &app.state.prefs;
    let home = prefs.home;
    let surface = ui.content_surface(area, prefs.effects.radius);
    ui.surface = surface;
    let fg = surface.text_color();
    let inner = area.shrink2(vec2(12., 13.));
    let progress = app.timings.progress();
    let narrow = inner.width() < 430.;
    let updating = !app.fetching.is_empty();
    let title = ui.layout_text(
        tr("Подписки", "Subscriptions"),
        &TextStyle::new(19.).weight(Weight::Bold),
    );
    let origin = inner.min + vec2(5., 18.);
    let count = ui.layout_text(
        &app.state.subscriptions.len().to_string(),
        &TextStyle::new(12.).weight(Weight::Bold),
    );
    let badge = Rect::from_center_size(
        origin + vec2(title.size.x + 22., 0.),
        vec2(count.size.x + 16., 23.),
    );
    crate::surprises::observe(ui, crate::surprises::Spot::Counter, badge);
    let mut p = ui.painter();
    p.glass_text(origin - vec2(0., title.size.y * 0.5), &title, fg);
    p.text_centered(badge, &count, fg.fade(0.6), 1.);
    let mut action = None;
    if home.actions || progress.is_some() {
        ui.in_rect("batch", inner, |ui| {
            ui.horizontal_right(|ui| {
                ui.spacing = 7.;
                for refresh in [true, false] {
                    let (label, icon, enabled) = if refresh {
                        (
                            if updating {
                                tr("Загрузка…", "Updating…")
                            } else {
                                tr("Обновить все", "Refresh all")
                            },
                            Icon::Download,
                            !updating,
                        )
                    } else if progress.is_some() {
                        (tr("Стоп", "Stop"), Icon::Close, true)
                    } else {
                        (
                            tr("Пинг всех", "Ping all"),
                            Icon::Flash,
                            app.state
                                .subscriptions
                                .iter()
                                .any(|s| !s.servers.is_empty()),
                        )
                    };
                    let mut button = if narrow && refresh {
                        GlassButton::icon_only(icon)
                    } else {
                        GlassButton::new(label).icon(icon)
                    };
                    if !refresh {
                        button = button.tinted(ui.ctx.theme.accent);
                    }
                    ui.enabled = enabled;
                    let response = ui.add(button).on_hover_text(
                        ui,
                        if refresh {
                            label
                        } else {
                            crate::latency::Reading::Pending.hint()
                        },
                    );
                    ui.ctx
                        .access_label(response.id, format!("{} · {label}", tr("Главная", "Home")));
                    if response.clicked() && enabled {
                        if refresh {
                            action = Some(ServerSheetAction::Refresh(None));
                        } else if progress.is_some() {
                            app.timings.stop();
                            ui.ctx.request_repaint();
                        } else {
                            action = Some(ServerSheetAction::Ping(None));
                        }
                    }
                }
            });
        });
    }
    let picker = &mut app.home_picker;
    let sort_w = if narrow { 140. } else { 170. };
    let field = Rect::from_min_size(
        inner.min + vec2(0., 47.),
        vec2(inner.width() - sort_w - 8., 36.),
    );
    let search = ui.in_rect("search", field, |ui| {
        ui.add(
            TextEdit::new(&mut picker.query)
                .search()
                .width(field.width())
                .hint(tr("Найти сервер", "Find server")),
        )
    });
    ui.ctx
        .access_label(search.id, tr("Найти сервер", "Find server"));
    let sort = Rect::from_min_size(
        vec2(inner.max.x - sort_w, field.min.y + 1.),
        vec2(sort_w, 34.),
    );
    let labels = [tr("Все", "All"), tr("А–Я", "A–Z"), tr("мс", "ms")];
    let mut order = prefs.effects.server_order;
    let sorted = ui.in_rect("sort", sort, |ui| {
        ui.add(Segmented::new(&mut order, &labels).width(sort_w))
            .on_hover_text(
                ui,
                tr(
                    "Порядок подписки, имя или задержка",
                    "Provider order, name or latency",
                ),
            )
            .changed()
    });
    let mut reset = sorted || search.changed();
    if search.changed() {
        picker.search_folds.clear();
    }
    if reset {
        picker.invalidate();
    }
    let options = (order, home.favorites_first, home.fold_groups);
    if picker.options != options {
        if picker.options.2 != home.fold_groups {
            picker.initial_active = app.state.active;
            picker.folds.clear();
        }
        picker.options = options;
        picker.invalidate();
        reset = true;
    }
    if !picker.valid {
        picker.rebuild(
            &app.state.subscriptions,
            order,
            &app.timings,
            app.developer.as_ref().and_then(|dev| dev.search.as_ref()),
        );
    }
    let mut toggle = None;
    let mut edit = None;
    let mut delete = None;
    let mut favorite = None;
    let mut check = None;
    let footer = if let Some((n, total)) = progress {
        let r = Rect::from_min_size(
            vec2(inner.min.x + 4., inner.max.y - 14.),
            vec2(inner.width() - 114., 5.),
        );
        ui.in_rect("progress", r, |ui| {
            ui.add(ProgressBar::new(n as f32 / total.max(1) as f32).height(5.));
        });
        let text = ui.layout_text(&format!("{n} / {total}"), &TextStyle::new(12.));
        ui.painter().text(
            vec2(
                inner.max.x - text.size.x - 6.,
                r.center().y - text.size.y * 0.5,
            ),
            &text,
            fg,
        );
        28.
    } else {
        0.
    };
    let list = Rect {
        min: inner.min + vec2(0., 94.),
        max: inner.max - vec2(0., footer),
    };
    ui.in_rect("expanded", list, |ui| {
        ui.spacing = 3.;
        if reset {
            rust_glass::widgets::scroll::set_scroll_offset(ui, "home-servers", Vec2::ZERO);
        }
        if picker.rows.is_empty() {
            ui.space(16.);
            ui.label(tr("Ничего не найдено", "No matches"));
        }
        ScrollArea::new()
            .id("home-servers")
            .height(list.height())
            .fade(3., 7.)
            .show_rows(ui, home.row_height, picker.rows.len(), |ui, range| {
                for &(i, j) in &picker.rows[range] {
                    let sub = &app.state.subscriptions[i];
                    if let Some(j) = j {
                        let s = &sub.servers[j];
                        let key = (sub.id, s.id);
                        let selected =
                            app.state.active == Some(sub.id) && sub.selected_server == Some(s.id);
                        use crate::widgets::RowAction;
                        match server_row(
                            ui,
                            key,
                            s,
                            selected,
                            app.timings.get(key),
                            prefs,
                            Some(sub.favorites.contains(&s.id)),
                        ) {
                            RowAction::Choose => {
                                action = Some(ServerSheetAction::Pick {
                                    sub_id: sub.id,
                                    server_id: s.id,
                                })
                            }
                            RowAction::Measure => check = Some((i, j)),
                            RowAction::Favorite => favorite = Some((i, s.id)),
                            RowAction::None => {}
                        }
                        continue;
                    }
                    let loading = app.fetching.contains_key(&sub.id);
                    let error = app.fetch_errors.get(&sub.id);
                    let row = ui.allocate(vec2(ui.available_width(), home.row_height));
                    let button_w = if row.width() < 370. { 32. } else { 36. };
                    let title = Rect {
                        min: row.min,
                        max: vec2(row.max.x - button_w * 4. - 4., row.max.y),
                    };
                    let id = ui.make_id(("fold", sub.id));
                    let disclosure = ui.interact(id, title, Sense::Click);
                    let folded = picker.folded(sub.id);
                    if let Some(node) = ui.access(id, Role::Button, title) {
                        node.label(format!("{} · {}", tr("Подписка", "Subscription"), sub.name))
                            .selected(!folded);
                    }
                    ui.ctx.focusable(id);
                    if disclosure.hovered {
                        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                    }
                    let color = if error.is_some() {
                        blocks::danger_color(ui)
                    } else {
                        surface.secondary_color()
                    };
                    let detail = if loading {
                        tr("Обновление…", "Refreshing…").to_owned()
                    } else if let Some(err) = error {
                        err.clone()
                    } else {
                        format!("{}  ·  {}", tr("Серверы", "Servers"), sub.servers.len())
                    };
                    let name = fit_text(
                        ui,
                        &sub.name,
                        &TextStyle::new(15.).weight(Weight::Bold),
                        title.width() - 38.,
                    );
                    let info = fit_text(ui, &detail, &TextStyle::new(11.5), title.width() - 38.);
                    let cy = row.center().y;
                    let row_fill =
                        ui.ctx
                            .theme
                            .fill(fg.fade(if disclosure.hovered { 0.11 } else { 0.055 }));
                    let mut p = ui.painter();
                    if disclosure.hovered {
                        p.fill(row.shrink2(vec2(0., 1.)), 12., row_fill);
                    } else {
                        p.line(
                            row.min + vec2(8., 0.),
                            vec2(row.max.x - 8., row.min.y),
                            1.,
                            fg.fade(0.10),
                        );
                    }
                    p.icon(
                        vec2(row.min.x + 16., cy),
                        16.,
                        if folded {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        fg,
                    );
                    p.text(
                        vec2(row.min.x + 31., cy - 8. - name.size.y * 0.5),
                        &name,
                        fg,
                    );
                    p.text(
                        vec2(row.min.x + 31., cy + 10. - info.size.y * 0.5),
                        &info,
                        color,
                    );
                    if let Some(err) = error {
                        disclosure.on_hover_text(ui, err);
                    }
                    ui.focus_ring(id, title, 12.);
                    if disclosure.clicked() {
                        toggle = Some(sub.id);
                    }
                    for (idx, (icon, label, enabled)) in [
                        (
                            Icon::Flash,
                            tr("Пинг подписки", "Ping subscription"),
                            !sub.servers.is_empty(),
                        ),
                        (
                            Icon::Download,
                            tr("Обновить подписку", "Refresh subscription"),
                            !loading,
                        ),
                        (Icon::Pencil, tr("Изменить", "Edit"), true),
                        (Icon::Trash, tr("Удалить", "Delete"), true),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let rect = Rect::from_center_size(
                            vec2(row.max.x - 4. - (3.5 - idx as f32) * button_w, cy),
                            Vec2::splat(button_w),
                        );
                        let id = id.with(idx);
                        let response = ui
                            .interact(id, rect, if enabled { Sense::Click } else { Sense::Hover })
                            .on_hover_text(ui, label);
                        if let Some(node) = ui.access(id, Role::Button, rect) {
                            node.label(format!("{label} · {}", sub.name));
                            node.disabled = !enabled;
                        }
                        if enabled {
                            ui.ctx.focusable(id);
                        }
                        let tint = if idx == 3 && response.hovered {
                            blocks::danger_color(ui)
                        } else {
                            fg
                        };
                        if enabled && response.hovered {
                            ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                            let hover_fill = ui.ctx.theme.fill(tint.fade(0.12));
                            ui.painter()
                                .fill(rect.shrink(1.), Corner::Capsule, hover_fill);
                        }
                        ui.painter().icon(
                            rect.center(),
                            17.,
                            icon,
                            tint.fade(if enabled { 0.87 } else { 0.28 }),
                        );
                        ui.focus_ring(id, rect, Corner::Capsule);
                        if enabled && response.clicked() {
                            match idx {
                                0 => action = Some(ServerSheetAction::Ping(Some(sub.id))),
                                1 => action = Some(ServerSheetAction::Refresh(Some(sub.id))),
                                2 => edit = Some(i),
                                _ => delete = Some(sub.id),
                            }
                        }
                    }
                }
            });
    });
    if let Some(id) = toggle {
        if picker.query.trim().is_empty() {
            picker.folds.insert(id, !picker.folded(id));
        } else if !picker.search_folds.insert(id) {
            picker.search_folds.remove(&id);
        }
        picker.invalidate();
        ui.ctx.request_relayout();
    }
    if let Some((i, id)) = favorite {
        let set = &mut app.state.subscriptions[i].favorites;
        if !set.insert(id) {
            set.remove(&id);
        }
        picker.invalidate();
        app.picker.invalidate();
        app.save();
        ui.ctx.request_relayout();
    }
    if sorted {
        app.state.prefs.effects.server_order = order;
        app.picker.invalidate();
        app.save();
        ui.ctx.request_relayout();
    }
    if let Some((i, j)) = check {
        app.timings.enqueue(&app.state.subscriptions[i], j);
        ui.ctx.request_repaint();
    }
    if let Some(i) = edit {
        app.open_edit(i);
        ui.ctx.request_relayout();
    }
    if let Some(id) = delete {
        app.request_delete(id);
        ui.ctx.request_relayout();
    }
    app.server_action(ui.ctx, action);
}

/// What the user did in the server picker sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerSheetAction {
    /// Make `sub_id` active and use `server_id` from it.
    Pick {
        sub_id: u64,
        server_id: u64,
    },
    /// Download the servers of a subscription again.
    Refresh(Option<u64>),
    Ping(Option<u64>),
    /// Close the sheet.
    Close,
}

/// Only indices are cached. Refreshes, edits, profile switches and removals
/// invalidate them. No copy of an address or credential lives in the index.
#[derive(Default)]
pub(crate) struct Picker {
    query: String,
    rows: Vec<(usize, Option<usize>)>,
    valid: bool,
    focus_search: bool,
    groups: usize,
    options: (usize, bool, bool),
    folds: std::collections::HashMap<u64, bool>,
    initial_active: Option<u64>,
    search_folds: std::collections::HashSet<u64>,
}
impl Picker {
    pub fn invalidate(&mut self) {
        self.valid = false;
    }
    pub fn open(&mut self) {
        self.query.clear();
        self.focus_search = true;
        self.invalidate();
    }
    fn folded(&self, id: u64) -> bool {
        if !self.query.trim().is_empty() {
            return self.search_folds.contains(&id);
        }
        self.folds.get(&id).copied().unwrap_or_else(|| {
            self.query.trim().is_empty() && self.options.2 && self.initial_active != Some(id)
        })
    }
    fn rebuild(
        &mut self,
        subs: &[Subscription],
        order: usize,
        timings: &crate::latency::Timings,
        index: Option<&crate::diagnostics::search::Index>,
    ) {
        self.rows.clear();
        self.groups = 0;
        let needle = self.query.trim().to_lowercase();
        for (i, sub) in subs.iter().enumerate() {
            let all = needle.is_empty() || sub.name.to_lowercase().contains(&needle);
            let start = self.rows.len();
            self.rows.push((i, None));
            if self.folded(sub.id) && needle.is_empty() {
                self.groups += 1;
                continue;
            }
            let cached = index.and_then(|idx| idx.group(i, &sub.servers));
            if let Some(group) = cached {
                let mut add = |j: usize| {
                    if all || group.matches(j, &sub.servers[j], &needle) {
                        self.rows.push((i, Some(j)));
                    }
                };
                if order == 1 {
                    group.alphabetical.iter().copied().for_each(add);
                } else {
                    for j in 0..sub.servers.len() {
                        add(j);
                    }
                }
            } else {
                for (j, server) in sub.servers.iter().enumerate() {
                    if all
                        || server.name.to_lowercase().contains(&needle)
                        || server.host.to_lowercase().contains(&needle)
                        || server.kind.label().to_lowercase().contains(&needle)
                    {
                        self.rows.push((i, Some(j)));
                    }
                }
            }
            // Sort each subscription independently, and only on a cache miss.
            let rows = &mut self.rows[start + 1..];
            match order {
                1 if cached.is_none() => rows.sort_by_cached_key(|&(_, j)| {
                    server_name_without_country(&sub.servers[j.unwrap()].name).to_lowercase()
                }),
                2 => rows.sort_by_key(|&(_, j)| {
                    match timings.get((sub.id, sub.servers[j.unwrap()].id)) {
                        Some(crate::latency::Reading::Ms(n)) => n,
                        None | Some(crate::latency::Reading::Pending) => u32::MAX - 1,
                        _ => u32::MAX,
                    }
                }),
                _ => {}
            }
            if !all && self.rows.len() == start + 1 {
                self.rows.pop();
            } else {
                self.groups += 1;
                if self.folded(sub.id) {
                    self.rows.truncate(start + 1);
                } else if self.options.1 && !sub.favorites.is_empty() {
                    self.rows[start + 1..].sort_by_key(|&(_, j)| {
                        !sub.favorites.contains(&sub.servers[j.unwrap()].id)
                    });
                }
            }
        }
        self.valid = true;
    }
}

pub fn server_sheet(
    ctx: &mut Context,
    open: &mut bool,
    app: &mut Mecta,
) -> Option<ServerSheetAction> {
    let interactive = *open;
    let mut action = None;
    let mut order = app.state.prefs.effects.server_order;
    let row_height = app.state.prefs.effects.server_height();
    let height = (ctx.screen.height() - 42.0).clamp(300.0, 676.0);
    let width = (ctx.screen.width() - 48.0).clamp(300.0, 684.0);
    sheet(ctx, Id::new("server-picker"), open, width, height, |ui| {
        ui.spacing = 6.0;
        let secondary = ui.surface.secondary_color();
        let picker = &mut app.picker;
        let options = (order, app.state.prefs.home.favorites_first, false);
        if picker.options != options {
            picker.options = options;
            picker.invalidate();
        }
        let bar = ui.allocate(vec2(ui.available_width(), 38.0));
        let progress = app.timings.progress();
        let available = app
            .state
            .subscriptions
            .iter()
            .any(|s| !s.servers.is_empty());
        let updating = !app.fetching.is_empty();
        let actions = Rect::from_min_size(vec2(bar.max.x - 284.0, bar.min.y), vec2(284.0, 38.0));
        ui.in_rect("server-actions", actions, |ui| {
            ui.horizontal_right(|ui| {
                ui.spacing = 8.0;
                ui.enabled = interactive && !updating && !app.state.subscriptions.is_empty();
                let refresh = if updating {
                    tr("Обновление…", "Updating…")
                } else {
                    tr("Обновить все", "Refresh all")
                };
                if ui.add(GlassButton::new(refresh).width(138.0)).clicked() && ui.enabled {
                    action = Some(ServerSheetAction::Refresh(None));
                }
                ui.enabled = interactive && (available || progress.is_some());
                let label = if progress.is_some() {
                    tr("Остановить", "Stop tests")
                } else {
                    tr("Пинг всех", "Ping all")
                };
                if ui
                    .add(GlassButton::new(label).width(134.0).prominent())
                    .on_hover_text(ui, crate::latency::Reading::Pending.hint())
                    .clicked()
                    && ui.enabled
                {
                    if progress.is_some() {
                        app.timings.stop();
                        ui.ctx.request_repaint();
                    } else {
                        action = Some(ServerSheetAction::Ping(None));
                    }
                }
            })
        });
        let filters = ui.allocate(vec2(ui.available_width(), 36.0));
        let sort_width = 210.0;
        let field =
            Rect::from_min_size(filters.min, vec2(filters.width() - sort_width - 10.0, 36.0));
        let search = ui.in_rect("filter", field, |ui| {
            ui.add(
                TextEdit::new(&mut picker.query)
                    .search()
                    .width(field.width())
                    .hint(tr(
                        "Поиск по серверам и подпискам",
                        "Search servers and subscriptions",
                    )),
            )
        });
        let sort = Rect::from_min_size(
            vec2(filters.max.x - sort_width, filters.min.y + 1.0),
            vec2(sort_width, 34.0),
        );
        let labels = if i18n::is_english() {
            ["Default", "A–Z", "ms"]
        } else {
            ["Список", "А–Я", "мс"]
        };
        let changed = ui.in_rect("order", sort, |ui| {
            ui.add(Segmented::new(&mut order, &labels).width(sort_width))
                .on_hover_text(
                    ui,
                    tr(
                        "Порядок подписки, по имени или по задержке",
                        "Provider order, name, or latency",
                    ),
                )
                .changed()
        });
        if changed {
            picker.options.0 = order;
            picker.invalidate();
        }
        ui.ctx
            .access_label(search.id, tr("Поиск серверов", "Search servers"));
        if interactive && picker.focus_search {
            picker.focus_search = false;
            ui.ctx.set_focus(Some(search.id));
        }
        if search.changed() {
            picker.invalidate();
        }
        if !picker.valid {
            picker.rebuild(
                &app.state.subscriptions,
                order,
                &app.timings,
                app.developer.as_ref().and_then(|dev| dev.search.as_ref()),
            );
            rust_glass::widgets::scroll::set_scroll_offset(ui, "server-sheet-scroll", Vec2::ZERO);
        }
        let count = picker.rows.len() - picker.groups;
        let heading = format!("{}  ·  {count}", tr("Серверы", "Servers"));
        let title = fit_text(
            ui,
            &heading,
            &TextStyle::new(19.0).weight(Weight::Bold),
            bar.width() - 290.0,
        );
        let fg = ui.surface.text_color();
        ui.painter().text(
            vec2(bar.min.x, bar.center().y - title.size.y * 0.5),
            &title,
            fg,
        );
        let body_h = (ui.available_height() - 58.0).max(90.0);
        ui.space(4.0);
        if picker.rows.is_empty() {
            ui.space(24.0);
            let msg = if app.state.subscriptions.is_empty() {
                tr(
                    "Сначала добавьте подписку на главной.",
                    "Add a subscription on Home first.",
                )
            } else {
                tr(
                    "Совпадений нет. Измените запрос.",
                    "No matches. Try another search.",
                )
            };
            ui.styled_text(msg, TextStyle::new(14.0), secondary);
        } else {
            ScrollArea::new()
                .id("server-sheet-scroll")
                .height(body_h)
                .fade(5.0, 10.0)
                .show_rows(ui, row_height, picker.rows.len(), |ui, range| {
                    for &(i, j) in &picker.rows[range] {
                        let sub = &app.state.subscriptions[i];
                        let active = app.state.active == Some(sub.id);
                        if let Some(j) = j {
                            let s = &sub.servers[j];
                            let key = (sub.id, s.id);
                            let result = server_row(
                                ui,
                                key,
                                s,
                                active && sub.selected_server == Some(s.id),
                                app.timings.get(key),
                                &app.state.prefs,
                                None,
                            );
                            if interactive {
                                match result {
                                    crate::widgets::RowAction::Choose => {
                                        action = Some(ServerSheetAction::Pick {
                                            sub_id: sub.id,
                                            server_id: s.id,
                                        })
                                    }
                                    crate::widgets::RowAction::Measure => {
                                        app.timings.enqueue(sub, j);
                                        ui.ctx.request_repaint();
                                    }
                                    _ => {}
                                }
                            }
                            continue;
                        }
                        let loading = app.fetching.contains_key(&sub.id);
                        let error = app.fetch_errors.get(&sub.id);
                        let r = ui.allocate(vec2(ui.available_width(), row_height));
                        let room = r.width() - 244.0;
                        let name = fit_text(
                            ui,
                            &sub.name,
                            &TextStyle::new(15.0).weight(Weight::Semibold),
                            room,
                        );
                        let count = format!("{} {}", tr("Серверов", "Servers"), sub.servers.len());
                        let label = if loading {
                            tr("Обновление…", "Refreshing…")
                        } else if let Some(err) = error {
                            err
                        } else {
                            &count
                        };
                        let info = fit_text(ui, label, &TextStyle::new(12.0), room);
                        let fg = ui.surface.text_color();
                        let hint = if error.is_some() {
                            blocks::danger_color(ui)
                        } else {
                            secondary
                        };
                        let mut p = ui.painter();
                        p.text(r.min + vec2(4.0, 12.0), &name, fg);
                        p.text(r.min + vec2(4.0, 34.0), &info, hint);
                        let area = Rect::from_center_size(
                            vec2(r.max.x - 181.0, r.center().y),
                            vec2(92.0, 36.0),
                        );
                        let ping = ui.in_rect(("ping-sub", sub.id), area, |ui| {
                            ui.enabled = interactive && !sub.servers.is_empty();
                            ui.add(GlassButton::new(tr("Пинг", "Ping")).width(92.0))
                                .on_hover_text(
                                    ui,
                                    tr(
                                        "Проверить все серверы подписки",
                                        "Test every server in this subscription",
                                    ),
                                )
                        });
                        ui.ctx.access_label(
                            ping.id,
                            if i18n::is_english() {
                                format!("Ping “{}”", sub.name)
                            } else {
                                format!("Пинг «{}»", sub.name)
                            },
                        );
                        if ping.clicked() && interactive && !sub.servers.is_empty() {
                            action = Some(ServerSheetAction::Ping(Some(sub.id)));
                        }
                        let button = Rect::from_center_size(
                            vec2(r.max.x - 63.0, r.center().y),
                            vec2(124.0, 36.0),
                        );
                        let refresh = ui.in_rect(("refresh", sub.id), button, |ui| {
                            ui.enabled = interactive && !loading;
                            ui.add(
                                GlassButton::new(tr("Обновить", "Refresh"))
                                    .icon(Icon::Download)
                                    .width(124.0),
                            )
                        });
                        ui.ctx.access_label(
                            refresh.id,
                            if i18n::is_english() {
                                format!("Refresh “{}”", sub.name)
                            } else {
                                format!("Обновить «{}»", sub.name)
                            },
                        );
                        if refresh.clicked() && interactive && !loading {
                            action = Some(ServerSheetAction::Refresh(Some(sub.id)));
                        }
                    }
                });
        }
        let footer = Rect::from_min_size(
            vec2(ui.max_rect.min.x, ui.max_rect.max.y - 38.0),
            vec2(ui.max_rect.width(), 38.0),
        );
        let status = if let Some((n, total)) = progress {
            let bar = Rect::from_min_size(
                footer.min + vec2(2.0, -5.0),
                vec2((footer.width() - 144.0).min(460.0), 4.0),
            );
            ui.in_rect("check-progress", bar, |ui| {
                let r = ui.add(ProgressBar::new(n as f32 / total.max(1) as f32).height(4.0));
                ui.ctx
                    .access_label(r.id, tr("Проверка серверов", "Checking servers"));
            });
            format!(
                "{}  {n} / {total}  ·  GET  ·  Keep-Alive",
                tr("Проверено", "Checked")
            )
        } else if updating {
            format!(
                "{}  {}",
                tr("Обновление подписок", "Updating subscriptions"),
                app.fetching.len()
            )
        } else {
            tr(
                "GET через прокси  ·  Keep-Alive  ·  www.gstatic.com",
                "GET via proxy  ·  Keep-Alive  ·  www.gstatic.com",
            )
            .to_owned()
        };
        let caption = fit_text(ui, &status, &TextStyle::new(12.5), footer.width() - 144.0);
        ui.painter().text(
            vec2(footer.min.x + 2.0, footer.center().y - caption.size.y * 0.5),
            &caption,
            secondary,
        );
        ui.in_rect("server-sheet-footer", footer, |ui| {
            ui.horizontal_right(|ui| {
                if ui
                    .add(GlassButton::new(tr("Закрыть", "Close")).width(122.0))
                    .clicked()
                    && interactive
                {
                    action = Some(ServerSheetAction::Close);
                }
            })
        });
    });
    if order != app.state.prefs.effects.server_order {
        app.state.prefs.effects.server_order = order;
        app.save();
        ctx.request_relayout();
    }
    if matches!(
        action,
        Some(ServerSheetAction::Pick { .. } | ServerSheetAction::Close)
    ) {
        *open = false;
    }
    action
}

/// Section heading with the profile counter and a short usage hint.
fn section_header(ui: &mut Ui, count: usize, ink: BackgroundInk) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 26.0));
    let text_color = ink.primary;
    let secondary = ink.secondary;
    let fill = if ink.on_light {
        Color::black(0.07)
    } else {
        Color::white(0.12)
    };

    let title = ui.layout_text(
        tr("Подписки", "Subscriptions"),
        &TextStyle::new(18.0).weight(Weight::Semibold),
    );
    let count_text = count.to_string();
    let count_l = ui.layout_text(&count_text, &TextStyle::new(12.0).weight(Weight::Semibold));
    let pill = Rect::from_center_size(
        vec2(
            rect.min.x + title.size.x + 10.0 + (count_l.size.x + 16.0) * 0.5,
            rect.center().y,
        ),
        vec2(count_l.size.x + 16.0, 21.0),
    );
    let hint = tr(
        "Нажмите — активировать · Зажмите — изменить размер",
        "Click — activate · Hold — resize",
    );
    crate::surprises::observe(ui, crate::surprises::Spot::Counter, pill);
    let hint_l = ui.layout_text(hint, &TextStyle::new(12.5));
    let mut p = ui.painter();
    p.text(
        vec2(rect.min.x, rect.center().y - title.size.y * 0.5),
        &title,
        text_color,
    );
    p.fill(pill, Corner::Capsule, fill);
    p.text_centered(pill, &count_l, secondary, 1.0);
    if rect.max.x - (pill.max.x + 18.0) > hint_l.size.x {
        p.text(
            vec2(
                rect.max.x - hint_l.size.x,
                rect.center().y - hint_l.size.y * 0.5,
            ),
            &hint_l,
            secondary.fade(0.82),
        );
    }
}

/// Subscription blocks in a bento grid, or a friendly empty state.
fn subscriptions(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let subs = &app.state.subscriptions;
    // A subscription that disappeared also leaves the resize mode.
    if let Some(id) = app.resize_id
        && !subs.iter().any(|s| s.id == id)
    {
        app.resize_id = None;
    }
    section_header(ui, subs.len(), ink);
    let active = app.state.active;
    let enabled = app.state.enabled;
    let tile_h = if app.state.prefs.effects.compact {
        128.0
    } else {
        TILE_HEIGHT
    };
    let cells: Vec<blocks::Cell> = subs
        .iter()
        .map(|sub| match sub.size {
            TileSize::Small => blocks::Cell::new(1, tile_h),
            TileSize::Wide => blocks::Cell::new(2, tile_h),
            TileSize::Large => blocks::Cell::new(2, tile_h * 2.0 + blocks::GAP),
        })
        .collect();
    let mut pending = None;
    blocks::bento(ui, &cells, |ui, index, rect| {
        if !rect.expand(64.0).intersect(ui.clip).is_positive() {
            return;
        }
        let sub = &subs[index];
        let is_active = active == Some(sub.id);
        let loading = app.fetching.contains_key(&sub.id);
        let error = app.fetch_errors.get(&sub.id).map(String::as_str);
        let resizing = app.resize_id == Some(sub.id);
        let action = subscription_tile(
            ui,
            sub,
            rect,
            crate::widgets::TileState {
                active: is_active,
                live: is_active && enabled && app.runner.is_connected(),
                loading,
                error,
                resizing,
                prefs: &app.state.prefs,
                timings: &app.timings,
            },
        );
        if action != TileAction::None {
            pending = Some((index, action));
        }
    });
    if let Some((index, action)) = pending {
        let sub = &subs[index];
        let id = sub.id;
        let name = short(&sub.name, 24);
        match action {
            TileAction::Select if active != Some(id) => {
                app.resize_id = None;
                app.state.active = Some(id);
                app.runner.clear_error();
                if sub.selected_server().is_none() {
                    app.state.enabled = false;
                }
                app.save();
                let text = if app.state.enabled {
                    if i18n::is_english() {
                        format!("Switching to “{}”", name)
                    } else {
                        format!("Переключение на «{}»", name)
                    }
                } else if i18n::is_english() {
                    format!("Active subscription — “{}”", name)
                } else {
                    format!("Активная подписка — «{}»", name)
                };
                ui.ctx.notify(Some(Icon::Check), text);
                ui.ctx.request_relayout();
            }
            TileAction::Refresh => app.start_fetch(ui.ctx, id),
            TileAction::Edit => app.open_edit(index),
            TileAction::Delete => app.request_delete(id),
            TileAction::LongPress => {
                if app.resize_id != Some(id) {
                    app.resize_id = Some(id);
                    ui.ctx.request_relayout();
                }
            }
            TileAction::Resize(size) => {
                app.resize_id = None;
                if let Some(entry) = app.state.subscriptions.iter_mut().find(|s| s.id == id)
                    && entry.size != size
                {
                    entry.size = size;
                    app.save();
                    let phrase = match size {
                        TileSize::Small => tr("обычный размер", "standard size"),
                        TileSize::Wide => tr("широкий блок", "wide block"),
                        TileSize::Large => tr("большой блок", "large block"),
                    };
                    ui.ctx.notify(
                        Some(Icon::Check),
                        if i18n::is_english() {
                            format!("“{}” — {}", name, phrase)
                        } else {
                            format!("«{}» — {}", name, phrase)
                        },
                    );
                }
                ui.ctx.request_relayout();
            }
            TileAction::CancelResize => {
                app.resize_id = None;
                ui.ctx.request_relayout();
            }
            TileAction::Select | TileAction::None => {}
        }
    }
}

/// Empty subscriptions card with a call to action.
/// A new profile gets one place to start. On compact windows the form
/// comes first so the main action never falls below the fold.
fn first_home(ui: &mut Ui, app: &mut Mecta, height: f32) {
    let home = app.state.prefs.home;
    let width = ui.available_width();
    let stacked = width < 816.;
    let roomy = height >= 480. && !stacked;
    let gap = if roomy { 18. } else { 12. };
    let panel_h = if home.options {
        if roomy {
            height.clamp(484., 558.)
        } else {
            396.
        }
    } else if roomy {
        380.
    } else {
        260.
    };
    let hero_w = if stacked {
        width
    } else {
        (width * 0.39).min(454.)
    };
    let hero_h = if stacked { 260. } else { panel_h };
    let body_w = if stacked { width } else { width - hero_w - gap };
    if !stacked {
        ui.space(((height - panel_h) * 0.34).max(0.));
    }
    let block = ui.allocate(vec2(
        width,
        if stacked {
            panel_h + gap + hero_h
        } else {
            panel_h
        },
    ));
    let hero = Rect::from_min_size(
        if stacked {
            vec2(block.min.x, block.min.y + panel_h + gap)
        } else if home.power_right {
            vec2(block.max.x - hero_w, block.min.y)
        } else {
            block.min
        },
        vec2(hero_w, hero_h),
    );
    let body = Rect::from_min_size(
        if stacked || home.power_right {
            block.min
        } else {
            vec2(hero.max.x + gap, block.min.y)
        },
        vec2(body_w, panel_h),
    );
    let k = motion::reveal(ui.ctx, "start-form");
    motion::with_fade(ui, k, |ui| {
        let body = body.translate(vec2(0., motion::rise(k)));
        let radius = app.state.prefs.effects.radius;
        let surface = ui.glass(
            ui.make_id("first-home"),
            body,
            radius,
            ui.ctx.theme.thick,
            false,
        );
        let pad = if roomy { 32. } else { 21. };
        let inner = body.shrink(pad);
        let fg = surface.text_color();
        let secondary = surface.secondary_color();
        let accent = ui.ctx.theme.fill(ui.ctx.theme.accent);
        let top = inner.min.y;
        let pro = app.is_pro();
        let title = if pro {
            tr("Первая подписка", "Your first subscription")
        } else {
            tr("Вставьте ссылку на VPN", "Paste a VPN link")
        };
        let info = if pro {
            tr(
                "Добавьте ссылку на подписку или отдельную конфигурацию. Здесь появится список серверов.",
                "Add a subscription or a single configuration link. Your servers will appear here.",
            )
        } else {
            tr(
                "Подойдёт ссылка на подписку или конфигурация VLESS, VMess, Trojan, Shadowsocks или Hysteria2.",
                "Use a subscription link or a VLESS, VMess, Trojan, Shadowsocks or Hysteria2 configuration.",
            )
        };
        let size = if roomy { 54. } else { 40. };
        let tile = Rect::from_min_size(inner.min, Vec2::splat(size));
        let profile = app
            .state
            .active_profile()
            .map(|p| p.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(tr("Мой профиль", "My profile"));
        let eyebrow = fit_text(
            ui,
            profile,
            &TextStyle::new(13.5).weight(Weight::Semibold),
            inner.width() - size - 16.,
        );
        let title_y = if roomy {
            top + size + 20.
        } else {
            top + size + 10.
        };
        let heading = fit_text(
            ui,
            title,
            &TextStyle::new(if roomy { 26. } else { 21. }).weight(Weight::Bold),
            inner.width(),
        );
        let hint = ui.layout_text(
            info,
            &TextStyle::new(if roomy { 15. } else { 13.5 }).wrap(inner.width()),
        );
        let hint_y = title_y + heading.size.y + if roomy { 9. } else { 5. };
        {
            let mut p = ui.painter();
            p.gradient(
                tile,
                size * 0.34,
                accent.lerp(Color::WHITE, 0.27),
                accent,
                vec2(0.15, 0.85),
            );
            p.stroke(tile, size * 0.34, 1., Color::white(0.34));
            p.icon(
                tile.center(),
                size * 0.55,
                Icon::User,
                crate::appearance::on_color(accent),
            );
            p.text(
                vec2(tile.max.x + 13., tile.center().y - eyebrow.size.y * 0.5),
                &eyebrow,
                fg.fade(0.82),
            );
            p.text(vec2(inner.min.x, title_y), &heading, fg);
            p.text(vec2(inner.min.x, hint_y), &hint, secondary);
        }
        let y = hint_y + hint.size.y + if roomy { 24. } else { 16. };
        let row = Rect::from_min_size(vec2(inner.min.x, y), vec2(inner.width(), 40.));
        ui.in_rect("first-link", row, |ui| {
            ui.surface = surface;
            if pro {
                if ui
                    .add(
                        GlassButton::new(tr("Добавить подписку", "Add subscription"))
                            .icon(Icon::Plus)
                            .prominent(),
                    )
                    .clicked()
                {
                    app.open_add();
                    ui.ctx.request_relayout();
                }
            } else {
                quick_add(ui, app);
            }
        });
        let (note, color) = if app.quick_error && !pro {
            (
                tr(
                    "Проверьте ссылку и попробуйте ещё раз.",
                    "Check the link and try again.",
                ),
                blocks::danger(surface.darkness() > 0.5),
            )
        } else if pro {
            (
                tr(
                    "Открыть редактор можно и по Ctrl+N.",
                    "You can also open the editor with Ctrl+N.",
                ),
                secondary,
            )
        } else {
            (
                tr(
                    "Название добавится автоматически.",
                    "The name is filled in automatically.",
                ),
                secondary,
            )
        };
        let note = fit_text(ui, note, &TextStyle::new(13.), inner.width());
        ui.painter().text(vec2(inner.min.x, y + 46.), &note, color);
        if home.options {
            let options_h = if roomy { 138. } else { 114. };
            let opts = Rect::from_min_size(
                vec2(inner.min.x, inner.max.y - options_h),
                vec2(inner.width(), options_h),
            );
            if opts.min.y > y + 77. {
                let mid = (opts.min.y + y + 60.) * 0.5;
                ui.painter().line(
                    vec2(inner.min.x, mid),
                    vec2(inner.max.x, mid),
                    1.,
                    fg.fade(0.12),
                );
            }
            ui.in_rect("first-options", opts, |ui| {
                ui.surface = surface;
                ui.spacing = if roomy { 12. } else { 5. };
                ui.styled_text(
                    tr("Параметры подключения", "Connection settings"),
                    TextStyle::new(if roomy { 17. } else { 15. }).weight(Weight::Semibold),
                    fg,
                );
                let mut engine = app.state.connection.engine.index();
                let mut mode = app.state.connection.mode.index();
                let a = crate::settings::labeled_segmented_inline(
                    ui,
                    tr("Движок", "Engine"),
                    &mut engine,
                    &Engine::LABELS,
                    252.,
                );
                let b = crate::settings::labeled_segmented_inline(
                    ui,
                    tr("Режим", "Mode"),
                    &mut mode,
                    &ConnectionMode::localized_labels(),
                    350.,
                );
                if a || b {
                    app.state.connection.engine = Engine::from_index(engine);
                    app.state.connection.mode = ConnectionMode::from_index(mode);
                    app.save();
                    ui.ctx.request_relayout();
                }
            });
        }
    });
    let k = motion::reveal(ui.ctx, "first-panel");
    motion::with_fade(ui, k, |ui| {
        let hero = hero.translate(vec2(0., motion::rise(k)));
        connection_panel(ui, hero, hero, app)
    });
}

fn quick_add(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    let btn_w = if width < 420. { 120. } else { 146. };
    let field_w = (width - btn_w - 10.0).max(110.0);
    ui.horizontal(|ui| {
        ui.spacing = 10.;
        let url_resp = ui.add(
            TextEdit::new(&mut app.quick_link)
                .password()
                .hint("https://example.com/subscribe")
                .icon(Icon::Link)
                .width(field_w),
        );
        ui.ctx
            .access_label(url_resp.id, tr("Ссылка на VPN", "VPN link"));
        if url_resp.changed() {
            app.quick_error = false;
        }
        let add = ui.add(
            GlassButton::new(tr("Добавить", "Add"))
                .icon(Icon::Check)
                .prominent()
                .width(btn_w),
        );
        if add.clicked()
            || (url_resp.focused && ui.ctx.input.take_key(rust_glass::input::Key::Enter))
        {
            let url = app.quick_link.trim().to_string();
            if url.is_empty() {
                app.quick_error = true;
            } else {
                app.editor = Editor {
                    url,
                    ..Default::default()
                };
                if app.commit_editor(ui.ctx) {
                    app.quick_link.clear();
                    app.quick_error = false;
                    ui.ctx.set_focus(None);
                    motion::reset(ui.ctx);
                } else {
                    app.quick_error = true;
                }
            }
            ui.ctx.request_relayout();
        }
    });
}

fn field_label(ui: &mut Ui, text: &str, note: &str) {
    let w = ui.available_width();
    let l = ui.layout_text(text, &TextStyle::new(13.0).weight(Weight::Semibold));
    let note_l = ui.layout_text(note, &TextStyle::new(12.0));
    let r = ui.allocate(vec2(w, l.size.y));
    let c = ui.surface.secondary_color();
    let mut p = ui.painter();
    p.text(vec2(r.min.x + 2.0, r.min.y), &l, c);
    p.text(
        vec2(
            r.max.x - note_l.size.x - 2.0,
            r.min.y + (l.size.y - note_l.size.y) * 0.5,
        ),
        &note_l,
        c.fade(0.72),
    );
}

/// Parsed meaning of the link field, used for validation and sharing.
enum LinkPreview {
    /// A Mecta or Incy crypt1 envelope with its decoded destination.
    Wrapped {
        url: String,
        name: String,
        host: String,
    },
    /// A plain HTTP(S) subscription URL that can be encoded for sharing.
    Direct { url: String },
    /// A recognised envelope prefix with an invalid or damaged payload.
    Invalid(&'static str),
}

impl LinkPreview {
    fn target(&self) -> Option<(&str, &str)> {
        match self {
            Self::Wrapped { url, name, .. } => Some((url, name)),
            Self::Direct { url } => Some((url, "")),
            Self::Invalid(_) => None,
        }
    }
}

fn link_preview(input: &str) -> Option<LinkPreview> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    match links::decode(input) {
        Err(err) => Some(LinkPreview::Invalid(err)),
        Ok(Some(link)) => {
            let host = links::host(&link.url).unwrap_or("").to_string();
            Some(LinkPreview::Wrapped {
                url: link.url,
                name: link.name,
                host,
            })
        }
        Ok(None) => links::host(input).map(|_| LinkPreview::Direct {
            url: input.to_string(),
        }),
    }
}

/// Bottom sheet for adding or editing a subscription. Called every frame.
pub fn editor_sheet(ctx: &mut Context, open: &mut bool, editor: &mut Editor) -> EditorOutcome {
    let interactive = *open;
    let is_edit = editor.target.is_some();
    let mut outcome = EditorOutcome::None;
    let height: f32 = if matches!(
        link_preview(&editor.url),
        Some(LinkPreview::Wrapped { .. } | LinkPreview::Direct { .. })
    ) {
        532.0
    } else {
        428.0
    };
    let height = height.min((ctx.screen.height() - 28.0).max(280.0));
    sheet(
        ctx,
        Id::new("subscription-editor"),
        open,
        526.0,
        height,
        |ui| {
            ui.spacing = 8.0;
            let dark = ui.surface.darkness() > 0.5;
            let text_color = ui.surface.text_color();
            let secondary = ui.surface.secondary_color();
            ui.styled_text(
                if is_edit {
                    tr("Изменить подписку", "Edit subscription")
                } else {
                    tr("Новая подписка", "New subscription")
                },
                TextStyle::new(22.0).weight(Weight::Bold),
                text_color,
            );
            ui.styled_text(
            if is_edit {
                tr(
                    "Обновите название или ссылку — изменения применятся сразу.",
                    "Update the name or link — changes apply immediately.",
                )
            } else {
                tr(
                    "Вставьте ссылку на подписку, Mecta или Incy, либо текст конфигурации. Название можно придумать своё.",
                    "Paste a subscription link, a Mecta or Incy link, or configuration text. You can make up your own name.",
                )
            },
            TextStyle::new(13.5),
            secondary,
        );
            ui.space(8.0);
            field_label(ui, tr("Название", "Name"), tr("необязательно", "optional"));
            let w = ui.available_width();
            let name = ui.add(
                TextEdit::new(&mut editor.name)
                    .width(w)
                    .hint(tr("Например, «Домашняя»", "For example, “Home”")),
            );
            ui.ctx
                .access_label(name.id, tr("Название подписки", "Subscription name"));
            ui.space(4.0);
            field_label(
                ui,
                tr("Ссылка или конфигурация", "Link or configuration"),
                tr("обязательно", "required"),
            );
            let url_resp = ui.horizontal(|ui| {
                ui.spacing = 8.0;
                let field = TextEdit::new(&mut editor.url)
                    .width(w - 44.0)
                    .hint("https://example.com/subscribe")
                    .icon(Icon::Link);
                let r = ui.add(if editor.reveal {
                    field
                } else {
                    field.password()
                });
                ui.ctx
                    .access_label(r.id, tr("Ссылка или конфигурация", "Link or configuration"));
                let label = if editor.reveal {
                    tr("Скрыть ссылку", "Hide link")
                } else {
                    tr("Показать ссылку", "Show link")
                };
                let reveal = ui
                    .add(GlassButton::icon_only(Icon::Eye))
                    .on_hover_text(ui, label);
                ui.ctx.access_label(reveal.id, label);
                if reveal.clicked() && interactive {
                    editor.reveal = !editor.reveal;
                    ui.ctx.request_relayout();
                }
                r
            });
            if url_resp.changed() {
                editor.show_error = false;
            }
            let preview = link_preview(&editor.url);
            let danger = if dark {
                Color::hex(0xFF6B60)
            } else {
                Color::hex(0xD70015)
            };
            if editor.show_error && editor.url.trim().is_empty() {
                ui.space(2.0);
                ui.styled_text(
                    tr(
                        "Укажите ссылку или конфигурацию, чтобы сохранить подписку.",
                        "Enter a link or configuration to save the subscription.",
                    ),
                    TextStyle::new(13.0).weight(Weight::Medium),
                    danger,
                );
            } else if let Some(LinkPreview::Invalid(err)) = &preview {
                ui.space(2.0);
                ui.styled_text(err, TextStyle::new(13.0).weight(Weight::Medium), danger);
            } else {
                ui.space(2.0);
                ui.styled_text(
                    tr(
                        "Если название оставить пустым, оно возьмётся из адреса или ссылки Mecta / Incy.",
                        "If the name is left empty, it will be taken from the address or Mecta / Incy link.",
                    ),
                    TextStyle::new(12.5),
                    secondary.fade(0.85),
                );
            }
            if let Some(LinkPreview::Wrapped { name, host, .. }) = &preview {
                ui.space(2.0);
                let summary = if name.is_empty() {
                    if i18n::is_english() {
                        format!("Decoded link: {host}")
                    } else {
                        format!("Ссылка распознана: {host}")
                    }
                } else if i18n::is_english() {
                    format!("Decoded link: {} · {host}", short(name, 28))
                } else {
                    format!("Ссылка распознана: {} · {host}", short(name, 28))
                };
                ui.styled_text(&summary, TextStyle::new(12.5), secondary.fade(0.9));
            }
            if let Some((target, embedded)) = preview.as_ref().and_then(LinkPreview::target) {
                ui.space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing = 8.0;
                    for (scheme, label, notice) in [
                        (
                            Scheme::Mecta,
                            tr("Скопировать Mecta", "Copy Mecta"),
                            tr("Ссылка Mecta скопирована", "Mecta link copied"),
                        ),
                        (
                            Scheme::Incy,
                            tr("Скопировать Incy", "Copy Incy"),
                            tr("Ссылка Incy скопирована", "Incy link copied"),
                        ),
                    ] {
                        if ui
                            .add(GlassButton::new(label).icon(Icon::Copy).small())
                            .clicked()
                            && interactive
                        {
                            let draft = editor.name.trim();
                            let name = if draft.is_empty() { embedded } else { draft };
                            match links::encode(target, name, scheme) {
                                Ok(link) => {
                                    ui.ctx.copy_text(link);
                                    ui.ctx.notify(Some(Icon::Check), notice);
                                }
                                Err(err) => {
                                    ui.ctx.notify(Some(Icon::Warning), err);
                                }
                            }
                        }
                    }
                });
            }

            // Footer pinned to the bottom edge of the sheet.
            let footer = Rect::from_min_size(
                vec2(ui.max_rect.min.x, ui.max_rect.max.y - 38.0),
                vec2(ui.max_rect.width(), 38.0),
            );
            ui.in_rect("editor-footer", footer, |ui| {
                ui.horizontal_right(|ui| {
                    ui.spacing = 10.0;
                    if ui
                        .add(GlassButton::new(tr("Отмена", "Cancel")).width(114.0))
                        .clicked()
                        && interactive
                    {
                        outcome = EditorOutcome::Cancel;
                    }
                    let label = if is_edit {
                        tr("Сохранить", "Save")
                    } else {
                        tr("Добавить", "Add")
                    };
                    if ui
                        .add(GlassButton::new(label).prominent().width(158.0))
                        .clicked()
                        && interactive
                    {
                        if editor.url.trim().is_empty() {
                            editor.show_error = true;
                            ui.ctx.request_relayout();
                        } else if let Some(LinkPreview::Invalid(err)) = &preview {
                            ui.ctx.notify(Some(Icon::Warning), *err);
                            ui.ctx.request_relayout();
                        } else {
                            outcome = EditorOutcome::Save;
                        }
                    }
                });
            });
        },
    );
    if outcome != EditorOutcome::None {
        *open = false;
    }
    outcome
}

#[test]
fn threaded_picker_matches_standard_and_rejects_stale_profiles() {
    use crate::{diagnostics::search::Index, state::Server};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    let mut subs = vec![Subscription {
        id: 1,
        name: "Group".into(),
        url: String::new(),
        servers: Arc::new(
            (0..1024)
                .map(|id| Server {
                    id,
                    name: format!("🇫🇷 Париж {}", id % 37),
                    host: format!("Example-{id}.test"),
                    ..Default::default()
                })
                .collect(),
        ),
        favorites: [2, 10, 78].into(),
        selected_server: None,
        size: TileSize::Small,
    }];
    let mut index = Index::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while index.group(0, &subs[0].servers).is_none() {
        index.sync(&subs);
        assert!(Instant::now() < deadline && !index.failed());
        std::thread::yield_now();
    }
    let timings = crate::latency::Timings::default();
    for query in ["", "GROUP", "пАрИЖ 2", "VLESS", "eXaMple-19", "missing"] {
        for order in 0..3 {
            let mut picker = Picker {
                query: query.into(),
                options: (order, true, false),
                ..Default::default()
            };
            picker.rebuild(&subs, order, &timings, None);
            let expected = picker.rows.clone();
            picker.rebuild(&subs, order, &timings, Some(&index));
            assert_eq!(picker.rows, expected);
        }
    }
    Arc::make_mut(&mut subs[0].servers).truncate(1);
    assert!(index.group(0, &subs[0].servers).is_none());
    index.sync(&subs);
    assert!(index.group(0, &subs[0].servers).is_none());
}

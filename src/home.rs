//! Home tab: connection switch, subscription list and the add/edit sheet.

use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

use crate::background::BackgroundInk;
use crate::blocks;
use crate::config;
use crate::state::{ConnectionMode, Engine, Subscription, TileSize};
use crate::widgets::{
    GlassButton, TILE_HEIGHT, TileAction, fit_text, server_row, subscription_tile,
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

/// Draws the Home page inside the page region.
pub fn page(ui: &mut Ui, app: &mut Mecta) {
    let ink = app.bg_ink();
    ScrollArea::new()
        .id("home-scroll")
        .insets(28.0, 136.0)
        .fade(14.0, 26.0)
        .show(ui, |ui| {
            ui.with_max_width(900.0, |ui| {
                ui.spacing = 18.0;
                header(ui, app, ink);
                hero(ui, app);
                connection_card(ui, app);
                subscriptions(ui, app, ink);
                ui.space(0.0);
                ui.styled_text(
                    "Все изменения сохраняются автоматически",
                    TextStyle::new(12.5).align(TextAlign::Center),
                    ink.secondary.fade(0.8),
                );
            });
        });
}

/// Large page title with the primary action at the right.
fn header(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 62.0));
    let text_color = ink.primary;
    let secondary = ink.secondary;

    let title = ui.layout_text("Главная", &TextStyle::new(34.0).weight(Weight::Bold));
    let subtitle = ui.layout_text("Подписки и подключение", &TextStyle::new(14.5));
    let total = title.size.y + 1.0 + subtitle.size.y;
    let top = rect.center().y - total * 0.5;
    {
        let mut p = ui.painter();
        p.text(vec2(rect.min.x, top), &title, text_color);
        p.text(vec2(rect.min.x + 1.0, top + title.size.y + 1.0), &subtitle, secondary.fade(0.92));
    }

    let bw = 226.0;
    let bh = 52.0;
    let area = Rect::from_min_size(
        vec2(rect.max.x - bw, rect.center().y - bh * 0.5),
        vec2(bw, bh),
    );
    ui.in_rect("header-add", area, |ui| {
        ui.align = Align::End;
        let resp = ui
            .add(
                GlassButton::new("Добавить подписку")
                    .icon(Icon::Plus)
                    .prominent()
                    .large()
                    .width(bw),
            )
            .on_hover_text(ui, "Новая подписка  ·  Ctrl+N");
        if resp.clicked() {
            app.open_add();
        }
    });
}

/// Glass card with the connection state and the big switch.
fn hero(ui: &mut Ui, app: &mut Mecta) {
    let accent = ui.ctx.theme.accent;
    ui.glass_panel(Material::THICK, |ui| {
        let width = ui.available_width();
        let rect = ui.allocate(vec2(width, 86.0));
        let has_any = !app.state.subscriptions.is_empty();
        let active_sub = app.state.active_subscription();
        let active_id = active_sub.map(|s| s.id);
        let active_name = active_sub.map(|s| s.name.clone());
        let server_name = active_sub
            .and_then(|s| s.selected_server_name())
            .map(str::to_string);
        let has_server = server_name.is_some();
        let fetching_active = active_id.is_some_and(|id| app.fetching.contains_key(&id));
        let fetch_error_active = active_id.is_some_and(|id| app.fetch_errors.contains_key(&id));
        let enabled = app.state.enabled;
        let on = enabled && has_any && has_server;
        let connected = app.runner.is_connected();
        let connecting = app.runner.is_connecting();
        let waiting = app.runner.waiting_for_auth();
        let last_error = app.runner.last_error().map(str::to_string);
        let engine = app.state.connection.engine;
        let mode = app.state.connection.mode;

        let dark = ui.surface.darkness() > 0.5;
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();

        // Icon disc: green with a glow while the connection is on, accent
        // colored when it is ready to turn on, and quiet when empty.
        let disc = 62.0;
        let bubble = Rect::from_center_size(
            vec2(rect.min.x + disc * 0.5, rect.center().y),
            Vec2::splat(disc),
        );
        let mut p = ui.painter();
        if !has_any {
            let fill = if dark { Color::white(0.10) } else { Color::black(0.07) };
            p.fill(bubble, Corner::Capsule, fill);
            p.stroke(bubble, Corner::Capsule, 1.0, if dark { Color::white(0.14) } else { Color::black(0.07) });
            p.icon(bubble.center(), 30.0, Icon::Flash, secondary.fade(0.8));
        } else if on {
            p.shadow(bubble.translate(vec2(0.0, 5.0)), Corner::Capsule, 15.0, Color::hex(0x22C55E).alpha(0.5));
            p.gradient(bubble, Corner::Capsule, Color::hex(0x5BE584), Color::hex(0x16A34A), vec2(0.3, 1.0));
            p.stroke(bubble, Corner::Capsule, 1.0, Color::white(0.32));
            p.icon(bubble.center(), 30.0, Icon::Flash, Color::WHITE);
        } else {
            p.shadow(bubble.translate(vec2(0.0, 5.0)), Corner::Capsule, 14.0, accent.alpha(0.32));
            p.gradient(
                bubble,
                Corner::Capsule,
                accent.lerp(Color::WHITE, 0.24),
                accent.lerp(Color::BLACK, 0.08),
                vec2(0.3, 1.0),
            );
            p.stroke(bubble, Corner::Capsule, 1.0, Color::white(0.28));
            p.icon(bubble.center(), 30.0, Icon::Flash, Color::WHITE);
        }
        drop(p);

        // Status text.
        let (status, subtitle) = if !has_any {
            (
                "Нет подписки",
                "Добавьте подписку, чтобы включить подключение".to_string(),
            )
        } else if enabled {
            if connected {
                (
                    "Подключено",
                    format!(
                        "«{}» · {} · {}",
                        short(active_name.as_deref().unwrap_or_default(), 22),
                        engine.label(),
                        mode.label()
                    ),
                )
            } else if waiting {
                (
                    "Ожидание прав",
                    "Подтвердите запрос администратора в системном окне".to_string(),
                )
            } else if connecting {
                ("Подключение…", format!("{} · {}", engine.label(), mode.label()))
            } else if !has_server {
                (
                    "Нет сервера",
                    if fetching_active {
                        "Подписка загружается — подождите".to_string()
                    } else if fetch_error_active {
                        "Не удалось загрузить серверы подписки".to_string()
                    } else {
                        "Обновите подписку и выберите сервер".to_string()
                    },
                )
            } else {
                ("Подключение…", format!("{} · {}", engine.label(), mode.label()))
            }
        } else if let Some(err) = &last_error {
            ("Ошибка подключения", short(err, 90))
        } else {
            (
                "Отключено",
                format!(
                    "Активная подписка — «{}»",
                    short(active_name.as_deref().unwrap_or_default(), 26)
                ),
            )
        };
        let text_x = rect.min.x + disc + 18.0;
        let scale = 1.35;
        let toggle_w = 60.0 * scale;
        let max_text = (rect.max.x - toggle_w - 24.0 - text_x).max(80.0);
        let eyebrow = ui.layout_text("СОЕДИНЕНИЕ", &TextStyle::new(11.0).weight(Weight::Semibold));
        let title = ui.layout_text(status, &TextStyle::new(23.0).weight(Weight::Bold));
        let subtitle_l = fit_text(ui, &subtitle, &TextStyle::new(13.5), max_text);
        let gap1 = 3.0;
        let gap2 = 4.0;
        let total = eyebrow.size.y + gap1 + title.size.y + gap2 + subtitle_l.size.y;
        let top = rect.center().y - total * 0.5;
        {
            let mut p = ui.painter();
            p.text(vec2(text_x, top), &eyebrow, secondary.fade(0.82));
            p.text(vec2(text_x, top + eyebrow.size.y + gap1), &title, text_color);
            p.text(
                vec2(text_x, top + eyebrow.size.y + gap1 + title.size.y + gap2),
                &subtitle_l,
                secondary,
            );
        }

        // The switch itself, drawn above the panel content.
        let tsize = vec2(toggle_w, 27.0 * scale + 4.0);
        let trect = Rect::from_center_size(
            vec2(rect.max.x - tsize.x * 0.5, rect.center().y),
            tsize,
        );
        let mut want = on;
        let resp = ui.in_rect("hero-toggle", trect, |ui| {
            let r = ui.add(Toggle::new(&mut want).tint(Color::GREEN).scale(scale));
            ui.ctx.access_label(r.id, "Подключение");
            r
        });
        if resp.changed() {
            if want {
                if !has_any {
                    ui.ctx.toast(Some(Icon::Warning), "Сначала добавьте подписку");
                } else if !has_server {
                    let message = if fetching_active {
                        "Подписка ещё загружается — подождите"
                    } else if fetch_error_active {
                        "Не удалось загрузить серверы — обновите подписку"
                    } else {
                        "В подписке нет серверов — обновите её"
                    };
                    ui.ctx.toast(Some(Icon::Warning), message);
                } else {
                    // A failed attempt is forgotten, so the same settings can
                    // be tried again right away.
                    app.runner.clear_error();
                    app.state.enabled = true;
                    app.state.save();
                    let label = server_name.as_deref().unwrap_or_default();
                    ui.ctx.toast(
                        Some(Icon::Check),
                        format!("Подключение включено · {}", short(label, 26)),
                    );
                    ui.ctx.request_relayout();
                }
            } else {
                app.runner.clear_error();
                app.state.enabled = false;
                app.state.save();
                ui.ctx.toast(None, "Подключение выключено");
                ui.ctx.request_relayout();
            }
        }
    });
}

/// Glass card with the connection mode, engine and server choice.
fn connection_card(ui: &mut Ui, app: &mut Mecta) {
    let mut prefs = app.state.connection.clone();
    let before = prefs.clone();
    ui.glass_panel(Material::THICK, |ui| {
        ui.spacing = 8.0;
        let width = ui.available_width();
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();

        // Card title with a short explanation at the right.
        let title = ui.layout_text("Подключение", &TextStyle::new(18.0).weight(Weight::Semibold));
        let note = ui.layout_text("Режим, движок и сервер", &TextStyle::new(12.5));
        let head = ui.allocate(vec2(width, title.size.y.max(note.size.y)));
        {
            let mut p = ui.painter();
            p.text(
                vec2(head.min.x, head.center().y - title.size.y * 0.5),
                &title,
                text_color,
            );
            if head.width() > title.size.x + note.size.x + 40.0 {
                p.text(
                    vec2(head.max.x - note.size.x, head.center().y - note.size.y * 0.5),
                    &note,
                    secondary.fade(0.82),
                );
            }
        }

        let mut mode = prefs.mode.index();
        if connection_segmented_row(
            ui,
            "Режим",
            Icon::Wifi,
            Color::hex(0x0A84FF),
            &mut mode,
            &ConnectionMode::LABELS,
            372.0,
        ) {
            prefs.mode = ConnectionMode::from_index(mode);
        }
        ui.separator();

        let mut engine = prefs.engine.index();
        if connection_segmented_row(
            ui,
            "Движок",
            Icon::Layers,
            Color::hex(0x7C3AED),
            &mut engine,
            &Engine::LABELS,
            214.0,
        ) {
            prefs.engine = Engine::from_index(engine);
        }
        ui.separator();

        // Selected server with a button that opens the picker sheet.
        let active_sub = app.state.active_subscription();
        let selected = active_sub.map(|sub| {
            (
                sub.selected_server().map(|server| {
                    (
                        server.name.clone(),
                        format!("{} · {}", server.kind.label(), server.address()),
                    )
                }),
                sub.name.clone(),
            )
        });
        let row = ui.allocate(vec2(width, 48.0));
        let button_w = 158.0;
        let max_text = (row.width() - button_w - 14.0).max(80.0);
        let (line1, line2) = match &selected {
            Some((Some((name, info)), sub_name)) => (
                name.clone(),
                format!("{info} · «{}»", short(sub_name, 24)),
            ),
            Some((None, sub_name)) => (
                "Сервер не выбран".to_string(),
                format!("В подписке «{}» пока нет серверов", short(sub_name, 24)),
            ),
            None => (
                "Сервер не выбран".to_string(),
                "Сначала добавьте подписку".to_string(),
            ),
        };
        let line1_l = fit_text(
            ui,
            &line1,
            &TextStyle::new(14.0).weight(Weight::Semibold),
            max_text,
        );
        let line2_l = fit_text(ui, &line2, &TextStyle::new(12.0), max_text);
        {
            let mut p = ui.painter();
            p.text(
                vec2(row.min.x + 2.0, row.center().y - line1_l.size.y - 1.0),
                &line1_l,
                text_color,
            );
            p.text(
                vec2(row.min.x + 2.0, row.center().y + 2.0),
                &line2_l,
                secondary,
            );
        }
        let button_rect = Rect::from_min_size(
            vec2(row.max.x - button_w, row.center().y - 18.0),
            vec2(button_w, 36.0),
        );
        let picked = ui.in_rect("server-picker-button", button_rect, |ui| {
            ui.horizontal_right(|ui| {
                ui.add(
                    GlassButton::new("Выбрать сервер")
                        .icon(Icon::ChevronsUpDown)
                        .small()
                        .width(button_w),
                )
            })
            .clicked()
        });
        if picked {
            app.server_sheet_open = true;
            ui.ctx.request_relayout();
        }

        // What the chosen mode exposes, plus live status and errors.
        ui.styled_text(
            &config::proxy_hint(&prefs),
            TextStyle::new(12.5),
            secondary.fade(0.9),
        );
        let danger = if ui.surface.darkness() > 0.5 {
            Color::hex(0xFF6B60)
        } else {
            Color::hex(0xD70015)
        };
        if let Some(err) = app.runner.last_error() {
            ui.styled_text(
                &format!("Не удалось подключиться: {err}"),
                TextStyle::new(12.5).weight(Weight::Medium),
                danger,
            );
        } else if app.runner.waiting_for_auth() {
            ui.styled_text(
                "Ожидание подтверждения прав администратора в системном окне…",
                TextStyle::new(12.5).weight(Weight::Medium),
                secondary,
            );
        } else if app.runner.is_connecting() {
            ui.styled_text(
                "Движок запускается…",
                TextStyle::new(12.5).weight(Weight::Medium),
                secondary,
            );
        }
    });
    if prefs != before {
        app.state.connection = prefs;
        app.state.save();
        ui.ctx.request_relayout();
    }
}

/// Settings-style row with a colored icon and a segmented control at the right.
fn connection_segmented_row(
    ui: &mut Ui,
    title: &str,
    icon: Icon,
    icon_color: Color,
    selected: &mut usize,
    labels: &[&str],
    width: f32,
) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 38.0));
    let style = TextStyle::new(ui.ctx.theme.body_size);
    let l = ui.layout_text(title, &style);
    let c = ui.surface.text_color();
    {
        let mut p = ui.painter();
        let b = Rect::from_center_size(vec2(r.min.x + 14.0, r.center().y), Vec2::splat(28.0));
        p.gradient(b, 8.0, icon_color.lerp(Color::WHITE, 0.14), icon_color, vec2(0.0, 1.0));
        p.icon(b.center(), 17.0, icon, Color::WHITE);
        p.text(vec2(r.min.x + 40.0, r.center().y - l.size.y * 0.5), &l, c);
    }
    let id = ui.next_id();
    if let Some(n) = ui.access(id, Role::Label, r) {
        n.label(title);
    }
    let room = (w - 40.0 - l.size.x - 16.0).max(160.0);
    let ctl_w = width.min(room);
    let ctl = Rect::from_min_size(vec2(r.max.x - ctl_w, r.center().y - 17.0), vec2(ctl_w, 34.0));
    let resp = ui.in_rect(id.with("control"), ctl, |ui| {
        ui.add(Segmented::new(selected, labels).width(ctl_w))
    });
    resp.changed()
}

/// What the user did in the server picker sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerSheetAction {
    /// Make `sub_id` active and use `server_id` from it.
    Pick { sub_id: u64, server_id: u64 },
    /// Download the servers of a subscription again.
    Refresh(u64),
    /// Close the sheet.
    Close,
}

/// Bottom sheet listing every server grouped by subscription. Called every
/// frame so it can animate out. Returns the chosen action, if any.
pub fn server_sheet(
    ctx: &mut Context,
    open: &mut bool,
    app: &Mecta,
) -> Option<ServerSheetAction> {
    let interactive = *open;
    let mut action = None;
    let height = (ctx.screen.height() - 56.0).clamp(300.0, 540.0);
    let width = (ctx.screen.width() - 48.0).clamp(300.0, 600.0);
    sheet(ctx, Id::new("server-picker"), open, width, height, |ui| {
        ui.spacing = 6.0;
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let danger = if ui.surface.darkness() > 0.5 {
            Color::hex(0xFF6B60)
        } else {
            Color::hex(0xD70015)
        };

        let title = ui.layout_text("Выберите сервер", &TextStyle::new(22.0).weight(Weight::Bold));
        let head = ui.allocate(vec2(ui.available_width(), title.size.y));
        ui.painter().text(head.min, &title, text_color);

        let active = app.state.active_subscription();
        let subtitle = match active {
            Some(sub) => format!(
                "Сейчас активна «{}». Сервер из другой подписки сделает её активной.",
                short(&sub.name, 28)
            ),
            None => "Добавьте подписку, чтобы выбирать серверы.".to_string(),
        };
        ui.styled_text(&subtitle, TextStyle::new(12.5), secondary);
        ui.space(2.0);

        let footer_h = 46.0;
        let body_h = (ui.available_height() - footer_h).max(90.0);
        ScrollArea::new()
            .id("server-sheet-scroll")
            .height(body_h)
            .fade(10.0, 16.0)
            .show(ui, |ui| {
                ui.spacing = 5.0;
                if app.state.subscriptions.is_empty() {
                    ui.space(8.0);
                    ui.styled_text(
                        "Подписок пока нет. Добавьте подписку на главной странице.",
                        TextStyle::new(13.5),
                        secondary,
                    );
                    return;
                }
                for sub in &app.state.subscriptions {
                    let is_active = app.state.active == Some(sub.id);
                    let loading = app.fetching.contains_key(&sub.id);
                    let error = app.fetch_errors.get(&sub.id);
                    let width = ui.available_width();
                    let group = ui.allocate(vec2(width, 40.0));
                    let btn_w = 120.0;
                    let text_max = (group.width() - btn_w - 12.0).max(70.0);
                    let name = fit_text(
                        ui,
                        &sub.name,
                        &TextStyle::new(15.0).weight(Weight::Semibold),
                        text_max,
                    );
                    let (status, status_color) = if loading {
                        (
                            format!("Загрузка… · серверов: {}", sub.servers.len()),
                            ui.ctx.theme.accent,
                        )
                    } else if let Some(err) = error {
                        (format!("Ошибка: {err}"), danger)
                    } else if sub.servers.is_empty() {
                        ("Серверов нет — нажмите «Обновить»".to_string(), secondary.fade(0.85))
                    } else if is_active {
                        (
                            format!("Серверов: {} · активная подписка", sub.servers.len()),
                            secondary,
                        )
                    } else {
                        (format!("Серверов: {}", sub.servers.len()), secondary)
                    };
                    let status_l = fit_text(ui, &status, &TextStyle::new(11.5), text_max);
                    {
                        let mut p = ui.painter();
                        p.text(vec2(group.min.x + 2.0, group.min.y + 2.0), &name, text_color);
                        p.text(
                            vec2(group.min.x + 2.0, group.min.y + 20.0),
                            &status_l,
                            status_color,
                        );
                    }
                    let button_rect = Rect::from_min_size(
                        vec2(group.max.x - btn_w, group.center().y - 15.0),
                        vec2(btn_w, 30.0),
                    );
                    let refresh = ui.in_rect(
                        ("server-group-refresh", sub.id),
                        button_rect,
                        |ui| {
                            ui.horizontal_right(|ui| {
                                ui.add(
                                    GlassButton::new("Обновить")
                                        .icon(Icon::Download)
                                        .small()
                                        .width(btn_w),
                                )
                            })
                        },
                    );
                    ui.ctx.access_label(
                        refresh.id,
                        format!("Обновить «{}»", sub.name),
                    );
                    if refresh.clicked() && interactive && !loading {
                        action = Some(ServerSheetAction::Refresh(sub.id));
                    }

                    if sub.servers.is_empty() {
                        ui.space(2.0);
                        continue;
                    }
                    for server in &sub.servers {
                        let selected = is_active
                            && sub.selected_server().map(|s| s.id) == Some(server.id);
                        if server_row(ui, (sub.id, server.id), server, selected)
                            && interactive
                        {
                            action = Some(ServerSheetAction::Pick {
                                sub_id: sub.id,
                                server_id: server.id,
                            });
                        }
                    }
                    ui.space(6.0);
                }
            });

        let footer = Rect::from_min_size(
            vec2(ui.max_rect.min.x, ui.max_rect.max.y - 38.0),
            vec2(ui.max_rect.width(), 38.0),
        );
        ui.in_rect("server-sheet-footer", footer, |ui| {
            ui.horizontal_right(|ui| {
                if ui.add(GlassButton::new("Закрыть").width(122.0)).clicked() && interactive {
                    action = Some(ServerSheetAction::Close);
                }
            });
        });
    });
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
    let fill = if ink.on_light { Color::black(0.07) } else { Color::white(0.12) };

    let title = ui.layout_text("Подписки", &TextStyle::new(18.0).weight(Weight::Semibold));
    let count_text = count.to_string();
    let count_l = ui.layout_text(&count_text, &TextStyle::new(12.0).weight(Weight::Semibold));
    let pill = Rect::from_center_size(
        vec2(rect.min.x + title.size.x + 10.0 + (count_l.size.x + 16.0) * 0.5, rect.center().y),
        vec2(count_l.size.x + 16.0, 21.0),
    );
    let hint = "Нажмите — активировать · Зажмите — изменить размер";
    let hint_l = ui.layout_text(hint, &TextStyle::new(12.5));
    let mut p = ui.painter();
    p.text(vec2(rect.min.x, rect.center().y - title.size.y * 0.5), &title, text_color);
    p.fill(pill, Corner::Capsule, fill);
    p.text_centered(pill, &count_l, secondary, 1.0);
    if rect.max.x - (pill.max.x + 18.0) > hint_l.size.x {
        p.text(
            vec2(rect.max.x - hint_l.size.x, rect.center().y - hint_l.size.y * 0.5),
            &hint_l,
            secondary.fade(0.82),
        );
    }
}

/// Subscription blocks in a bento grid, or a friendly empty state.
fn subscriptions(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let subs: Vec<Subscription> = app.state.subscriptions.clone();
    // A subscription that disappeared also leaves the resize mode.
    if let Some(id) = app.resize_id
        && !subs.iter().any(|s| s.id == id)
    {
        app.resize_id = None;
    }
    section_header(ui, subs.len(), ink);
    if subs.is_empty() {
        ui.glass_panel(Material::THICK, |ui| empty_state(ui, app));
        return;
    }
    let active = app.state.active;
    let enabled = app.state.enabled;
    let cells: Vec<blocks::Cell> = subs
        .iter()
        .map(|sub| match sub.size {
            TileSize::Small => blocks::Cell::new(1, TILE_HEIGHT),
            TileSize::Wide => blocks::Cell::new(2, TILE_HEIGHT),
            TileSize::Large => blocks::Cell::new(2, TILE_HEIGHT * 2.0 + blocks::GAP),
        })
        .collect();
    blocks::bento(ui, &cells, |ui, index, rect| {
        let sub = &subs[index];
        let is_active = active == Some(sub.id);
        let loading = app.fetching.contains_key(&sub.id);
        let error = app.fetch_errors.get(&sub.id).map(String::as_str);
        let resizing = app.resize_id == Some(sub.id);
        match subscription_tile(
            ui,
            sub,
            rect,
            is_active,
            is_active && enabled,
            loading,
            error,
            resizing,
        ) {
            TileAction::Select if !is_active => {
                app.resize_id = None;
                app.state.active = Some(sub.id);
                app.state.save();
                let text = if app.state.enabled {
                    format!("Трафик переключён на «{}»", short(&sub.name, 24))
                } else {
                    format!("Активная подписка — «{}»", short(&sub.name, 24))
                };
                ui.ctx.toast(Some(Icon::Check), text);
                ui.ctx.request_relayout();
            }
            TileAction::Refresh => app.start_fetch(ui.ctx, sub.id),
            TileAction::Edit => app.open_edit(sub),
            TileAction::Delete => app.request_delete(sub.id),
            TileAction::LongPress => {
                if app.resize_id != Some(sub.id) {
                    app.resize_id = Some(sub.id);
                    ui.ctx.request_relayout();
                }
            }
            TileAction::Resize(size) => {
                app.resize_id = None;
                if let Some(entry) = app.state.subscriptions.iter_mut().find(|s| s.id == sub.id)
                    && entry.size != size
                {
                    entry.size = size;
                    app.state.save();
                    let phrase = match size {
                        TileSize::Small => "обычный размер",
                        TileSize::Wide => "широкий блок",
                        TileSize::Large => "большой блок",
                    };
                    ui.ctx.toast(
                        Some(Icon::Check),
                        format!("«{}» — {}", short(&sub.name, 22), phrase),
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
    });
}

/// Empty subscriptions card with a call to action.
fn empty_state(ui: &mut Ui, app: &mut Mecta) {
    ui.align = Align::Center;
    ui.space(10.0);
    let dark = ui.surface.darkness() > 0.5;
    let secondary = ui.surface.secondary_color();
    let text_color = ui.surface.text_color();
    let disc = ui.allocate(Vec2::splat(78.0));
    {
        let mut p = ui.painter();
        let fill = if dark { Color::white(0.08) } else { Color::black(0.055) };
        p.fill(disc, Corner::Capsule, fill);
        p.stroke(
            disc,
            Corner::Capsule,
            1.0,
            if dark { Color::white(0.14) } else { Color::black(0.07) },
        );
        p.icon(disc.center(), 34.0, Icon::Layers, secondary);
    }
    ui.space(2.0);
    ui.with_max_width(470.0, |ui| {
        ui.align = Align::Center;
        ui.spacing = 7.0;
        ui.styled_text(
            "Пока нет подписок",
            TextStyle::new(18.0).weight(Weight::Semibold),
            text_color,
        );
        ui.styled_text(
            "Добавьте ссылку на подписку или конфигурацию — она появится в списке, а переключатель подключения станет активным.",
            TextStyle::new(14.0).align(TextAlign::Center),
            secondary,
        );
        ui.space(5.0);
        if ui
            .add(GlassButton::new("Добавить подписку").icon(Icon::Plus).prominent())
            .clicked()
        {
            app.open_add();
        }
    });
    ui.space(12.0);
}

/// Small semibold label above a field, with an optional note at the right.
fn field_label(ui: &mut Ui, text: &str, note: &str) {
    let w = ui.available_width();
    let l = ui.layout_text(text, &TextStyle::new(13.0).weight(Weight::Semibold));
    let note_l = ui.layout_text(note, &TextStyle::new(12.0));
    let r = ui.allocate(vec2(w, l.size.y));
    let c = ui.surface.secondary_color();
    let mut p = ui.painter();
    p.text(vec2(r.min.x + 2.0, r.min.y), &l, c);
    p.text(
        vec2(r.max.x - note_l.size.x - 2.0, r.min.y + (l.size.y - note_l.size.y) * 0.5),
        &note_l,
        c.fade(0.72),
    );
}

/// Bottom sheet for adding or editing a subscription. Called every frame.
pub fn editor_sheet(ctx: &mut Context, open: &mut bool, editor: &mut Editor) -> EditorOutcome {
    let interactive = *open;
    let is_edit = editor.target.is_some();
    let mut outcome = EditorOutcome::None;
    sheet(ctx, Id::new("subscription-editor"), open, 500.0, 392.0, |ui| {
        ui.spacing = 8.0;
        let dark = ui.surface.darkness() > 0.5;
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        ui.styled_text(
            if is_edit { "Изменить подписку" } else { "Новая подписка" },
            TextStyle::new(22.0).weight(Weight::Bold),
            text_color,
        );
        ui.styled_text(
            if is_edit {
                "Обновите название или ссылку — изменения применятся сразу."
            } else {
                "Вставьте ссылку на подписку или текст конфигурации. Название можно придумать своё."
            },
            TextStyle::new(13.5),
            secondary,
        );
        ui.space(8.0);
        field_label(ui, "Название", "необязательно");
        ui.add(TextEdit::new(&mut editor.name).hint("Например, «Домашняя»"));
        ui.space(4.0);
        field_label(ui, "Ссылка или конфигурация", "обязательно");
        let url_resp = ui.add(
            TextEdit::new(&mut editor.url)
                .hint("https://example.com/subscribe")
                .icon(Icon::Link),
        );
        if url_resp.changed() {
            editor.show_error = false;
        }
        if editor.show_error && editor.url.trim().is_empty() {
            let danger = if dark { Color::hex(0xFF6B60) } else { Color::hex(0xD70015) };
            ui.space(2.0);
            ui.styled_text(
                "Укажите ссылку или конфигурацию, чтобы сохранить подписку.",
                TextStyle::new(13.0).weight(Weight::Medium),
                danger,
            );
        } else {
            ui.space(2.0);
            ui.styled_text(
                "Если название оставить пустым, оно возьмётся из адреса ссылки.",
                TextStyle::new(12.5),
                secondary.fade(0.85),
            );
        }

        // Footer pinned to the bottom edge of the sheet.
        let footer = Rect::from_min_size(
            vec2(ui.max_rect.min.x, ui.max_rect.max.y - 38.0),
            vec2(ui.max_rect.width(), 38.0),
        );
        ui.in_rect("editor-footer", footer, |ui| {
            ui.horizontal_right(|ui| {
                ui.spacing = 10.0;
                if ui.add(GlassButton::new("Отмена").width(114.0)).clicked() && interactive {
                    outcome = EditorOutcome::Cancel;
                }
                let label = if is_edit { "Сохранить" } else { "Добавить" };
                if ui.add(GlassButton::new(label).prominent().width(158.0)).clicked()
                    && interactive
                {
                    if editor.url.trim().is_empty() {
                        editor.show_error = true;
                        ui.ctx.request_relayout();
                    } else {
                        outcome = EditorOutcome::Save;
                    }
                }
            });
        });
    });
    if outcome != EditorOutcome::None {
        *open = false;
    }
    outcome
}

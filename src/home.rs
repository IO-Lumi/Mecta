//! Home tab: connection switch, subscription list and the add/edit sheet.

use rust_glass::accessibility::Role;
use rust_glass::geometry::smoothstep;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::scroll_offset;

use crate::background::BackgroundInk;
use crate::blocks;
use crate::config;
use crate::i18n::{self, tr};
use crate::state::{ConnectionMode, Engine, Subscription, TileSize, derive_name};
use crate::widgets::{
    GlassButton, TILE_HEIGHT, TileAction, country_code_prefix, draw_server_flag, fit_text,
    server_name_without_country, server_row, subscription_tile,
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
    let pro = app.is_pro();
    ScrollArea::new()
        .id("home-scroll")
        .insets(24.0, 28.0)
        .fade(14.0, 26.0)
        .show(ui, |ui| {
            ui.with_max_width(900.0, |ui| {
                ui.spacing = 16.0;
                header(ui, app, ink);
                connection_panel(ui, app);
                if pro {
                    subscriptions(ui, app, ink);
                } else {
                    simple_subscriptions(ui, app, ink);
                }
            });
        });
    let offset = scroll_offset(ui, "home-scroll").y;
    app.note_scroll(ui, offset);
    // Apple Pay style success check is drawn last, above everything on Home.
    pay_flash(ui, app);
}

/// Large page title with the primary action at the right.
fn header(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 62.0));
    let text_color = ink.primary;
    let secondary = ink.secondary;
    let pro = app.is_pro();

    let title = ui.layout_text(tr("Главная", "Home"), &TextStyle::new(34.0).weight(Weight::Bold));
    let subtitle = ui.layout_text(tr("Подписки и подключение", "Subscriptions and connection"), &TextStyle::new(14.5));
    let total = title.size.y + 1.0 + subtitle.size.y;
    let top = rect.center().y - total * 0.5;
    {
        let mut p = ui.painter();
        p.text(vec2(rect.min.x, top), &title, text_color);
        p.text(vec2(rect.min.x + 1.0, top + title.size.y + 1.0), &subtitle, secondary.fade(0.92));
    }

    let bw = if pro { 226.0 } else { 196.0 };
    let bh = 52.0;
    let area = Rect::from_min_size(
        vec2(rect.max.x - bw, rect.center().y - bh * 0.5),
        vec2(bw, bh),
    );
    ui.in_rect("header-add", area, |ui| {
        ui.align = Align::End;
        let label = if pro {
            tr("Добавить подписку", "Add subscription")
        } else {
            tr("Добавить VPN", "Add VPN")
        };
        let resp = ui
            .add(
                GlassButton::new(label)
                    .icon(Icon::Plus)
                    .prominent()
                    .large()
                    .width(bw),
            )
            .on_hover_text(ui, tr("Новая подписка  ·  Ctrl+N", "New subscription  ·  Ctrl+N"));
        if resp.clicked() {
            app.open_add();
        }
    });
}

/// One glass panel for everything about the connection: the live status with
/// the big switch on top, then the mode, engine and server choices in a quiet
/// inset well, and a short hint about what the chosen mode exposes.
fn connection_panel(ui: &mut Ui, app: &mut Mecta) {
    let mut prefs = app.state.connection.clone();
    let before = prefs.clone();
    let mut open_picker = false;
    let pro = app.is_pro();
    ui.glass_panel(Material::THICK, |ui| {
        ui.spacing = 0.0;
        if !pro {
            connection_status(ui, app);
            return;
        }
        connection_status(ui, app);
        ui.space(14.0);

        let width = ui.available_width();
        let pad = 8.0;
        let row_h = 46.0;
        let well = ui.allocate(vec2(width, pad * 2.0 + row_h * 3.0 + 2.0));
        let fill = blocks::inset_fill(ui);
        let stroke = blocks::inset_stroke(ui);
        {
            let mut p = ui.painter();
            p.fill(well, 18.0, fill);
            p.stroke(well, 18.0, 1.0, stroke);
        }
        ui.in_rect(
            ("connection-well", prefs.mode.index()),
            well.shrink2(vec2(pad, pad)),
            |ui| {
                ui.spacing = 0.0;
                let mut mode = prefs.mode.index();
                if segmented_row(
                    ui,
                    tr("Режим", "Mode"),
                    Icon::Sliders,
                    Color::hex(0x0A84FF),
                    &mut mode,
                    &ConnectionMode::localized_labels(),
                    336.0,
                    row_h,
                ) {
                    prefs.mode = ConnectionMode::from_index(mode);
                }
                inset_divider(ui);
                let mut engine = prefs.engine.index();
                if segmented_row(
                    ui,
                    tr("Движок", "Engine"),
                    Icon::Layers,
                    Color::hex(0x7C3AED),
                    &mut engine,
                    &Engine::LABELS,
                    206.0,
                    row_h,
                ) {
                    prefs.engine = Engine::from_index(engine);
                }
                inset_divider(ui);
                open_picker = server_row_control(ui, app, row_h);
            },
        );

        ui.space(12.0);
        let secondary = ui.surface.secondary_color();
        ui.styled_text(
            &config::proxy_hint(&prefs),
            TextStyle::new(12.5),
            secondary.fade(0.9),
        );
        let danger = blocks::danger_color(ui);
        if let Some(err) = app.runner.last_error() {
            ui.styled_text(
                &if i18n::is_english() {
                    format!("Failed to connect: {err}")
                } else {
                    format!("Не удалось подключиться: {err}")
                },
                TextStyle::new(12.5).weight(Weight::Medium),
                danger,
            );
        } else if app.runner.waiting_for_auth() {
            ui.styled_text(
                tr(
                    "Ожидание подтверждения прав администратора в системном окне…",
                    "Waiting for administrator approval in the system window…",
                ),
                TextStyle::new(12.5).weight(Weight::Medium),
                secondary,
            );
        } else if app.runner.is_connecting() {
            ui.styled_text(
                tr("Движок запускается…", "Starting the engine…"),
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
    if open_picker {
        app.server_sheet_open = true;
        ui.ctx.request_relayout();
    }
}

/// Status disc, headline, current profile and the big switch.
fn connection_status(ui: &mut Ui, app: &mut Mecta) {
    let accent = ui.ctx.theme.accent;
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 82.0));
    let has_any = !app.state.subscriptions.is_empty();
    let active_sub = app.state.active_subscription();
    let active_id = active_sub.map(|s| s.id);
    let active_name = active_sub.map(|s| s.name.clone());
    let server_name = active_sub
        .and_then(|s| s.selected_server_name())
        .map(|name| server_name_without_country(name).to_string());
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
    let bare = !has_any && !app.is_pro();
    if bare {
        let fill = if dark { accent.alpha(0.22) } else { accent.alpha(0.14) };
        p.shadow(
            bubble.translate(vec2(0.0, 5.0)),
            Corner::Capsule,
            14.0,
            accent.alpha(0.26),
        );
        p.fill(bubble, Corner::Capsule, fill);
        p.stroke(bubble, Corner::Capsule, 1.0, accent.alpha(0.45));
        p.icon(bubble.center(), 30.0, Icon::Link, accent);
    } else if !has_any {
        let fill = if dark { Color::white(0.10) } else { Color::black(0.07) };
        p.fill(bubble, Corner::Capsule, fill);
        p.stroke(
            bubble,
            Corner::Capsule,
            1.0,
            if dark { Color::white(0.14) } else { Color::black(0.07) },
        );
        p.icon(bubble.center(), 30.0, Icon::Flash, secondary.fade(0.8));
    } else if on {
        p.shadow(
            bubble.translate(vec2(0.0, 5.0)),
            Corner::Capsule,
            15.0,
            Color::hex(0x22C55E).alpha(0.5),
        );
        p.gradient(
            bubble,
            Corner::Capsule,
            Color::hex(0x5BE584),
            Color::hex(0x16A34A),
            vec2(0.3, 1.0),
        );
        p.stroke(bubble, Corner::Capsule, 1.0, Color::white(0.32));
        p.icon(bubble.center(), 30.0, Icon::Flash, Color::WHITE);
    } else {
        p.shadow(
            bubble.translate(vec2(0.0, 5.0)),
            Corner::Capsule,
            14.0,
            accent.alpha(0.32),
        );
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

    let (status, subtitle) = if !has_any {
        if app.is_pro() {
            (
                tr("Нет подписки", "No subscription"),
                tr(
                    "Добавьте ссылку на подписку или конфигурацию",
                    "Add a subscription link or configuration",
                )
                .to_string(),
            )
        } else {
            (
                tr("Добро пожаловать", "Welcome"),
                tr(
                    "Вставьте ссылку на подписку ниже — и можно подключаться",
                    "Paste a subscription link below and you are ready to connect",
                )
                .to_string(),
            )
        }
    } else if enabled {
        if connected {
            (
                tr("Движок запущен", "Engine running"),
                format!(
                    "«{}» · {} · {}",
                    short(active_name.as_deref().unwrap_or_default(), 22),
                    engine.label(),
                    mode.label()
                ),
            )
        } else if waiting {
            (
                tr("Ожидание прав", "Waiting for permissions"),
                tr(
                    "Подтвердите запрос администратора в системном окне",
                    "Confirm the administrator request in the system window",
                )
                .to_string(),
            )
        } else if connecting {
            (
                tr("Подключение…", "Connecting…"),
                format!("{} · {}", engine.label(), mode.label()),
            )
        } else if !has_server {
            (
                tr("Нет сервера", "No server"),
                if fetching_active {
                    tr(
                        "Подписка загружается — подождите",
                        "Subscription is loading — please wait",
                    )
                    .to_string()
                } else if fetch_error_active {
                    tr(
                        "Не удалось загрузить серверы подписки",
                        "Failed to load subscription servers",
                    )
                    .to_string()
                } else {
                    tr(
                        "Обновите подписку и выберите сервер",
                        "Refresh the subscription and choose a server",
                    )
                    .to_string()
                },
            )
        } else {
            (
                tr("Подключение…", "Connecting…"),
                format!("{} · {}", engine.label(), mode.label()),
            )
        }
    } else if let Some(err) = &last_error {
        (tr("Ошибка подключения", "Connection error"), short(err, 90))
    } else {
        (
            tr("Отключено", "Disconnected"),
            if i18n::is_english() {
                format!(
                    "Active subscription — “{}”",
                    short(active_name.as_deref().unwrap_or_default(), 26)
                )
            } else {
                format!(
                    "Активная подписка — «{}»",
                    short(active_name.as_deref().unwrap_or_default(), 26)
                )
            },
        )
    };
    let text_x = rect.min.x + disc + 18.0;
    let scale = 1.35;
    let toggle_w = 60.0 * scale;
    let max_text = (rect.max.x - toggle_w - 24.0 - text_x).max(80.0);
    let title = ui.layout_text(status, &TextStyle::new(24.0).weight(Weight::Bold));
    let subtitle_l = fit_text(ui, &subtitle, &TextStyle::new(13.5), max_text);
    let gap = 4.0;
    let total = title.size.y + gap + subtitle_l.size.y;
    let top = rect.center().y - total * 0.5;
    {
        let mut p = ui.painter();
        p.text(vec2(text_x, top), &title, text_color);
        p.text(
            vec2(text_x, top + title.size.y + gap),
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
        ui.ctx.access_label(r.id, tr("Подключение", "Connection"));
        r
    });
    if resp.changed() {
        if want {
            if !has_any {
                ui.ctx.toast(
                    Some(Icon::Warning),
                    tr("Сначала добавьте подписку", "Add a subscription first"),
                );
            } else if !has_server {
                let message = if fetching_active {
                    tr(
                        "Подписка ещё загружается — подождите",
                        "Subscription is still loading — please wait",
                    )
                } else if fetch_error_active {
                    tr(
                        "Не удалось загрузить серверы — обновите подписку",
                        "Failed to load servers — refresh the subscription",
                    )
                } else {
                    tr(
                        "В подписке нет серверов — обновите её",
                        "No servers in the subscription — refresh it",
                    )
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
                    if i18n::is_english() {
                        format!("Connection enabled · {}", short(label, 26))
                    } else {
                        format!("Подключение включено · {}", short(label, 26))
                    },
                );
                ui.ctx.request_relayout();
            }
        } else {
            app.runner.clear_error();
            app.state.enabled = false;
            app.state.save();
            ui.ctx.toast(None, tr("Подключение выключено", "Connection disabled"));
            ui.ctx.request_relayout();
        }
    }
}

/// Hairline between two rows of the inset well, starting after the icons.
fn inset_divider(ui: &mut Ui) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 1.0));
    let c = blocks::inset_stroke(ui);
    let line = Rect::from_min_size(
        vec2(r.min.x + 42.0, r.min.y),
        vec2((w - 42.0).max(0.0), 1.0),
    );
    ui.painter().fill(line, Corner::Capsule, c);
}

/// A row inside the well: colored icon badge, label and a segmented control
/// at the right. Returns `true` when another segment was picked.
#[allow(clippy::too_many_arguments)]
fn segmented_row(
    ui: &mut Ui,
    title: &str,
    icon: Icon,
    icon_color: Color,
    selected: &mut usize,
    labels: &[&str],
    ctl_max: f32,
    row_h: f32,
) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, row_h));
    let style = TextStyle::new(ui.ctx.theme.body_size).weight(Weight::Medium);
    let l = ui.layout_text(title, &style);
    let c = ui.surface.text_color();
    {
        let mut p = ui.painter();
        let b = Rect::from_center_size(vec2(r.min.x + 16.0, r.center().y), Vec2::splat(28.0));
        p.gradient(
            b,
            8.0,
            icon_color.lerp(Color::WHITE, 0.14),
            icon_color,
            vec2(0.0, 1.0),
        );
        p.icon(b.center(), 17.0, icon, Color::WHITE);
        p.text(
            vec2(r.min.x + 42.0, r.center().y - l.size.y * 0.5),
            &l,
            c,
        );
    }
    let id = ui.next_id();
    if let Some(n) = ui.access(id, Role::Label, r) {
        n.label(title);
    }
    let room = (w - 42.0 - l.size.x - 16.0).max(140.0);
    let ctl_w = ctl_max.min(room);
    let ctl = Rect::from_min_size(
        vec2(r.max.x - ctl_w, r.center().y - 17.0),
        vec2(ctl_w, 34.0),
    );
    let resp = ui.in_rect(id.with("control"), ctl, |ui| {
        ui.add(Segmented::new(selected, labels).width(ctl_w))
    });
    resp.changed()
}

/// The active server with its address and a button that opens the picker.
/// Returns `true` when the picker button was clicked.
fn server_row_control(ui: &mut Ui, app: &Mecta, row_h: f32) -> bool {
    let w = ui.available_width();
    let row = ui.allocate(vec2(w, row_h));
    let active_sub = app.state.active_subscription();
    let selected_code = active_sub
        .and_then(|sub| sub.selected_server())
        .and_then(|server| country_code_prefix(&server.name));
    let selected = active_sub.map(|sub| {
        (
            sub.selected_server().map(|server| {
                (
                    server_name_without_country(&server.name).to_string(),
                    format!("{} · {}", server.kind.label(), server.address()),
                )
            }),
            sub.name.clone(),
        )
    });
    let button_w = 154.0;
    let tx = row.min.x + 42.0;
    let flag_shift = if selected_code.is_some() { 28.0 } else { 0.0 };
    let text_tx = tx + flag_shift;
    let max_text = (row.max.x - button_w - 14.0 - text_tx).max(80.0);
    let (line1, line2) = match &selected {
        Some((Some((name, info)), sub_name)) => (
            name.clone(),
            format!("{info} · «{}»", short(sub_name, 24)),
        ),
        Some((None, sub_name)) => (
            tr("Сервер не выбран", "No server selected").to_string(),
            if i18n::is_english() {
                format!(
                    "No servers in the “{}” subscription yet",
                    short(sub_name, 24)
                )
            } else {
                format!("В подписке «{}» пока нет серверов", short(sub_name, 24))
            },
        ),
        None => (
            tr("Сервер не выбран", "No server selected").to_string(),
            tr("Сначала добавьте подписку", "Add a subscription first").to_string(),
        ),
    };
    let line1_l = fit_text(
        ui,
        &line1,
        &TextStyle::new(14.0).weight(Weight::Semibold),
        max_text,
    );
    let line2_l = fit_text(ui, &line2, &TextStyle::new(12.0), max_text);
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    {
        let mut p = ui.painter();
        let b = Rect::from_center_size(vec2(row.min.x + 16.0, row.center().y), Vec2::splat(28.0));
        let icon_color = Color::hex(0x16A34A);
        p.gradient(
            b,
            8.0,
            icon_color.lerp(Color::WHITE, 0.14),
            icon_color,
            vec2(0.0, 1.0),
        );
        p.icon(b.center(), 17.0, Icon::ChevronsUpDown, Color::WHITE);
        let total = line1_l.size.y + 3.0 + line2_l.size.y;
        let top = row.center().y - total * 0.5;
        if let Some(code) = selected_code.as_deref() {
            draw_server_flag(
                &mut p,
                code,
                Rect::from_center_size(vec2(tx + 11.0, top + line1_l.size.y * 0.5), vec2(22.0, 14.0)),
            );
        }
        p.text(vec2(text_tx, top), &line1_l, text_color);
        p.text(
            vec2(text_tx, top + line1_l.size.y + 3.0),
            &line2_l,
            secondary,
        );
    }
    let button_rect = Rect::from_min_size(
        vec2(row.max.x - button_w, row.center().y - 14.5),
        vec2(button_w, 29.0),
    );
    ui.in_rect("server-picker-button", button_rect, |ui| {
        ui.horizontal_right(|ui| {
            ui.add(
                GlassButton::new(tr("Выбрать сервер", "Choose server"))
                    .icon(Icon::ChevronsUpDown)
                    .small()
                    .width(button_w),
            )
        })
        .clicked()
    })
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

        let title = ui.layout_text(tr("Выберите сервер", "Choose a server"), &TextStyle::new(22.0).weight(Weight::Bold));
        let head = ui.allocate(vec2(ui.available_width(), title.size.y));
        ui.painter().text(head.min, &title, text_color);

        let active = app.state.active_subscription();
        let subtitle = match active {
            Some(sub) => {
                if i18n::is_english() {
                    format!(
                        "“{}” is active now. Picking a server from another subscription will make it active.",
                        short(&sub.name, 28)
                    )
                } else {
                    format!(
                        "Сейчас активна «{}». Сервер из другой подписки сделает её активной.",
                        short(&sub.name, 28)
                    )
                }
            }
            None => tr(
                "Добавьте подписку, чтобы выбирать серверы.",
                "Add a subscription to choose servers.",
            )
            .to_string(),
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
                        tr(
                            "Подписок пока нет. Добавьте подписку на главной странице.",
                            "No subscriptions yet. Add a subscription on the Home page.",
                        ),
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
                            if i18n::is_english() {
                                format!("Loading… · servers: {}", sub.servers.len())
                            } else {
                                format!("Загрузка… · серверов: {}", sub.servers.len())
                            },
                            ui.ctx.theme.accent,
                        )
                    } else if let Some(err) = error {
                        (
                            if i18n::is_english() {
                                format!("Error: {err}")
                            } else {
                                format!("Ошибка: {err}")
                            },
                            danger,
                        )
                    } else if sub.servers.is_empty() {
                        (
                            tr(
                                "Серверов нет — нажмите «Обновить»",
                                "No servers — click “Refresh”",
                            )
                            .to_string(),
                            secondary.fade(0.85),
                        )
                    } else if is_active {
                        (
                            if i18n::is_english() {
                                format!("Servers: {} · active subscription", sub.servers.len())
                            } else {
                                format!("Серверов: {} · активная подписка", sub.servers.len())
                            },
                            secondary,
                        )
                    } else {
                        (
                            if i18n::is_english() {
                                format!("Servers: {}", sub.servers.len())
                            } else {
                                format!("Серверов: {}", sub.servers.len())
                            },
                            secondary,
                        )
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
                                    GlassButton::new(tr("Обновить", "Refresh"))
                                        .icon(Icon::Download)
                                        .small()
                                        .width(btn_w),
                                )
                            })
                        },
                    );
                    ui.ctx.access_label(
                        refresh.id,
                        if i18n::is_english() {
                            format!("Refresh “{}”", sub.name)
                        } else {
                            format!("Обновить «{}»", sub.name)
                        },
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
                if ui.add(GlassButton::new(tr("Закрыть", "Close")).width(122.0)).clicked() && interactive {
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

    let title = ui.layout_text(tr("Подписки", "Subscriptions"), &TextStyle::new(18.0).weight(Weight::Semibold));
    let count_text = count.to_string();
    let count_l = ui.layout_text(&count_text, &TextStyle::new(12.0).weight(Weight::Semibold));
    let pill = Rect::from_center_size(
        vec2(rect.min.x + title.size.x + 10.0 + (count_l.size.x + 16.0) * 0.5, rect.center().y),
        vec2(count_l.size.x + 16.0, 21.0),
    );
    let hint = tr(
        "Нажмите — активировать · Зажмите — изменить размер",
        "Click — activate · Hold — resize",
    );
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
                    if i18n::is_english() {
                        format!("Traffic switched to “{}”", short(&sub.name, 24))
                    } else {
                        format!("Трафик переключён на «{}»", short(&sub.name, 24))
                    }
                } else if i18n::is_english() {
                    format!("Active subscription — “{}”", short(&sub.name, 24))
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
                        TileSize::Small => tr("обычный размер", "standard size"),
                        TileSize::Wide => tr("широкий блок", "wide block"),
                        TileSize::Large => tr("большой блок", "large block"),
                    };
                    ui.ctx.toast(
                        Some(Icon::Check),
                        if i18n::is_english() {
                            format!("“{}” — {}", short(&sub.name, 22), phrase)
                        } else {
                            format!("«{}» — {}", short(&sub.name, 22), phrase)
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
            tr("Пока нет подписок", "No subscriptions yet"),
            TextStyle::new(18.0).weight(Weight::Semibold),
            text_color,
        );
        ui.styled_text(
            tr(
                "Добавьте ссылку на подписку или конфигурацию — она появится в списке, а переключатель подключения станет активным.",
                "Add a subscription link or configuration — it will appear in the list and the connection switch will become active.",
            ),
            TextStyle::new(14.0).align(TextAlign::Center),
            secondary,
        );
        ui.space(5.0);
        if ui
            .add(GlassButton::new(tr("Добавить подписку", "Add subscription"))
                .icon(Icon::Plus)
                .prominent())
            .clicked()
        {
            app.open_add();
        }
    });
    ui.space(12.0);
}

/// The Simple home: a paste-link card when there are no VPNs yet, otherwise
/// the same subscription list in a quieter single-column form.
fn simple_subscriptions(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let subs: Vec<Subscription> = app.state.subscriptions.clone();
    if let Some(id) = app.resize_id
        && !subs.iter().any(|s| s.id == id)
    {
        app.resize_id = None;
    }
    if subs.is_empty() {
        quick_add(ui, app);
        return;
    }
    section_header(ui, subs.len(), ink);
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
                    if i18n::is_english() {
                        format!("Traffic switched to “{}”", short(&sub.name, 24))
                    } else {
                        format!("Трафик переключён на «{}»", short(&sub.name, 24))
                    }
                } else if i18n::is_english() {
                    format!("Active subscription — “{}”", short(&sub.name, 24))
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

/// The one-field Simple flow: paste a subscription link and it is added and
/// loaded right away.
fn quick_add(ui: &mut Ui, app: &mut Mecta) {
    let accent = ui.ctx.theme.accent;
    ui.glass_panel(Material::THICK, |ui| {
        ui.spacing = 10.0;
        let title = ui.layout_text(
            tr("Вставьте ссылку на VPN", "Paste a VPN link"),
            &TextStyle::new(20.0).weight(Weight::Bold),
        );
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let title_rect = ui.allocate(title.size);
        ui.painter().text(title_rect.min, &title, text_color);
        ui.styled_text(
            tr(
                "Подойдёт ссылка на подписку или конфигурация VLESS, VMess, Trojan, Shadowsocks или Hysteria2. Название придумать не нужно.",
                "A subscription link or a VLESS, VMess, Trojan, Shadowsocks or Hysteria2 configuration will work. No name needed.",
            ),
            TextStyle::new(13.0),
            secondary,
        );
        ui.space(4.0);
        let width = ui.available_width();
        let btn_w = 190.0;
        let field_w = (width - btn_w - 10.0).max(180.0);
        ui.horizontal(|ui| {
            ui.spacing = 10.0;
            let url_resp = ui.add(
                TextEdit::new(&mut app.quick_link)
                    .hint("https://example.com/subscribe")
                    .icon(Icon::Link)
                    .width(field_w),
            );
            if url_resp.changed() {
                app.quick_error = false;
            }
            let add = ui.add(
                GlassButton::new(tr("Подключить", "Connect"))
                    .icon(Icon::Check)
                    .prominent()
                    .width(btn_w),
            );
            if add.clicked() {
                let url = app.quick_link.trim().to_string();
                if url.is_empty() {
                    app.quick_error = true;
                    ui.ctx.request_relayout();
                } else {
                    let id = app.state.next_id.max(1);
                    app.state.next_id = id + 1;
                    let display = derive_name(&url, id);
                    app.state.subscriptions.push(Subscription {
                        id,
                        name: display.clone(),
                        url,
                        servers: Vec::new(),
                        selected_server: None,
                        size: TileSize::Small,
                    });
                    app.state.active = Some(id);
                    app.state.enabled = false;
                    app.quick_link.clear();
                    app.quick_error = false;
                    app.state.save();
                    app.start_fetch(ui.ctx, id);
                    app.pay_flash = Some(crate::PayFlash {
                        sub_id: id,
                        name: display,
                        started: ui.ctx.time,
                    });
                    ui.ctx.request_relayout();
                }
            }
        });
        if app.quick_error {
            let danger = blocks::danger_color(ui);
            ui.styled_text(
                tr(
                    "Вставьте ссылку, чтобы добавить VPN.",
                    "Paste a link to add a VPN.",
                ),
                TextStyle::new(12.5).weight(Weight::Medium),
                danger,
            );
        } else {
            ui.styled_text(
                tr(
                    "Серверы загрузятся автоматически, после этого останется включить переключатель.",
                    "Servers will load automatically; after that, just turn on the switch.",
                ),
                TextStyle::new(12.5),
                secondary.fade(0.85),
            );
        }
        let _ = accent;
    });
}

/// Full-window Apple Pay style success check shown once after a new VPN was
/// added. Fades out on its own after about a second and a half.
fn pay_flash(ui: &mut Ui, app: &mut Mecta) {
    let Some(flash) = &app.pay_flash else {
        return;
    };
    let elapsed = (ui.ctx.time - flash.started) as f32;
    if elapsed > 1.75 {
        app.pay_flash = None;
        return;
    }
    ui.ctx
        .request_repaint_after(std::time::Duration::from_millis(16));
    let screen = ui.ctx.screen;
    let layer = ui.ctx.layer(Id::new("pay-flash"), Order::Modal);
    let dim = smoothstep(0.0, 0.14, elapsed) * (1.0 - smoothstep(1.25, 1.75, elapsed));
    let pop = smoothstep(0.0, 0.20, elapsed);
    let ring = smoothstep(0.05, 0.40, elapsed);
    let check = smoothstep(0.28, 0.62, elapsed);
    let fade = 1.0 - smoothstep(1.25, 1.75, elapsed);
    let accent = ui.ctx.theme.accent;
    let green = Color::hex(0x22C55E);
    let name = short(&flash.name, 34);
    let title = ui.layout_text(tr("VPN добавлен", "VPN added"), &TextStyle::new(24.0).weight(Weight::Bold));
    let sub = ui.layout_text(&name, &TextStyle::new(14.5));

    let mut p = ui.ctx.painter(layer, screen);
    p.fill(screen, 0.0, Color::black(0.34 * dim));
    let c = screen.center();
    let scale = 0.72 + 0.28 * pop + 0.025 * (1.0 - ring);
    let radius = 62.0 * scale;

    // Soft glow behind the badge.
    let glow = Rect::from_center_size(c, Vec2::splat(radius * 2.0 + 44.0));
    p.fill(glow, Corner::Capsule, green.alpha(0.10 * fade * ring));
    p.shadow(
        Rect::from_center_size(c, Vec2::splat(radius * 2.0)),
        Corner::Capsule,
        34.0,
        green.alpha(0.55 * fade),
    );
    let disc = Rect::from_center_size(c, Vec2::splat(radius * 2.0));
    p.gradient(
        disc,
        Corner::Capsule,
        green.lerp(Color::WHITE, 0.18 * fade),
        green,
        vec2(0.3, 1.0),
    );
    p.stroke(disc, Corner::Capsule, 1.5, Color::white(0.34 * fade));

    // Progress ring draws clockwise, then the checkmark sweeps in.
    if ring > 0.01 && ring < 0.999 {
        p.arc(
            c,
            radius + 9.0,
            3.0,
            -std::f32::consts::FRAC_PI_2,
            std::f32::consts::TAU * ring,
            Color::white(0.34 * (1.0 - ring)),
            Color::white(0.85 * fade),
        );
    } else if ring >= 0.999 {
        p.stroke(
            Rect::from_center_size(c, Vec2::splat((radius + 9.0) * 2.0)),
            Corner::Capsule,
            2.0,
            Color::white(0.55 * fade),
        );
    }

    // Checkmark as two lines with eased ends.
    let s = radius / 62.0;
    let a = c + vec2(-25.0, 1.0) * s;
    let b = c + vec2(-7.0, 19.0) * s;
    let d = c + vec2(28.0, -17.0) * s;
    let white = Color::WHITE.fade(fade);
    if check > 0.01 {
        let t1 = (check / 0.45).clamp(0.0, 1.0);
        let mid = a.lerp(b, t1);
        p.line(a, mid, 9.0 * s, white);
        if check > 0.45 {
            let t2 = ((check - 0.45) / 0.55).clamp(0.0, 1.0);
            p.line(b, b.lerp(d, t2), 9.0 * s, white);
        }
    }

    // Caption under the badge.
    let base_y = c.y + radius + 34.0;
    let title_r = Rect::from_center_size(vec2(c.x, base_y + title.size.y * 0.5), title.size);
    let sub_r = Rect::from_center_size(
        vec2(c.x, title_r.max.y + 8.0 + sub.size.y * 0.5),
        sub.size,
    );
    p.text_centered(title_r, &title, Color::WHITE.fade(fade), 1.0);
    p.text_centered(sub_r, &sub, Color::white(0.78 * fade), 1.0);
    let _ = accent;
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
                    "Вставьте ссылку на подписку или текст конфигурации. Название можно придумать своё.",
                    "Paste a subscription link or configuration text. You can make up your own name.",
                )
            },
            TextStyle::new(13.5),
            secondary,
        );
        ui.space(8.0);
        field_label(ui, tr("Название", "Name"), tr("необязательно", "optional"));
        ui.add(TextEdit::new(&mut editor.name).hint(tr("Например, «Домашняя»", "For example, “Home”")));
        ui.space(4.0);
        field_label(
            ui,
            tr("Ссылка или конфигурация", "Link or configuration"),
            tr("обязательно", "required"),
        );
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
                tr(
                    "Укажите ссылку или конфигурацию, чтобы сохранить подписку.",
                    "Enter a link or configuration to save the subscription.",
                ),
                TextStyle::new(13.0).weight(Weight::Medium),
                danger,
            );
        } else {
            ui.space(2.0);
            ui.styled_text(
                tr(
                    "Если название оставить пустым, оно возьмётся из адреса ссылки.",
                    "If the name is left empty, it will be taken from the link address.",
                ),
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
                if ui.add(GlassButton::new(tr("Отмена", "Cancel")).width(114.0)).clicked() && interactive {
                    outcome = EditorOutcome::Cancel;
                }
                let label = if is_edit {
                    tr("Сохранить", "Save")
                } else {
                    tr("Добавить", "Add")
                };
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

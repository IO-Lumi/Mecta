//! Floating glass navigation: either vertical tabs in a sidebar or a compact
//! dock along the bottom edge. Both hold the app mark, the two sections and a
//! live connection hint, and the chosen layout comes from Settings.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use crate::Mecta;
use crate::blocks;
use crate::i18n::{self, tr};
use crate::motion;
use crate::state::{APP_NAME, Experience, VERSION};
use crate::widgets::{GlassButton, fit_text};

/// Outer margin between the window edge and the floating chrome.
pub const MARGIN: f32 = 16.0;
/// Below this window width the sidebar turns into a slim rail with the
/// labels tucked under the icons.
const COMPACT_WIDTH: f32 = 840.0;
/// Width of the sidebar in a regular window.
const SIDEBAR_W: f32 = 216.0;
/// Width of the icon rail in a narrow window.
const RAIL_W: f32 = 86.0;
/// Gap between the sidebar and the page column.
pub const PAGE_GAP: f32 = 14.0;
/// Breathing room between the page column and the right window edge.
pub const RIGHT_MARGIN: f32 = 22.0;
/// Height of the floating top bar with the profile and background controls.
pub const TOP_BAR_HEIGHT: f32 = 64.0;
/// Vertical space reserved below the page for the built-in tab bar dock.
pub const DOCK_RESERVE: f32 = 108.0;

/// Width of the floating sidebar for a window `window_w` points wide.
pub fn sidebar_width(window_w: f32, mini: bool) -> f32 {
    if mini || window_w < COMPACT_WIDTH {
        RAIL_W
    } else {
        SIDEBAR_W
    }
}

/// Y coordinate where content starts below the floating top bar (dock mode).
pub fn content_top() -> f32 {
    MARGIN + TOP_BAR_HEIGHT + PAGE_GAP
}

/// Draws the vertical-tabs sidebar over the full window height.
pub fn sidebar(ctx: &mut Context, app: &mut Mecta) {
    motion::begin(ctx, &app.state.prefs);
    let screen = ctx.screen;
    let width = sidebar_width(screen.width(), app.state.prefs.effects.mini_sidebar);
    let side = 1.0 - app.nav_dock.value;
    if side <= 0.002 {
        return;
    }
    let right = app.nav_right.value;
    let target_x = MARGIN + (screen.max.x - MARGIN - width - MARGIN) * right;
    let hidden_x = if right < 0.5 {
        screen.min.x - width - MARGIN
    } else {
        screen.max.x + MARGIN
    };
    let x = hidden_x + (target_x - hidden_x) * side;
    let rect = Rect::from_min_size(
        vec2(x, MARGIN),
        vec2(width, (screen.height() - MARGIN * 2.0).max(0.0)),
    );
    let rail = width < 120.0;
    let pad = if rail { 10.0 } else { 12.0 };
    Panel::new("sidebar", rect)
        .corner(Corner::Radius(28.0))
        .material(ctx.theme.thick)
        .padding(pad)
        .show(ctx, |ui| {
            ui.spacing = 0.0;
            let k = motion::reveal(ui.ctx, "sidebar-inner");
            let saved_opacity = ui.opacity;
            ui.opacity = saved_opacity * motion::fade(k);
            ui.cursor.y += motion::rise(k) * 0.6;
            let inner_w = ui.available_width();
            brand(ui, app, rail, inner_w);
            ui.space(if rail { 10.0 } else { 14.0 });
            profile_card(ui, app, rail, inner_w);
            ui.space(if rail { 12.0 } else { 20.0 });
            let items = [
                (Icon::Home, tr("Главная", "Home")),
                (Icon::Gear, tr("Настройки", "Settings")),
            ];
            nav(ui, app, rail, &items);
            status(ui, app, rail, inner_w);
            ui.opacity = saved_opacity;
        });
}

/// Current profile with its mode. Clicking it opens the profile switcher.
fn profile_card(ui: &mut Ui, app: &mut Mecta, rail: bool, width: f32) {
    let name = app
        .state
        .active_profile()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
    let mode = Experience::localized_labels()[app.state.experience.index()];
    let accent = ui.ctx.theme.accent;
    let avatar_fill = ui.ctx.theme.fill(accent.lerp(Color::hex(0x7C3AED), 0.35));
    let dark = ui.surface.darkness() > 0.5;
    let text_c = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".into());
    let id = ui.make_id("sidebar-profile");
    if rail {
        let r = Rect::from_center_size(
            vec2(ui.max_rect.center().x, ui.cursor.y + 22.0),
            Vec2::splat(44.0),
        );
        ui.space(44.0);
        let resp = ui.interact(id, r, Sense::Click);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::Button, r) {
            let label = if i18n::is_english() {
                format!("Profile: {name}")
            } else {
                format!("Профиль: {name}")
            };
            node.label(label).value(mode);
        }
        let avatar = Rect::from_center_size(r.center(), Vec2::splat(36.0));
        let initial_l = ui.layout_text(&initial, &TextStyle::new(15.0).weight(Weight::Bold));
        let base = if dark {
            Color::white(0.055)
        } else {
            Color::black(0.04)
        };
        let stroke = blocks::inset_stroke(ui);
        let mut p = ui.painter();
        p.fill(r, 13.0, base);
        p.stroke(r, 13.0, 1.0, stroke);
        p.fill(avatar, Corner::Capsule, avatar_fill);
        p.text_centered(
            avatar,
            &initial_l,
            crate::appearance::on_color(avatar_fill),
            1.0,
        );

        if resp.clicked {
            app.profile_sheet_open = true;
            ui.ctx.request_relayout();
        }
        return;
    }
    let h = 52.0;
    let r = ui.allocate(vec2(width, h));
    let resp = ui.interact(id, r, Sense::Click);
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::Button, r) {
        let label = if i18n::is_english() {
            format!("Profile: {name}")
        } else {
            format!("Профиль: {name}")
        };
        node.label(label).value(mode);
    }
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), resp.hovered, Tuning::SNAP);
    let base = if dark {
        Color::white(0.055)
    } else {
        Color::black(0.04)
    };
    let hov = if dark {
        Color::white(0.11)
    } else {
        Color::black(0.075)
    };
    let avatar = Rect::from_center_size(vec2(r.min.x + 21.0, r.center().y), Vec2::splat(34.0));
    let name_l = fit_text(
        ui,
        &name,
        &TextStyle::new(13.5).weight(Weight::Semibold),
        (width - 68.0).max(50.0),
    );
    let mode_l = fit_text(ui, mode, &TextStyle::new(11.0), (width - 68.0).max(50.0));
    let initial_l = ui.layout_text(&initial, &TextStyle::new(14.0).weight(Weight::Bold));
    let stroke = blocks::inset_stroke(ui);
    let mut p = ui.painter();
    p.fill(r, 15.0, base.lerp(hov, hover));
    p.stroke(r.shrink(0.75), 15.0, 1.0, stroke);
    p.fill(avatar, Corner::Capsule, avatar_fill);
    p.text_centered(
        avatar,
        &initial_l,
        crate::appearance::on_color(avatar_fill),
        1.0,
    );
    let tx = r.min.x + 46.0;
    let total = name_l.size.y + 1.0 + mode_l.size.y;
    let top = r.center().y - total * 0.5;
    p.text(vec2(tx, top), &name_l, text_c);
    p.text(
        vec2(tx, top + name_l.size.y + 1.0),
        &mode_l,
        secondary.fade(0.88),
    );
    p.icon(
        vec2(r.max.x - 14.0, r.center().y),
        12.0,
        Icon::ChevronsUpDown,
        secondary.fade(0.75),
    );

    ui.focus_ring(id, r, Corner::Radius(15.0));
    if resp.clicked {
        app.profile_sheet_open = true;
        ui.ctx.request_relayout();
    }
}

/// Centered dock-style pill at the top of the window (dock mode only):
/// only the profile selector lives here, themes and backgrounds stay in Settings.
pub fn top_bar(ctx: &mut Context, app: &mut Mecta) {
    motion::begin(ctx, &app.state.prefs);
    let screen = ctx.screen;
    let dock = app.nav_dock.value;
    if dock <= 0.002 {
        return;
    }
    let width = (screen.width() - MARGIN * 2.0).clamp(240.0, 280.0);
    let visible_y = screen.min.y + MARGIN;
    let hidden_y = screen.min.y - TOP_BAR_HEIGHT - MARGIN * 2.0;
    let y = hidden_y + (visible_y - hidden_y) * dock;
    let rect = Rect::from_min_size(
        vec2(screen.center().x - width * 0.5, y),
        vec2(width, TOP_BAR_HEIGHT),
    );
    Panel::new("top-bar", rect)
        .corner(Corner::Radius(28.0))
        .material(ctx.theme.thick)
        .padding(10.0)
        .show(ctx, |ui| {
            ui.spacing = 0.0;
            let k = motion::reveal(ui.ctx, "topbar-inner");
            let saved_opacity = ui.opacity;
            ui.opacity = saved_opacity * motion::fade(k);
            let inner = ui.max_rect;
            let cy = inner.center().y + motion::rise(k) * 0.5;
            let dark = ui.surface.darkness() > 0.5;
            let accent = ui.ctx.theme.accent;
            let avatar_fill = ui.ctx.theme.fill(accent.lerp(Color::hex(0x7C3AED), 0.35));
            let text_c = ui.surface.text_color();
            let secondary = ui.surface.secondary_color();
            let stroke = blocks::inset_stroke(ui);
            let rest = Color::black(0.0);
            let hov = if dark {
                Color::white(0.10)
            } else {
                Color::black(0.075)
            };
            let profile_rect =
                Rect::from_min_size(vec2(inner.min.x, cy - 22.0), vec2(inner.width(), 44.0));
            let name = app
                .state
                .active_profile()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
            let mode = Experience::localized_labels()[app.state.experience.index()];
            let initial = name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".into());
            let pid = ui.make_id("top-profile");
            let presp = ui.interact(pid, profile_rect, Sense::Click);
            if presp.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            ui.ctx.focusable(pid);
            if let Some(node) = ui.access(pid, Role::Button, profile_rect) {
                let label = if i18n::is_english() {
                    format!("Profile: {name}")
                } else {
                    format!("Профиль: {name}")
                };
                node.label(label).value(mode);
            }
            let phover = ui
                .ctx
                .animate_bool(pid.with("hover"), presp.hovered, Tuning::SNAP);
            let avatar =
                Rect::from_center_size(vec2(profile_rect.min.x + 21.0, cy), Vec2::splat(32.0));
            let initial_l = ui.layout_text(&initial, &TextStyle::new(13.0).weight(Weight::Bold));
            let name_l = fit_text(
                ui,
                &name,
                &TextStyle::new(13.5).weight(Weight::Semibold),
                (profile_rect.width() - 68.0).max(40.0),
            );
            let mode_l = fit_text(
                ui,
                mode,
                &TextStyle::new(11.0),
                (profile_rect.width() - 68.0).max(40.0),
            );
            {
                let mut p = ui.painter();
                p.fill(profile_rect, 14.0, rest.lerp(hov, phover));
                p.stroke(profile_rect.shrink(0.75), 14.0, 1.0, stroke);
                p.fill(avatar, Corner::Capsule, avatar_fill);
                p.text_centered(
                    avatar,
                    &initial_l,
                    crate::appearance::on_color(avatar_fill),
                    1.0,
                );
                let tx = profile_rect.min.x + 44.0;
                let total = name_l.size.y + 1.0 + mode_l.size.y;
                let top = cy - total * 0.5;
                p.text(vec2(tx, top), &name_l, text_c);
                p.text(
                    vec2(tx, top + name_l.size.y + 1.0),
                    &mode_l,
                    secondary.fade(0.88),
                );
                p.icon(
                    vec2(profile_rect.max.x - 14.0, cy),
                    12.0,
                    Icon::ChevronsUpDown,
                    secondary.fade(0.75),
                );
            }
            ui.focus_ring(pid, profile_rect, Corner::Radius(14.0));
            if presp.clicked {
                app.profile_sheet_open = true;
                ui.ctx.request_relayout();
            }
            ui.opacity = saved_opacity;
        });
}

/// App icon and name at the top of the sidebar.
fn brand(ui: &mut Ui, app: &Mecta, rail: bool, width: f32) {
    let row = ui.allocate(vec2(width, 44.0));
    let size = if rail { 38.0 } else { 40.0 };
    let logo = if rail {
        Rect::from_center_size(row.center(), Vec2::splat(size))
    } else {
        Rect::from_min_size(
            vec2(row.min.x + 2.0, row.center().y - size * 0.5),
            Vec2::splat(size),
        )
    };
    let radius = size * 0.26;
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let brand_end = ui.ctx.theme.fill(Color::hex(0x7C3AED));
    let brand_ink = if ui.ctx.theme.color_fills {
        Color::WHITE
    } else {
        crate::appearance::on_color(accent_fill)
    };
    let image = app.brand.logo;
    if let Some(start) = app.launch_at.filter(|_| app.state.prefs.effects.morph) {
        let t = (ui.ctx.time - start) as f32 * app.state.prefs.effects.speed / 0.61;
        crate::feedback::drops(ui.ctx, logo.center(), size, t, false);
    }
    {
        let mut p = ui.painter();
        p.shadow(
            logo.translate(vec2(0.0, 3.0)),
            radius,
            10.0,
            Color::black(0.28),
        );
        if let Some(image) = image {
            p.image(logo, radius, image, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            p.stroke(logo, radius, 1.0, Color::white(0.28));
        } else {
            p.gradient(
                logo,
                radius,
                accent_fill.lerp(Color::WHITE, 0.24),
                brand_end,
                vec2(0.25, 1.0),
            );
            p.stroke(logo, radius, 1.0, Color::white(0.28));
            p.icon(logo.center(), size * 0.54, Icon::Flash, brand_ink);
        }
    }
    if !rail {
        let name = ui.layout_text(APP_NAME, &TextStyle::new(19.0).weight(Weight::Bold));
        let text_c = ui.surface.text_color();
        ui.painter().text(
            vec2(logo.max.x + 11.0, row.center().y - name.size.y * 0.5),
            &name,
            text_c,
        );
    }
}

/// The section tabs, each exposed as a `Tab` for assistive tools.
fn nav(ui: &mut Ui, app: &mut Mecta, rail: bool, items: &[(Icon, &'static str)]) {
    let width = ui.available_width();
    let item_h = if rail { 58.0 } else { 44.0 };
    let gap = if rail { 6.0 } else { 4.0 };
    let dark = ui.surface.darkness() > 0.5;
    let accent = ui.ctx.theme.accent;
    let text_c = ui.surface.text_color();
    let fx = &app.state.prefs.effects;
    let y = app.tab as f32 * (item_h + gap);
    let thumb_id = Id::new("nav-thumb");
    let offset = if ui.ctx.theme.reduce_motion {
        y
    } else {
        ui.ctx.animate(thumb_id, y, fx.spring())
    };
    // Stretch the glass a little along the direction of travel so the
    // selection feels liquid while it springs between tabs.
    let stretch = if ui.ctx.theme.reduce_motion {
        0.0
    } else {
        let spring: Spring = ui.ctx.get(thumb_id);
        (spring.velocity.abs() * 0.022).min(6.0)
    };
    let thumb = Rect::from_center_size(
        vec2(
            ui.cursor.x + width * 0.5,
            ui.cursor.y + offset + item_h * 0.5,
        ),
        vec2(width, item_h + stretch),
    );
    let mut m = ui.ctx.theme.regular;
    m.shadow *= 0.4;
    m.tint = Some(
        ui.ctx
            .theme
            .fill(accent)
            .alpha(if dark { 0.33 } else { 0.18 }),
    );
    m.rim *= 0.7;
    ui.glass(Id::new("sidebar-selection"), thumb, 16.0, m, false);
    for (i, (icon, label)) in items.iter().enumerate() {
        if i > 0 {
            ui.space(gap);
        }
        let r = ui.allocate(vec2(width, item_h));
        let id = ui.make_id(("sidebar-tab", i));
        let resp = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let selected = app.tab == i;
        if let Some(node) = ui.access(id, Role::Tab, r) {
            node.label(*label).selected(selected);
        }
        let hover = ui
            .ctx
            .animate_bool(id.with("hover"), resp.hovered && !selected, Tuning::SNAP);
        let on = ui.ctx.animate_bool(id.with("on"), selected, fx.spring());
        let rest = Color::black(0.0);
        let hov = if dark {
            Color::white(0.10)
        } else {
            Color::black(0.075)
        };
        let active = rest;
        let fill = rest.lerp(hov, hover).lerp(active, on.clamp(0.0, 1.0));
        let icon_c = text_c.lerp(accent.lerp(text_c, 0.6), on.clamp(0.0, 1.0));
        let pop = 1.0 + (on - 1.0).clamp(-0.25, 0.25) * 0.16;
        let style = TextStyle::new(if rail { 10.5 } else { 14.0 }).weight(if selected {
            Weight::Semibold
        } else {
            Weight::Medium
        });
        let l = ui.layout_text(label, &style);
        {
            let mut p = ui.painter();
            p.fill(r, Corner::Radius(14.0), fill);
            if on > 0.01 {
                p.stroke(
                    r.shrink(0.75),
                    Corner::Radius(14.0),
                    1.0,
                    accent.alpha(0.18 * on),
                );
            }
            if rail {
                p.icon(vec2(r.center().x, r.center().y - 10.0), 20.0, *icon, icon_c);
                p.text(
                    vec2(r.center().x - l.size.x * 0.5, r.max.y - l.size.y - 7.0),
                    &l,
                    text_c,
                );
            } else {
                p.icon(
                    vec2(r.min.x + 24.0, r.center().y),
                    18.0 * pop,
                    *icon,
                    icon_c,
                );
                p.text(
                    vec2(r.min.x + 44.0, r.center().y - l.size.y * 0.5),
                    &l,
                    text_c,
                );
            }
        }
        ui.focus_ring(id, r, Corner::Radius(14.0));
        if resp.clicked && app.tab != i {
            app.tab = i;
            ui.ctx.set(Id::new("page-appear"), Spring::new(0.0));
            motion::reset(ui.ctx);
            ui.ctx.request_relayout();
        }
    }
}

/// What the user did in the profile switcher sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSheetAction {
    /// Switch to the profile with this id.
    Switch(u64),
    /// Create a profile from the name draft.
    Add,
    /// Delete a non-active profile.
    Remove(u64),
}

/// Bottom sheet for choosing and managing profiles on a shared computer.
/// Called every frame so it can animate out.
pub fn profile_sheet(
    ctx: &mut Context,
    open: &mut bool,
    app: &Mecta,
    new_name: &mut String,
) -> Option<ProfileSheetAction> {
    let interactive = *open;
    let mut action = None;
    let max_height = (ctx.screen.height() - 56.0).clamp(320.0, 560.0);
    let rows = app.state.profiles.len().max(1) as f32;
    let height = (196.0 + rows * 66.0)
        .clamp(300.0, max_height)
        .min(max_height);
    let width = (ctx.screen.width() - 48.0).clamp(300.0, 600.0);
    sheet(ctx, Id::new("profile-picker"), open, width, height, |ui| {
        ui.spacing = 6.0;
        let text_color = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let danger = if ui.surface.darkness() > 0.5 {
            Color::hex(0xFF6B60)
        } else {
            Color::hex(0xD70015)
        };
        let accent = ui.ctx.theme.accent;
        let accent_fill = ui.ctx.theme.fill(accent);

        let title = ui.layout_text(
            tr("Профили", "Profiles"),
            &TextStyle::new(22.0).weight(Weight::Bold),
        );
        let head = ui.allocate(vec2(ui.available_width(), title.size.y));
        ui.painter().text(head.min, &title, text_color);
        ui.styled_text(
            tr(
                "У каждого профиля свои подписки, подключение и DNS. При переключении VPN отключается.",
                "Each profile has its own subscriptions, connection and DNS. VPN disconnects when switching.",
            ),
            TextStyle::new(12.5),
            secondary,
        );
        ui.space(2.0);

        let new_h = 88.0;
        let body_h = (ui.available_height() - new_h).max(100.0);
        let profiles = &app.state.profiles;
        let active_id = app.state.active_profile;
        ScrollArea::new()
            .id("profile-sheet-scroll")
            .height(body_h)
            .fade(10.0, 16.0)
            .show(ui, |ui| {
                ui.spacing = 6.0;
                for profile in profiles {
                    let is_active = profile.id == active_id;
                    let width = ui.available_width();
                    let row = Rect::from_min_size(ui.cursor, vec2(width, 60.0));
                    let remove_w = if !is_active && profiles.len() > 1 {
                        42.0
                    } else {
                        0.0
                    };
                    let pick_rect = Rect {
                        max: vec2(row.max.x - remove_w, row.max.y),
                        ..row
                    };
                    let id = ui.make_id(("profile-row", profile.id));
                    let resp = ui.interact(id, pick_rect, Sense::Click);
                    if resp.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    ui.ctx.focusable(id);
                    if let Some(node) = ui.access(id, Role::RadioButton, pick_rect) {
                        node.label(profile.name.clone()).selected(is_active);
                    }
                    let hover = ui.ctx.animate_bool(
                        id.with("hover"),
                        resp.hovered && !is_active,
                        Tuning::SNAP,
                    );
                    let dark = ui.surface.darkness() > 0.5;
                    let base = if dark {
                        Color::white(0.045)
                    } else {
                        Color::black(0.035)
                    };
                    let hov = if dark {
                        Color::white(0.10)
                    } else {
                        Color::black(0.075)
                    };
                    let avatar_fill = ui.ctx.theme.fill(
                        accent.lerp(Color::hex(0x7C3AED), if is_active { 0.25 } else { 0.55 }),
                    );
                    let fill = base.lerp(hov, hover).lerp(
                        accent_fill.alpha(if dark { 0.24 } else { 0.15 }),
                        is_active as u8 as f32,
                    );
                    let initial = profile
                        .name
                        .chars()
                        .find(|c| c.is_alphanumeric())
                        .map(|c| c.to_uppercase().collect::<String>())
                        .unwrap_or_else(|| "?".into());
                    let avatar_c = vec2(row.min.x + 30.0, row.center().y);
                    let avatar = Rect::from_center_size(avatar_c, Vec2::splat(36.0));
                    let title_l = fit_text(
                        ui,
                        &profile.name,
                        &TextStyle::new(15.0).weight(Weight::Semibold),
                        (row.width() - 120.0 - remove_w).max(60.0),
                    );
                    let detail = if i18n::is_english() {
                        format!(
                            "{} · subscriptions: {}",
                            Experience::localized_labels()[app.state.experience.index()],
                            profile.subscriptions.len()
                        )
                    } else {
                        format!(
                            "{} · подписок: {}",
                            Experience::localized_labels()[app.state.experience.index()],
                            profile.subscriptions.len()
                        )
                    };
                    let detail_l = fit_text(
                        ui,
                        &detail,
                        &TextStyle::new(11.5),
                        (row.width() - 120.0 - remove_w).max(60.0),
                    );
                    let initial_l =
                        ui.layout_text(&initial, &TextStyle::new(15.0).weight(Weight::Bold));
                    {
                        let mut p = ui.painter();
                        p.fill(pick_rect, 16.0, fill);
                        if is_active {
                            p.stroke(pick_rect.shrink(0.75), 16.0, 1.2, accent.alpha(0.7));
                        }
                        p.fill(avatar, Corner::Capsule, avatar_fill);
                        p.text_centered(
                            avatar,
                            &initial_l,
                            crate::appearance::on_color(avatar_fill),
                            1.0,
                        );
                        let tx = row.min.x + 58.0;
                        p.text(
                            vec2(tx, row.center().y - title_l.size.y * 0.5 - 8.0),
                            &title_l,
                            text_color,
                        );
                        p.text(
                            vec2(tx, row.center().y + 8.0),
                            &detail_l,
                            if is_active { accent } else { secondary },
                        );
                        if is_active {
                            let check = Rect::from_center_size(
                                vec2(pick_rect.max.x - 24.0, row.center().y),
                                Vec2::splat(22.0),
                            );
                            p.fill(check, Corner::Capsule, accent_fill);
                            p.icon(
                                check.center(),
                                14.0,
                                Icon::Check,
                                crate::appearance::on_color(accent_fill),
                            );
                        }
                    }
                    ui.space(60.0 + ui.spacing);
                    if resp.clicked && interactive && !is_active {
                        action = Some(ProfileSheetAction::Switch(profile.id));
                    }
                    if remove_w > 0.0 {
                        let del_rect = Rect::from_min_size(
                            vec2(row.max.x - remove_w, row.center().y - 15.0),
                            vec2(remove_w, 30.0),
                        );
                        let deleted = ui.in_rect(("profile-remove", profile.id), del_rect, |ui| {
                            ui.add(
                                GlassButton::icon_only(Icon::Trash)
                                    .small()
                                    .tinted(Color::RED)
                                    .width(remove_w),
                            )
                        });
                        ui.ctx.access_label(
                            deleted.id,
                            if i18n::is_english() {
                                format!("Delete profile “{}”", profile.name)
                            } else {
                                format!("Удалить профиль «{}»", profile.name)
                            },
                        );
                        if deleted.clicked() && interactive {
                            action = Some(ProfileSheetAction::Remove(profile.id));
                        }
                    }
                    let _ = danger;
                }
            });

        let footer = Rect::from_min_size(
            vec2(ui.max_rect.min.x, ui.max_rect.max.y - new_h + 4.0),
            vec2(ui.max_rect.width(), new_h - 4.0),
        );
        ui.in_rect("profile-new", footer, |ui| {
            ui.spacing = 7.0;
            let secondary = ui.surface.secondary_color();
            ui.styled_text(
                tr("Новый профиль", "New profile"),
                TextStyle::new(13.0).weight(Weight::Semibold),
                secondary,
            );
            let bw = 132.0;
            let row_w = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing = 8.0;
                let field_w = (row_w - bw - 8.0).max(120.0);
                ui.add(
                    TextEdit::new(new_name)
                        .hint(tr("Имя профиля", "Profile name"))
                        .icon(Icon::User)
                        .width(field_w),
                );
                let add = ui.add(
                    GlassButton::new(tr("Создать", "Create"))
                        .icon(Icon::Plus)
                        .prominent()
                        .width(bw),
                );
                if add.clicked() && interactive {
                    action = Some(ProfileSheetAction::Add);
                }
            });
        });
    });
    if matches!(
        action,
        Some(ProfileSheetAction::Switch(_) | ProfileSheetAction::Remove(_))
    ) {
        *open = false;
    }
    if matches!(action, Some(ProfileSheetAction::Add)) {
        *open = true;
    }
    action
}

/// Bottom of the sidebar: the live connection state and the version.
fn status(ui: &mut Ui, app: &Mecta, rail: bool, width: f32) {
    let (label, dot) = status_of(app);
    let accent = ui.ctx.theme.accent;
    let secondary = ui.surface.secondary_color();
    let bottom = ui.max_rect.max.y;
    let left = ui.max_rect.min.x;

    if rail {
        let r = Rect::from_center_size(
            vec2(ui.max_rect.center().x, bottom - 18.0),
            Vec2::splat(34.0),
        );
        let fill = blocks::inset_fill(ui);
        let stroke = blocks::inset_stroke(ui);
        let halo = Rect::from_center_size(r.center(), Vec2::splat(12.0));
        let core = Rect::from_center_size(r.center(), Vec2::splat(9.0));
        let dot_c = dot_color(dot, accent, secondary);
        {
            let mut p = ui.painter();
            p.fill(r, 12.0, fill);
            p.stroke(r, 12.0, 1.0, stroke);
            if matches!(dot, StatusDot::Live | StatusDot::Busy) {
                p.shadow(halo, Corner::Capsule, 8.0, dot_c.alpha(0.55));
            }
            p.fill(core, Corner::Capsule, dot_c);
        }
        let id = ui.make_id("sidebar-status");
        if let Some(node) = ui.access(id, Role::Label, r) {
            let a11y = if i18n::is_english() {
                format!("Connection status: {label}")
            } else {
                format!("Состояние подключения: {label}")
            };
            node.label(a11y);
        }
        return;
    }

    let text_c = ui.surface.text_color();
    let card_h = 62.0;
    let version = format!("Mecta {VERSION}");
    let version_l = ui.layout_text(&version, &TextStyle::new(11.0));
    let version_y = bottom - version_l.size.y;
    let card = Rect::from_min_size(vec2(left, version_y - 10.0 - card_h), vec2(width, card_h));

    let label_l = ui.layout_text(&label, &TextStyle::new(12.5).weight(Weight::Semibold));
    let name = app
        .state
        .active_subscription()
        .map(|s| crate::short(&s.name, 20))
        .or_else(|| {
            app.state
                .active_profile()
                .map(|profile| crate::short(&profile.name, 20))
        })
        .unwrap_or_else(|| APP_NAME.to_string());
    let name_l = fit_text(ui, &name, &TextStyle::new(11.5), (width - 42.0).max(40.0));

    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let dot_c = dot_color(dot, ui.ctx.theme.accent, secondary);
    let content_h = label_l.size.y + 2.0 + name_l.size.y;
    let top = card.center().y - content_h * 0.5;
    let dot_center = vec2(card.min.x + 18.0, top + label_l.size.y * 0.5);
    let halo = Rect::from_center_size(dot_center, Vec2::splat(11.0));
    let core = Rect::from_center_size(dot_center, Vec2::splat(8.0));
    {
        let mut p = ui.painter();
        p.fill(card, 16.0, fill);
        p.stroke(card, 16.0, 1.0, stroke);
        if matches!(dot, StatusDot::Live | StatusDot::Busy) {
            p.shadow(halo, Corner::Capsule, 7.0, dot_c.alpha(0.5));
        }
        p.fill(core, Corner::Capsule, dot_c);
        p.text(vec2(card.min.x + 30.0, top), &label_l, text_c);
        p.text(
            vec2(card.min.x + 30.0, top + label_l.size.y + 2.0),
            &name_l,
            secondary.fade(0.85),
        );
        p.text(
            vec2(left + 2.0, version_y),
            &version_l,
            secondary.fade(0.62),
        );
    }
    let id = ui.make_id("sidebar-status");
    if let Some(node) = ui.access(id, Role::Label, card) {
        let a11y = if i18n::is_english() {
            format!("Connection status: {label}")
        } else {
            format!("Состояние подключения: {label}")
        };
        node.label(a11y);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusDot {
    Live,
    Busy,
    Failed,
    Idle,
}

fn status_of(app: &Mecta) -> (String, StatusDot) {
    let connected = app.runner.is_connected() && app.state.enabled;
    let connecting = app.state.enabled && !connected && app.runner.is_connecting();
    if connected {
        (
            tr("Движок запущен", "Engine running").to_string(),
            StatusDot::Live,
        )
    } else if connecting {
        (
            tr("Подключение…", "Connecting…").to_string(),
            StatusDot::Busy,
        )
    } else if app.runner.last_error().is_some() {
        (tr("Ошибка", "Error").to_string(), StatusDot::Failed)
    } else {
        (tr("Отключено", "Disconnected").to_string(), StatusDot::Idle)
    }
}

fn dot_color(dot: StatusDot, accent: Color, secondary: Color) -> Color {
    match dot {
        StatusDot::Live => Color::hex(0x22C55E),
        StatusDot::Busy => accent,
        StatusDot::Failed => Color::hex(0xFF453A),
        StatusDot::Idle => secondary.fade(0.55),
    }
}

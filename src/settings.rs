//! Settings tab in the spirit of modern macOS System Settings: a persistent
//! glass sidebar with categories on the left and grouped settings on the
//! right. What the app looks like sits on top, its connection behaviour follows
//! in Pro mode, and who made it and destructive actions close the list.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::scroll_offset;

use crate::about;
use crate::i18n::{self, tr, Language};
use crate::appearance::{ACCENTS, accent_name_at};
use crate::background::{BackgroundInk, GRADIENTS, SOLIDS};
use crate::blocks;
use crate::state::{
    APP_NAME, BackgroundMode, ConnectionMode, DnsMode, Engine, Experience, NavLayout, VERSION,
    config_path,
};
use crate::widgets::{
    GlassButton, color_well, fit_text, gradient_chip, selection_ring, swatch,
};
use crate::{Mecta, short};

/// Categories in the Settings sidebar.
const CATEGORIES: [(&str, Icon, u32); 7] = [
    ("Оформление", Icon::Palette, 0xFF375F),
    ("Фон", Icon::Photo, 0x0A84FF),
    ("Профиль", Icon::User, 0x7C3AED),
    ("Соединение", Icon::Sliders, 0x0A84FF),
    ("О приложении", Icon::Info, 0x22C55E),
    ("Авторы", Icon::User, 0xFF9F0A),
    ("Сброс", Icon::Warning, 0xFF453A),
];

/// Localized name of a Settings category.
fn category_label(index: usize) -> &'static str {
    match index {
        0 => tr("Оформление", "Appearance"),
        1 => tr("Фон", "Background"),
        2 => tr("Профиль", "Profile"),
        3 => tr("Соединение", "Connection"),
        4 => tr("О приложении", "About"),
        5 => tr("Авторы", "Authors"),
        _ => tr("Сброс", "Reset"),
    }
}

/// Draws the Settings page inside the page region: a single scrolling column
/// with the profile block on top and small category tabs right below it.
pub fn page(ui: &mut Ui, app: &mut Mecta) {
    let prefs = app.state.prefs.clone();
    let ink = app.bg_ink();
    ScrollArea::new()
        .id("settings-scroll")
        .insets(24.0, 28.0)
        .fade(14.0, 26.0)
        .show(ui, |ui| {
            ui.with_max_width(900.0, |ui| {
                ui.spacing = 14.0;
                header(ui, ink);
                settings_profile(ui, app);
                category_strip(ui, app);
                detail_column(ui, app, ink, true, None);
            });
        });
    let offset = scroll_offset(ui, "settings-scroll").y;
    app.note_scroll(ui, offset);
    // Preferences are written as soon as they change, and the frame runs
    // again so every widget already uses the new theme.
    if app.state.prefs != prefs {
        app.state.prefs.glass_tint = app.state.prefs.glass_tint.clamp(0.0, 1.0);
        app.state.save();
        ui.ctx.request_relayout();
    }
}

/// Profile identity row at the top of Settings, above the category tabs.
fn settings_profile(ui: &mut Ui, app: &mut Mecta) {
    let accent = ui.ctx.theme.accent;
    let dark = ui.surface.darkness() > 0.5;
    let text_c = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let profile = app.state.active_profile().cloned();
    let name = profile
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".into());
    let width = ui.available_width();
    let r = ui.allocate(vec2(width, 58.0));
    let fill = if dark { Color::white(0.045) } else { Color::black(0.035) };
    let stroke = blocks::inset_stroke(ui);
    let avatar = Rect::from_center_size(vec2(r.min.x + 32.0, r.center().y), Vec2::splat(38.0));
    let initial_l = ui.layout_text(&initial, &TextStyle::new(15.0).weight(Weight::Bold));
    let name_l = fit_text(
        ui,
        &name,
        &TextStyle::new(15.0).weight(Weight::Semibold),
        (width - 180.0).max(80.0),
    );
    let mode_l = ui.layout_text(
        Experience::localized_labels()[app.state.experience.index()],
        &TextStyle::new(12.0),
    );
    let id = ui.make_id("settings-profile");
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
        node.label(label);
    }
    {
        let mut p = ui.painter();
        p.fill(r, 16.0, fill);
        p.stroke(r.shrink(0.75), 16.0, 1.0, stroke);
        p.fill(avatar, Corner::Capsule, accent.lerp(Color::hex(0x7C3AED), 0.35));
        p.text_centered(avatar, &initial_l, Color::WHITE, 1.0);
        let tx = r.min.x + 62.0;
        let total = name_l.size.y + 1.0 + mode_l.size.y;
        let top = r.center().y - total * 0.5;
        p.text(vec2(tx, top), &name_l, text_c);
        p.text(
            vec2(tx, top + name_l.size.y + 1.0),
            &mode_l,
            secondary.fade(0.88),
        );
        p.icon(
            vec2(r.max.x - 22.0, r.center().y),
            14.0,
            Icon::ChevronsUpDown,
            secondary.fade(0.75),
        );
    }
    ui.focus_ring(id, r, Corner::Radius(16.0));
    if resp.clicked {
        app.profile_sheet_open = true;
        ui.ctx.request_relayout();
    }
}

/// Compact heading used on narrow windows.
fn header(ui: &mut Ui, ink: BackgroundInk) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 54.0));
    let title = ui.layout_text(tr("Настройки", "Settings"), &TextStyle::new(30.0).weight(Weight::Bold));
    let subtitle = ui.layout_text(
        &format!(
            "{} · {}",
            Experience::localized_labels()[0],
            tr("оформление, фон, профиль и приложение", "appearance, background, profile and app")
        ),
        &TextStyle::new(13.5),
    );
    let total = title.size.y + 1.0 + subtitle.size.y;
    let top = rect.center().y - total * 0.5;
    let mut p = ui.painter();
    p.text(vec2(rect.min.x, top), &title, ink.primary);
    p.text(
        vec2(rect.min.x + 1.0, top + title.size.y + 1.0),
        &subtitle,
        ink.secondary.fade(0.92),
    );
}

/// Horizontal category chips on narrow windows.
fn category_strip(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    ScrollArea::horizontal()
        .id("settings-cats-h")
        .height(42.0)
        .show(ui, |ui| {
            ui.spacing = 8.0;
            let accent = ui.ctx.theme.accent;
            let dark = ui.surface.darkness() > 0.5;
            let text_c = ui.surface.text_color();
            let secondary = ui.surface.secondary_color();
            for (i, (_, icon, _color)) in CATEGORIES.iter().enumerate() {
                let label = category_label(i);
                let enabled = i != 3 || app.is_pro();
                if !enabled && app.settings_section == i {
                    app.settings_section = 0;
                }
                let selected = app.settings_section == i;
                let l = ui.layout_text(label, &TextStyle::new(13.0).weight(Weight::Semibold));
                let w = l.size.x + 50.0;
                let r = ui.allocate(vec2(w, 36.0));
                let id = ui.make_id(("settings-chip", i));
                let resp = ui.interact(id, r, Sense::Click);
                if resp.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                ui.ctx.focusable(id);
                if let Some(node) = ui.access(id, Role::Tab, r) {
                    node.label(label).selected(selected);
                }
                let pop = ui
                    .ctx
                    .animate_bool(id.with("on"), selected, Tuning::new(0.42, 0.58));
                let on = pop.clamp(0.0, 1.0);
                let rest = if dark { Color::white(0.07) } else { Color::black(0.05) };
                let active = accent.alpha(if dark { 0.82 } else { 0.88 });
                let fill = rest.lerp(active, on);
                let fg = text_c
                    .fade(if enabled { 1.0 } else { 0.42 })
                    .lerp(Color::WHITE, on);
                let stroke = blocks::inset_stroke(ui);
                let icon_c = secondary
                    .fade(if enabled { 1.0 } else { 0.5 })
                    .lerp(Color::WHITE, on);
                let scale = 1.0 + (pop - 1.0).clamp(-0.25, 0.25) * 0.14;
                let mut p = ui.painter();
                p.fill(r, 12.0, fill);
                p.stroke(r.shrink(0.5), 12.0, 1.0, stroke.fade(1.0 - on));
                p.icon(
                    vec2(r.min.x + 21.0, r.center().y),
                    15.0 * scale,
                    *icon,
                    icon_c,
                );
                p.text(
                    vec2(r.min.x + 36.0, r.center().y - l.size.y * 0.5),
                    &l,
                    fg,
                );
                drop(p);
                ui.focus_ring(id, r, Corner::Radius(12.0));
                if resp.clicked && enabled && app.settings_section != i {
                    app.settings_section = i;
                    ui.ctx.set(Id::new("settings-section"), Spring::new(0.0));
                    ui.ctx.request_relayout();
                }
            }
        });
    let _ = width;
}

/// The right column with the heading and the grouped cards of the current
/// category.
fn detail_column(
    ui: &mut Ui,
    app: &mut Mecta,
    ink: BackgroundInk,
    compact: bool,
    _pane_width: Option<f32>,
) {
    let section = app.settings_section.min(CATEGORIES.len() - 1);
    let appear = ui.ctx.animate(Id::new("settings-section"), 1.0, Tuning::new(0.44, 0.62));
    let k = appear.clamp(0.0, 1.0);
    ui.opacity *= k * k * (3.0 - 2.0 * k);
    let dy = (1.0 - k) * 12.0;
    ui.space(dy.max(0.0) * 0.5);
    ui.spacing = 14.0;
    let max_w = 760.0_f32;
    ui.with_max_width(max_w, |ui| {
        // Category heading, 30pt bold like a macOS pane title.
        if !compact {
            let label = category_label(section);
            let title = ui.layout_text(label, &TextStyle::new(30.0).weight(Weight::Bold));
            let r = ui.allocate(vec2(ui.available_width(), title.size.y + 4.0));
            ui.painter().text(
                vec2(r.min.x, r.center().y - title.size.y * 0.5),
                &title,
                ink.primary,
            );
        }
        match section {
            0 => look_cards(ui, app),
            1 => background_cards(ui, app),
            2 => profile_cards(ui, app),
            3 => connection_cards(ui, app),
            4 => about_cards(ui, app),
            5 => authors_cards(ui),
            _ => reset_cards(ui, app),
        }
    });
}


/// A rounded grouped card with a known height. Keeps the liquid glass
/// material while matching the inset grouped-list look of macOS settings.
fn grouped<R>(
    ui: &mut Ui,
    key: impl std::hash::Hash,
    height: f32,
    f: impl FnOnce(&mut Ui) -> R,
) -> R {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, height));
    let pad = vec2(16.0, 6.0);
    let inner = rect.shrink2(pad);
    let surface = {
        let id = ui.make_id(("settings-group", &key));
        let mut glass = Glass::new(rect, 22.0, Material::THICK);
        // Keep the glass slightly quieter than the hero panels.
        glass.brightness = (glass.brightness + 0.01).min(1.0);
        let a = ui.ctx.prepare_glass(id, &mut glass, false);
        ui.painter().glass(&glass);
        a.surface()
    };
    ui.in_rect(("settings-group-body", key), inner, |ui| {
        ui.surface = surface;
        ui.spacing = 0.0;
        f(ui)
    })
}

/// Height of a category header above a grouped card, e.g. "Theme".
fn group_caption(ui: &mut Ui, title: &str) {
    let width = ui.available_width();
    let l = ui.layout_text(title, &TextStyle::new(13.5).weight(Weight::Semibold));
    let r = ui.allocate(vec2(width, l.size.y + 4.0));
    let c = ui.surface.secondary_color();
    ui.painter().text(
        vec2(r.min.x + 4.0, r.center().y - l.size.y * 0.5),
        &l,
        c,
    );
}

/// Hairline between rows of a grouped card, starting at the text column.
fn group_divider(ui: &mut Ui, inset: f32) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 1.0));
    let c = blocks::inset_stroke(ui);
    let line = Rect::from_min_size(vec2(r.min.x + inset, r.min.y), vec2((w - inset).max(0.0), 1.0));
    ui.painter().fill(line, Corner::Capsule, c);
}

// ---------------------------------------------------------------------------
// Appearance
// ---------------------------------------------------------------------------

fn look_cards(ui: &mut Ui, app: &mut Mecta) {
    // Theme previews: Auto / Light / Dark.
    group_caption(ui, tr("Оформление", "Appearance"));
    let preview_h = 112.0;
    grouped(ui, "look-theme", preview_h, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, preview_h - 12.0));
        let label = ui.layout_text(
            tr("Тема", "Theme"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - label.size.y * 0.5 - 8.0),
            &label,
            text_c,
        );
        let hint = ui.layout_text(
            tr("Тёмное или светлое стекло", "Dark or light glass"),
            &TextStyle::new(11.5),
        );
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y + 10.0),
            &hint,
            secondary.fade(0.85),
        );
        // Three macOS-like previews on the right.
        let thumb_w = 86.0;
        let thumb_h = 56.0;
        let gap = 10.0;
        let total = thumb_w * 3.0 + gap * 2.0;
        let start_x = row.max.x - total;
        let accent = ui.ctx.theme.accent;
        let current = app.state.prefs.dark;
        // Auto follows the system; here we show the current appearance state
        // and label the middle card with the active one.
        let options = [
            (tr("Авто", "Auto"), None),
            (tr("Светлая", "Light"), Some(false)),
            (tr("Тёмная", "Dark"), Some(true)),
        ];
        for (i, (name, value)) in options.iter().enumerate() {
            let x = start_x + i as f32 * (thumb_w + gap);
            let r = Rect::from_min_size(vec2(x, row.min.y + 4.0), vec2(thumb_w, thumb_h));
            let selected = match value {
                None => false,
                Some(v) => *v == current,
            };
            let id = ui.make_id(("theme-option", i));
            let resp = ui.interact(id, r.expand(2.0), Sense::Click);
            if resp.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            ui.ctx.focusable(id);
            if let Some(node) = ui.access(id, Role::RadioButton, r.expand2(vec2(0.0, 10.0))) {
                node.label(accent_name_at(i)).selected(selected);
            }
            let hover = ui.ctx.animate_bool(id.with("hover"), resp.hovered, Tuning::SNAP);
            let dark_thumb = match value {
                Some(v) => *v,
                None => current,
            };
            {
                let mut p = ui.painter();
                // Mini window preview.
                let bg = if dark_thumb {
                    Color::hex(0x1B1B22)
                } else {
                    Color::hex(0xF3F3F7)
                };
                p.fill(r, 11.0, bg);
                let side = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(22.0, thumb_h - 10.0));
                p.fill(
                    side,
                    6.0,
                    if dark_thumb {
                        Color::white(0.10)
                    } else {
                        Color::white(0.85)
                    },
                );
                let main = Rect::from_min_size(r.min + vec2(31.0, 5.0), vec2(thumb_w - 36.0, thumb_h - 10.0));
                p.fill(
                    main,
                    6.0,
                    if dark_thumb {
                        Color::white(0.08)
                    } else {
                        Color::hex(0xE3E3EA)
                    },
                );
                p.fill(
                    Rect::from_min_size(main.min + vec2(5.0, 5.0), vec2(24.0, 6.0)),
                    Corner::Capsule,
                    accent.lerp(Color::WHITE, if dark_thumb { 0.1 } else { 0.0 }),
                );
                p.fill(
                    Rect::from_min_size(main.min + vec2(5.0, 15.0), vec2(34.0, 4.0)),
                    Corner::Capsule,
                    if dark_thumb {
                        Color::white(0.18)
                    } else {
                        Color::black(0.12)
                    },
                );
                p.fill(
                    Rect::from_min_size(main.min + vec2(5.0, 23.0), vec2(28.0, 4.0)),
                    Corner::Capsule,
                    if dark_thumb {
                        Color::white(0.12)
                    } else {
                        Color::black(0.08)
                    },
                );
                if selected {
                    p.stroke(r.expand(2.5), 13.0, 2.5, accent);
                } else if hover > 0.01 {
                    p.stroke(r.expand(1.0), 12.0, 1.2, Color::white(0.5 * hover));
                }
            }
            let ll = ui.layout_text(
                name,
                &TextStyle::new(11.5).weight(if selected { Weight::Semibold } else { Weight::Medium }),
            );
            ui.painter().text(
                vec2(r.center().x - ll.size.x * 0.5, r.max.y + 6.0),
                &ll,
                if selected { accent } else { secondary },
            );
            if resp.clicked {
                // Auto follows the current appearance; picking Light/Dark
                // switches explicitly. In all cases the result is stored.
                if let Some(v) = value {
                    if app.state.prefs.dark != *v {
                        app.state.prefs.dark = *v;
                        ui.ctx.request_relayout();
                    }
                }
            }
        }
    });

    // Interface language.
    group_caption(ui, tr("Язык", "Language"));
    let language_h = 74.0;
    grouped(ui, "look-language", language_h, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, language_h - 12.0));
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let label = ui.layout_text(
            tr("Язык интерфейса", "Interface language"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - label.size.y * 0.5),
            &label,
            text_c,
        );
        let ctl_w = 196.0_f32.min((width - label.size.x - 40.0).max(150.0));
        let ctl = Rect::from_min_size(
            vec2(row.max.x - ctl_w, row.center().y - 17.0),
            vec2(ctl_w, 34.0),
        );
        let mut idx = app.state.prefs.language.index();
        let resp = ui.in_rect("settings-language", ctl, |ui| {
            ui.add(Segmented::new(&mut idx, &Language::LABELS).width(ctl_w))
        });
        if resp.changed() {
            let language = Language::from_index(idx);
            if app.state.prefs.language != language {
                app.state.prefs.language = language;
                i18n::set(language);
                app.state.save();
                ui.ctx.request_relayout();
            }
        }
        let _ = secondary;
    });

    // Navigation placement: bottom dock or vertical tabs.
    group_caption(ui, tr("Навигация", "Navigation"));
    let nav_h = 74.0;
    grouped(ui, "look-nav-layout", nav_h, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, nav_h - 12.0));
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let label = ui.layout_text(
            tr("Расположение вкладок", "Tab placement"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
        let hint = ui.layout_text(
            tr("Док снизу или вертикальные вкладки слева", "Bottom dock or vertical tabs on the left"),
            &TextStyle::new(11.5),
        );
        let text_h = label.size.y + 2.0 + hint.size.y;
        let top = row.center().y - text_h * 0.5;
        {
            let mut p = ui.painter();
            p.text(vec2(row.min.x + 2.0, top), &label, text_c);
            p.text(
                vec2(row.min.x + 2.0, top + label.size.y + 2.0),
                &hint,
                secondary.fade(0.85),
            );
        }
        let ctl_w = 196.0_f32.min((width - label.size.x - 40.0).max(150.0));
        let ctl = Rect::from_min_size(
            vec2(row.max.x - ctl_w, row.center().y - 17.0),
            vec2(ctl_w, 34.0),
        );
        let mut idx = app.state.prefs.nav_layout.index();
        let resp = ui.in_rect("settings-nav-layout-control", ctl, |ui| {
            ui.add(Segmented::new(&mut idx, &NavLayout::localized_labels()).width(ctl_w))
        });
        if resp.changed() {
            let layout = NavLayout::from_index(idx);
            if app.state.prefs.nav_layout != layout {
                app.state.prefs.nav_layout = layout;
                ui.ctx.request_relayout();
            }
        }
    });

    // Accent color row.
    group_caption(ui, tr("Акцентный цвет", "Accent color"));
    let height = 92.0;
    grouped(ui, "look-accent", height, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, height - 12.0));
        let label = ui.layout_text(tr("Цвет", "Color"), &TextStyle::new(14.0).weight(Weight::Medium));
        let text_c = ui.surface.text_color();
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - label.size.y * 0.5),
            &label,
            text_c,
        );
        let swatch_size = 24.0;
        let gap = 9.0;
        let n = ACCENTS.len() as f32;
        let total = swatch_size * n + gap * (n - 1.0);
        let start_x = row.max.x - total;
        let mut chosen = None;
        for (i, (color, _name)) in ACCENTS.iter().enumerate() {
            let r = Rect::from_min_size(
                vec2(start_x + i as f32 * (swatch_size + gap), row.center().y - swatch_size * 0.5),
                Vec2::splat(swatch_size),
            );
            let id = ui.make_id(("settings-accent", i));
            let resp = ui.interact(id, r, Sense::Click);
            if resp.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            ui.ctx.focusable(id);
            let selected = app.state.prefs.accent == i;
            if let Some(node) = ui.access(id, Role::RadioButton, r) {
                node.label(accent_name_at(i)).selected(selected);
            }
            let light = color.luma() > 0.62;
            let check = if light { Color::black(0.72) } else { Color::WHITE };
            {
                let mut p = ui.painter();
                p.fill(r, Corner::Capsule, *color);
                p.stroke(r, Corner::Capsule, 1.0, Color::black(0.16));
                if selected {
                    p.icon(r.center(), 14.0, Icon::Check, check);
                }
            }
            if selected {
                chosen = Some((r, if light { Color::black(0.38) } else { color.lerp(Color::WHITE, 0.16) }));
            }
            if resp.clicked {
                app.state.prefs.accent = i;
                ui.ctx.request_relayout();
            }
        }
        if let Some((r, ring_color)) = chosen {
            selection_ring(
                ui,
                Id::new("accent-selection"),
                r.expand(3.5),
                Corner::Capsule,
                ring_color,
            );
        }
    });

    // Live preview of the accent color.
    let preview_accent = 66.0;
    grouped(ui, "look-preview", preview_accent, |ui| {
        accent_preview(ui);
    });

    // Glass card.
    group_caption(ui, tr("Стекло", "Glass"));
    let glass_h = 112.0;
    grouped(ui, "look-glass", glass_h, |ui| {
        let accent = ui.ctx.theme.accent;
        let width = ui.available_width();
        let percent = (app.state.prefs.glass_tint.clamp(0.0, 1.0) * 100.0).round();
        let label = ui.layout_text(
            tr("Насыщенность стекла", "Glass intensity"),
            &TextStyle::new(13.0).weight(Weight::Semibold),
        );
        let value = ui.layout_text(
            &format!("{percent:.0}%"),
            &TextStyle::new(13.0).weight(Weight::Semibold),
        );
        let r = ui.allocate(vec2(width, label.size.y.max(value.size.y) + 6.0));
        let secondary = ui.surface.secondary_color();
        {
            let mut p = ui.painter();
            p.text(
                vec2(r.min.x + 1.0, r.center().y - label.size.y * 0.5),
                &label,
                secondary,
            );
            p.text(
                vec2(r.max.x - value.size.x, r.center().y - value.size.y * 0.5),
                &value,
                secondary,
            );
        }
        let sw = ui.available_width();
        let slider = ui.add(
            Slider::new(&mut app.state.prefs.glass_tint, 0.0..=1.0)
                .width(sw)
                .tint(accent),
        );
        ui.ctx.access_label(slider.id, tr("Насыщенность стекла", "Glass intensity"));
        ui.space(2.0);
        let secondary = ui.surface.secondary_color();
        ui.styled_text(
            tr("Плотнее — панели заметнее, прозрачнее — сильнее виден фон.", "Higher makes panels more visible, lower reveals more of the background."),
            TextStyle::new(12.0),
            secondary.fade(0.85),
        );
    });

    // Accessibility card with three quiet switches.
    group_caption(ui, tr("Доступность", "Accessibility"));
    let access_h = 184.0;
    grouped(ui, "look-access", access_h, |ui| {
        settings_toggle(
            ui,
            tr("Уменьшение прозрачности", "Reduce transparency"),
            tr("Панели становятся почти непрозрачными", "Panels become almost opaque"),
            &mut app.state.prefs.reduce_transparency,
        );
        group_divider(ui, 0.0);
        settings_toggle(
            ui,
            tr("Повышение контрастности", "Increase contrast"),
            tr("Заметнее границы и разделители", "Stronger borders and dividers"),
            &mut app.state.prefs.increase_contrast,
        );
        group_divider(ui, 0.0);
        settings_toggle(
            ui,
            tr("Уменьшение движения", "Reduce motion"),
            tr("Короткие переходы без пружин", "Short transitions without springs"),
            &mut app.state.prefs.reduce_motion,
        );
    });
}

/// One macOS-like switch row with a title, a quiet subtitle and the switch.
fn settings_toggle(ui: &mut Ui, title: &str, subtitle: &str, value: &mut bool) {
    let width = ui.available_width();
    let r = ui.allocate(vec2(width, 56.0));
    let text_c = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let title_l = fit_text(
        ui,
        title,
        &TextStyle::new(13.5).weight(Weight::Semibold),
        (width - 80.0).max(80.0),
    );
    let sub_l = fit_text(
        ui,
        subtitle,
        &TextStyle::new(11.5),
        (width - 80.0).max(80.0),
    );
    let total = title_l.size.y + 2.0 + sub_l.size.y;
    let top = r.center().y - total * 0.5;
    {
        let mut p = ui.painter();
        p.text(vec2(r.min.x + 1.0, top), &title_l, text_c);
        p.text(
            vec2(r.min.x + 1.0, top + title_l.size.y + 2.0),
            &sub_l,
            secondary.fade(0.90),
        );
    }
    let tr = Rect::from_min_size(
        vec2(r.max.x - 62.0, r.center().y - 17.0),
        vec2(62.0, 34.0),
    );
    let accent = ui.ctx.theme.accent;
    ui.in_rect(("settings-toggle", title), tr, |ui| {
        let resp = ui.add(Toggle::new(value).tint(accent));
        ui.ctx.access_label(resp.id, title);
    });
}

/// A quiet inset strip with a sample button, switch and slider in the
/// current accent color.
fn accent_preview(ui: &mut Ui) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 44.0));
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let accent = ui.ctx.theme.accent;
    let dark = ui.surface.darkness() > 0.5;
    let label = ui.layout_text(tr("Кнопка", "Button"), &TextStyle::new(12.0).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.fill(r, 14.0, fill);
    p.stroke(r, 14.0, 1.0, stroke);
    let cy = r.center().y;

    let btn = Rect::from_min_size(vec2(r.min.x + 12.0, cy - 13.0), vec2(78.0, 26.0));
    p.shadow(
        btn.translate(vec2(0.0, 2.0)),
        Corner::Capsule,
        7.0,
        accent.alpha(0.35),
    );
    p.fill(btn, Corner::Capsule, accent);
    p.stroke(btn, Corner::Capsule, 1.0, Color::white(0.26));
    p.text_centered(btn, &label, Color::WHITE, 1.0);

    let track = Rect::from_min_size(vec2(btn.max.x + 12.0, cy - 10.0), vec2(36.0, 20.0));
    p.fill(track, Corner::Capsule, accent);
    let knob = Rect::from_center_size(vec2(track.max.x - 10.0, cy), Vec2::splat(16.0));
    p.fill(knob, Corner::Capsule, Color::WHITE);

    let left = track.max.x + 14.0;
    let right = r.max.x - 16.0;
    if right - left > 40.0 {
        let mid = (left + right) * 0.5;
        let bar = Rect::from_min_size(vec2(left, cy - 3.0), vec2(right - left, 6.0));
        p.fill(
            bar,
            Corner::Capsule,
            if dark { Color::white(0.14) } else { Color::black(0.10) },
        );
        let mut on = bar;
        on.max.x = mid;
        p.fill(on, Corner::Capsule, accent);
        let thumb = Rect::from_center_size(vec2(mid, cy), vec2(20.0, 16.0));
        p.shadow(
            thumb.translate(vec2(0.0, 1.5)),
            Corner::Capsule,
            5.0,
            Color::black(0.25),
        );
        p.fill(thumb, Corner::Capsule, Color::WHITE);
    }
}

// ---------------------------------------------------------------------------
// Background
// ---------------------------------------------------------------------------

fn background_cards(ui: &mut Ui, app: &mut Mecta) {
    group_caption(ui, tr("Фон окна", "Window background"));
    let well_h = 150.0;
    let card_h = well_h + 68.0;
    grouped(ui, "bg-card", card_h, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, 44.0));
        let label = ui.layout_text(tr("Режим", "Mode"), &TextStyle::new(14.0).weight(Weight::Medium));
        let text_c = ui.surface.text_color();
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - label.size.y * 0.5),
            &label,
            text_c,
        );
        let id = ui.next_id();
        if let Some(n) = ui.access(id, Role::Label, row) {
            n.label(tr("Оформление фона", "Background style"));
        }
        let ctl_w = 330.0_f32.min((width - 90.0).max(180.0));
        let ctl = Rect::from_min_size(
            vec2(row.max.x - ctl_w, row.center().y - 17.0),
            vec2(ctl_w, 34.0),
        );
        let mut mode = app.state.prefs.background.index();
        let resp = ui.in_rect(id.with("bg-mode"), ctl, |ui| {
            let labels = BackgroundMode::localized_labels();
            ui.add(Segmented::new(&mut mode, &labels).width(ctl_w))
        });
        if resp.changed() {
            app.state.prefs.background = BackgroundMode::from_index(mode);
        }
        ui.space(6.0);
        let background = app.state.prefs.background;
        let well = ui.allocate(vec2(ui.available_width(), well_h - 12.0));
        let fill = blocks::inset_fill(ui);
        let stroke = blocks::inset_stroke(ui);
        {
            let mut p = ui.painter();
            p.fill(well, 16.0, fill);
            p.stroke(well, 16.0, 1.0, stroke);
        }
        ui.in_rect(("bg-well", background.index()), well.shrink2(vec2(14.0, 10.0)), |ui| {
            ui.spacing = 8.0;
            match background {
                BackgroundMode::Gradient => gradient_options(ui, app),
                BackgroundMode::Solid => solid_options(ui, app),
                BackgroundMode::Photo => photo_options(ui, app),
            }
        });
    });
}

/// Two color wells and ready-made gradients.
fn gradient_options(ui: &mut Ui, app: &mut Mecta) {
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        let prefs = &mut app.state.prefs;
        let mut from = Color::hex(prefs.gradient_from & 0x00FF_FFFF);
        if color_well(ui, &mut from, tr("Начальный цвет градиента", "Gradient start color")) {
            prefs.gradient_from = from.to_hex() & 0x00FF_FFFF;
        }
        hex_label(ui, from);
        let c = ui.surface.secondary_color();
        let r = ui.allocate(vec2(14.0, 20.0));
        ui.painter().icon(r.center(), 14.0, Icon::ChevronRight, c);
        let mut to = Color::hex(prefs.gradient_to & 0x00FF_FFFF);
        if color_well(ui, &mut to, tr("Конечный цвет градиента", "Gradient end color")) {
            prefs.gradient_to = to.to_hex() & 0x00FF_FFFF;
        }
        hex_label(ui, to);
    });
    ui.horizontal(|ui| {
        ui.spacing = 6.0;
        let mut chosen = None;
        for preset in &GRADIENTS {
            let selected = app.state.prefs.gradient_from == preset.from
                && app.state.prefs.gradient_to == preset.to;
            let (chip, clicked) = gradient_chip(ui, preset.from, preset.to, preset.localized_name(), selected);
            if clicked {
                app.state.prefs.gradient_from = preset.from;
                app.state.prefs.gradient_to = preset.to;
            }
            if selected {
                chosen = Some(chip);
            }
        }
        if let Some(chip) = chosen {
            let ring = ui.surface.text_color();
            selection_ring(
                ui,
                Id::new("gradient-selection"),
                chip.expand(3.0),
                Corner::Radius(11.0),
                ring,
            );
        }
    });
    let secondary = ui.surface.secondary_color();
    ui.styled_text(
        tr("Нажмите на цветной образец, чтобы выбрать свой оттенок.", "Click a color sample to pick your own shade."),
        TextStyle::new(12.0),
        secondary.fade(0.9),
    );
}

/// One color well with its hex code.
fn hex_label(ui: &mut Ui, color: Color) {
    let text = format!("#{:06X}", color.to_hex());
    let style = TextStyle::new(12.0).weight(Weight::Semibold);
    let layout = ui.layout_text(&text, &style);
    let r = ui.allocate(layout.size);
    let c = ui.surface.secondary_color();
    ui.painter().text(r.min, &layout, c);
}

/// A single color well plus quick solid colors.
fn solid_options(ui: &mut Ui, app: &mut Mecta) {
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        let prefs = &mut app.state.prefs;
        let mut solid = Color::hex(prefs.solid_color & 0x00FF_FFFF);
        if color_well(ui, &mut solid, tr("Цвет фона", "Background color")) {
            prefs.solid_color = solid.to_hex() & 0x00FF_FFFF;
            prefs.solid_auto = false;
        }
        hex_label(ui, solid);
    });
    ui.horizontal(|ui| {
        ui.spacing = 7.0;
        let mut chosen = None;
        for preset in &SOLIDS {
            let selected = !app.state.prefs.solid_auto && app.state.prefs.solid_color == preset.color;
            let color = Color::hex(preset.color);
            let (rect, clicked) = swatch(ui, color, preset.localized_name(), selected);
            if clicked {
                app.state.prefs.solid_color = preset.color;
                app.state.prefs.solid_auto = false;
            }
            if selected {
                let ring = if color.luma() > 0.62 {
                    Color::black(0.38)
                } else {
                    color.lerp(Color::WHITE, 0.16)
                };
                chosen = Some((rect, ring));
            }
        }
        if let Some((rect, ring)) = chosen {
            selection_ring(
                ui,
                Id::new("solid-selection"),
                rect.expand(3.5),
                Corner::Capsule,
                ring,
            );
        }
    });
    let secondary = ui.surface.secondary_color();
    ui.styled_text(
        tr("Ровный цвет по всей площади — стекло добавляет ему глубину.", "One solid color across the window — glass adds depth."),
        TextStyle::new(12.0),
        secondary.fade(0.9),
    );
}

/// Photo picker with the current file name and a remove button.
fn photo_options(ui: &mut Ui, app: &mut Mecta) {
    let had_path = !app.state.prefs.background_photo.trim().is_empty();
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        if ui
            .add(GlassButton::new(tr("Выбрать фото…", "Choose photo…")).icon(Icon::Folder).small())
            .clicked()
        {
            app.pick_photo(ui.ctx);
        }
        if had_path
            && ui
                .add(
                    GlassButton::new(tr("Убрать", "Remove"))
                        .icon(Icon::Trash)
                        .tinted(Color::RED)
                        .small(),
                )
                .clicked()
        {
            app.clear_photo(ui.ctx);
        }
    });

    let has_path = !app.state.prefs.background_photo.trim().is_empty();
    let info = app.photo.as_ref().map(|photo| {
        let name = photo
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| photo.path.display().to_string());
        (name, photo.width, photo.height)
    });
    let error = app.photo_error.clone();
    let width = ui.available_width();
    let secondary = ui.surface.secondary_color();
    let text_color = ui.surface.text_color();
    let danger = blocks::danger_color(ui);

    if let Some((name, w, h)) = info {
        let line = if i18n::is_english() { format!("Current: {name} · {w}×{h}") } else { format!("Сейчас: {name} · {w}×{h}") };
        let style = TextStyle::new(13.0).weight(Weight::Medium);
        let layout = fit_text(ui, &line, &style, width - 24.0);
        let r = ui.allocate(layout.size);
        {
            let mut p = ui.painter();
            let icon = Rect::from_center_size(
                vec2(r.min.x + 8.0, r.center().y),
                Vec2::splat(16.0),
            );
            p.icon(icon.center(), 14.0, Icon::Check, Color::GREEN);
            p.text(
                vec2(r.min.x + 22.0, r.center().y - layout.size.y * 0.5),
                &layout,
                text_color,
            );
        }
        ui.styled_text(
            tr("Фото заполняет окно без искажений. Другой файл можно перетащить в окно.", "The photo fills the window without distortion. You can drop another file onto the window."),
            TextStyle::new(12.0),
            secondary.fade(0.9),
        );
    } else if let Some(err) = error {
        let line = if i18n::is_english() { format!("Could not open the photo: {}.", short(&err, 120)) } else { format!("Не удалось открыть фото: {}.", short(&err, 120)) };
        ui.styled_text(&line, TextStyle::new(12.0).weight(Weight::Medium), danger);
        ui.styled_text(
            tr("Выберите другой файл или перетащите изображение в окно. Пока показан градиент.", "Choose another file or drop an image onto the window. The gradient is shown for now."),
            TextStyle::new(12.0),
            secondary.fade(0.9),
        );
    } else if has_path {
        ui.styled_text(
            tr("Фото не найдено. Выберите файл заново или перетащите изображение в окно — пока показан градиент.", "Photo not found. Choose the file again or drop an image onto the window — the gradient is shown for now."),
            TextStyle::new(12.0),
            secondary.fade(0.9),
        );
    } else {
        ui.styled_text(
            tr("Фото пока не выбрано — показан градиент. PNG, JPEG, WebP, GIF и BMP; файл можно перетащить в окно.", "No photo selected — the gradient is shown. PNG, JPEG, WebP, GIF and BMP; you can drop a file onto the window."),
            TextStyle::new(12.0),
            secondary.fade(0.9),
        );
    }
}

// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

fn profile_cards(ui: &mut Ui, app: &mut Mecta) {
    // Mode card: switch between Simple and Pro.
    group_caption(ui, tr("Режим использования", "Usage mode"));
    let height = 132.0;
    grouped(ui, "profile-mode", height, |ui| {
        settings_toggle(
            ui,
            tr("Для профи", "Pro mode"),
            tr("Движок, режим подключения, порт и DNS вместо одного переключателя", "Engine, connection mode, port and DNS instead of a single switch"),
            &mut app.pro_mode_toggle,
        );
        group_divider(ui, 0.0);
        let width = ui.available_width();
        let secondary = ui.surface.secondary_color();
        let details = match app.state.experience {
            Experience::Simple => {
                tr("Простой: на главной остаются ссылка и переключатель. Всё остальное Mecta выберет сама.", "Simple: Home keeps just the link and the switch. Mecta picks everything else.")
            }
            Experience::Pro => {
                tr("Для профи: на главной доступны движок, режим и сервер, а в настройках — DNS и порт.", "Pro: Home exposes engine, mode and server, while Settings add DNS and port.")
            }
        };
        let l = ui.layout_text(details, &TextStyle::new(12.0).wrap(width - 4.0));
        let r = ui.allocate(vec2(width, 44.0));
        ui.painter().text(
            vec2(r.min.x + 2.0, r.center().y - l.size.y * 0.5),
            &l,
            secondary.fade(0.9),
        );
    });

    // Current profile name.
    group_caption(ui, tr("Текущий профиль", "Current profile"));
    let name_h = 94.0;
    grouped(ui, "profile-name", name_h, |ui| {
        let width = ui.available_width();
        let label = ui.layout_text(tr("Название", "Name"), &TextStyle::new(13.0).weight(Weight::Semibold));
        let secondary = ui.surface.secondary_color();
        let lr = ui.allocate(vec2(width, label.size.y + 4.0));
        ui.painter().text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
        let btn_w = 104.0;
        let field_w = (width - btn_w - 10.0).max(120.0);
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            let resp = ui.add(
                TextEdit::new(&mut app.profile_name_draft)
                    .icon(Icon::User)
                    .hint(tr("Название профиля", "Profile name"))
                    .width(field_w),
            );
            if resp.changed() {
                changed = true;
            }
            if ui.add(GlassButton::new(tr("Сохранить", "Save")).width(btn_w)).clicked() {
                changed = true;
            }
        });
        if changed
            && !app.profile_name_draft.trim().is_empty()
            && app.profile_name_draft.trim() != profile_name(app)
        {
            app.rename_profile(ui.ctx, &app.profile_name_draft.clone());
        }
        let _ = secondary;
    });

    // All profiles and switching.
    group_caption(ui, tr("Профили на этом компьютере", "Profiles on this computer"));
    let profiles = app.state.profiles.clone();
    let active = app.state.active_profile;
    let rows = profiles.len().min(4) as f32;
    let list_h = 44.0 + rows * 50.0 + 46.0;
    grouped(ui, "profile-list", list_h.max(140.0), |ui| {
        let width = ui.available_width();
        for profile in profiles.iter().take(4) {
            let is_active = profile.id == active;
            let r = ui.allocate(vec2(width, 46.0));
            let id = ui.make_id(("settings-profile-row", profile.id));
            let resp = ui.interact(id, r, Sense::Click);
            if resp.hovered && !is_active {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if let Some(node) = ui.access(id, Role::RadioButton, r) {
                node.label(profile.name.clone()).selected(is_active);
            }
            let accent = ui.ctx.theme.accent;
            let text_c = ui.surface.text_color();
            let secondary = ui.surface.secondary_color();
            let initial = profile
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".into());
            let avatar = Rect::from_center_size(vec2(r.min.x + 16.0, r.center().y), Vec2::splat(28.0));
            let initial_l = ui.layout_text(&initial, &TextStyle::new(12.5).weight(Weight::Bold));
            let name_l = fit_text(
                ui,
                &profile.name,
                &TextStyle::new(13.5).weight(Weight::Semibold),
                (width - 110.0).max(60.0),
            );
            let detail_l = ui.layout_text(
                &if i18n::is_english() { format!("Subscriptions: {}", profile.subscriptions.len()) } else { format!("Подписок: {}", profile.subscriptions.len()) },
                &TextStyle::new(11.5),
            );
            let hint = ui.layout_text(tr("Перейти", "Switch"), &TextStyle::new(11.5).weight(Weight::Medium));
            {
                let mut p = ui.painter();
                if is_active {
                    p.fill(r, 10.0, accent.alpha(0.12));
                }
                p.fill(
                    avatar,
                    Corner::Capsule,
                    accent.lerp(Color::hex(0x7C3AED), if is_active { 0.25 } else { 0.52 }),
                );
                p.text_centered(avatar, &initial_l, Color::WHITE, 1.0);
                let tx = r.min.x + 38.0;
                p.text(vec2(tx, r.center().y - name_l.size.y + 1.0), &name_l, text_c);
                p.text(vec2(tx, r.center().y + 3.0), &detail_l, secondary.fade(0.85));
                if is_active {
                    let check = Rect::from_center_size(
                        vec2(r.max.x - 18.0, r.center().y),
                        Vec2::splat(20.0),
                    );
                    p.fill(check, Corner::Capsule, accent);
                    p.icon(check.center(), 12.0, Icon::Check, Color::WHITE);
                } else {
                    p.text(
                        vec2(r.max.x - hint.size.x - 4.0, r.center().y - hint.size.y * 0.5),
                        &hint,
                        accent,
                    );
                }
            }
            if resp.clicked && !is_active {
                app.profile_switch_request = Some(profile.id);
                ui.ctx.request_relayout();
            }
        }
        if profiles.len() > 4 {
            let more = ui.layout_text(
                &if i18n::is_english() { format!("{} more — open the switcher in the sidebar", profiles.len() - 4) } else { format!("Ещё {} — откройте переключатель в сайдбаре", profiles.len() - 4) },
                &TextStyle::new(11.5),
            );
            let r = ui.allocate(vec2(width, 22.0));
            let secondary = ui.surface.secondary_color();
            ui.painter().text(
                vec2(r.min.x + 2.0, r.center().y - more.size.y * 0.5),
                &more,
                secondary.fade(0.8),
            );
        }
        ui.separator();
        let width = ui.available_width();
        let btn_w = 148.0;
        let field_w = (width - btn_w - 8.0).max(120.0);
        let mut create = false;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            ui.add(
                TextEdit::new(&mut app.new_profile_name)
                    .hint(tr("Новый профиль", "New profile"))
                    .icon(Icon::Plus)
                    .width(field_w),
            );
            if ui
                .add(
                    GlassButton::new(tr("Создать", "Create"))
                        .icon(Icon::Plus)
                        .prominent()
                        .small()
                        .width(btn_w),
                )
                .clicked()
            {
                create = true;
            }
        });
        if create {
            app.profile_add_request = true;
            ui.ctx.request_relayout();
        }
    });
    let _ = active;
}

fn profile_name(app: &Mecta) -> String {
    app.state
        .active_profile()
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Connection (Pro only)
// ---------------------------------------------------------------------------

fn connection_cards(ui: &mut Ui, app: &mut Mecta) {
    if !app.is_pro() {
        return;
    }
    // Server/engine/mode summary card pointing to Home for the basics.
    group_caption(ui, tr("Подключение", "Connection"));
    let summary_h = 142.0;
    grouped(ui, "conn-summary", summary_h, |ui| {
        let width = ui.available_width();
        let engine = app.state.connection.engine;
        let mode = app.state.connection.mode;
        let row = ui.allocate(vec2(width, 42.0));
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let title = ui.layout_text(tr("Движок и режим", "Engine and mode"), &TextStyle::new(14.0).weight(Weight::Medium));
        let value = ui.layout_text(
            &format!("{} · {}", engine.label(), mode.label()),
            &TextStyle::new(12.5).weight(Weight::Semibold),
        );
        {
            let mut p = ui.painter();
            p.text(
                vec2(row.min.x + 2.0, row.center().y - title.size.y * 0.5),
                &title,
                text_c,
            );
            p.text(
                vec2(row.max.x - value.size.x, row.center().y - value.size.y * 0.5),
                &value,
                secondary,
            );
        }
        group_divider(ui, 0.0);
        // Engine segmented row.
        let mut eng = engine.index();
        if labeled_segmented_inline(ui, tr("Движок", "Engine"), &mut eng, &Engine::LABELS, 210.0) {
            app.state.connection.engine = Engine::from_index(eng);
            app.state.save();
        }
        group_divider(ui, 0.0);
        let mut md = mode.index();
        let mode_labels = ConnectionMode::localized_labels();
        if labeled_segmented_inline(ui, tr("Режим", "Mode"), &mut md, &mode_labels, 330.0) {
            app.state.connection.mode = ConnectionMode::from_index(md);
            app.state.save();
        }
    });

    // DNS card.
    group_caption(ui, "DNS");
    let dns_h = 156.0;
    grouped(ui, "conn-dns", dns_h, |ui| {
        let width = ui.available_width();
        let dark = ui.surface.darkness() > 0.5;
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let danger = blocks::danger_color(ui);
        let row = ui.allocate(vec2(width, 40.0));
        let title = ui.layout_text(tr("Сервер DNS", "DNS server"), &TextStyle::new(14.0).weight(Weight::Medium));
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - title.size.y * 0.5),
            &title,
            text_c,
        );
        let current = app.state.connection.dns;
        if current != DnsMode::Custom {
            let addr = ui.layout_text(
                &if i18n::is_english() { format!("via proxy · {}", app.state.connection.dns_server()) } else { format!("через прокси · {}", app.state.connection.dns_server()) },
                &TextStyle::new(11.5),
            );
            ui.painter().text(
                vec2(row.max.x - addr.size.x, row.center().y - addr.size.y * 0.5),
                &addr,
                secondary,
            );
        }
        ui.space(2.0);
        let mut idx = current.index();
        let sw = ui.available_width();
        let dns_labels = DnsMode::localized_labels();
        let seg = ui.add(Segmented::new(&mut idx, &dns_labels).width(sw));
        if seg.changed() {
            app.state.connection.dns = DnsMode::from_index(idx);
            app.dns_error = None;
            app.state.save();
            ui.ctx.request_relayout();
        }
        ui.space(8.0);
        if app.state.connection.dns == DnsMode::Custom {
            let custom_hint = tr("IP DNS-сервера, например 1.1.1.1", "DNS server IP, e.g. 1.1.1.1");
            let resp = ui.add(
                TextEdit::new(&mut app.state.connection.dns_custom)
                    .hint(custom_hint)
                    .icon(Icon::Link)
                    .width(ui.available_width()),
            );
            if resp.changed() {
                app.dns_error = None;
                app.state.save();
            }
            if app.dns_error.is_some() {
                ui.styled_text(
                    tr("Укажите IP DNS-сервера, например 1.1.1.1.", "Enter the DNS server IP, e.g. 1.1.1.1."),
                    TextStyle::new(12.0).weight(Weight::Medium),
                    danger,
                );
            } else {
                ui.styled_text(
                    tr("DNS-запросы уходят через выбранный сервер внутри туннеля.", "DNS queries go through the selected server inside the tunnel."),
                    TextStyle::new(12.0),
                    secondary.fade(0.88),
                );
            }
        } else {
            ui.styled_text(
                tr("DNS-запросы идут через прокси, чтобы не раскрывать локального провайдера. Работает в TUN-режиме на sing-box; для Xray используется системный DNS.", "DNS queries go through the proxy to hide your local provider. Works in TUN mode on sing-box; Xray uses the system DNS."),
                TextStyle::new(12.0).wrap(width - 2.0),
                secondary.fade(0.88),
            );
        }
        let _ = dark;
    });

    // Local proxy port.
    group_caption(ui, tr("Локальный прокси", "Local proxy"));
    let port_h = 104.0;
    grouped(ui, "conn-port", port_h, |ui| {
        let width = ui.available_width();
        let secondary = ui.surface.secondary_color();
        let danger = blocks::danger_color(ui);
        let label = ui.layout_text(
            tr("Порт", "Port"),
            &TextStyle::new(13.0).weight(Weight::Semibold),
        );
        let lr = ui.allocate(vec2(width, label.size.y + 4.0));
        ui.painter().text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
        let btn_w = 108.0;
        let field_w = (width - btn_w - 10.0).max(120.0);
        let mut apply = false;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            let resp = ui.add(
                TextEdit::new(&mut app.port_draft)
                    .hint("7890")
                    .icon(Icon::Sliders)
                    .width(field_w),
            );
            if resp.changed() {
                app.port_error = None;
            }
            if ui.add(GlassButton::new(tr("Применить", "Apply")).width(btn_w)).clicked() {
                apply = true;
            }
        });
        if apply {
            if app.commit_port_draft() {
                app.port_error = None;
                app.state.save();
                ui.ctx.request_relayout();
            } else {
                app.port_error = Some(tr("Порт должен быть числом от 1024 до 65534.", "Port must be a number from 1024 to 65534.").into());
                ui.ctx.request_relayout();
            }
        }
        if let Some(err) = &app.port_error {
            ui.styled_text(err, TextStyle::new(12.0).weight(Weight::Medium), danger);
        } else {
            let hint = if app.state.connection.engine == Engine::Xray {
                tr("Xray занимает port и port + 1 для SOCKS и HTTP.", "Xray uses port and port + 1 for SOCKS and HTTP.")
            } else {
                tr("Локальный SOCKS/HTTP-прокси на 127.0.0.1. TUN-режим использует порт только в «Смешанном».", "Local SOCKS/HTTP proxy on 127.0.0.1. TUN mode uses the port only in Mixed mode.")
            };
            ui.styled_text(hint, TextStyle::new(12.0).wrap(width - 2.0), secondary.fade(0.88));
        }
    });
}

/// Inline caption + segmented control on one row, used inside connection cards.
fn labeled_segmented_inline(
    ui: &mut Ui,
    title: &str,
    selected: &mut usize,
    labels: &[&str],
    max_width: f32,
) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 40.0));
    let l = ui.layout_text(title, &TextStyle::new(14.0).weight(Weight::Medium));
    let c = ui.surface.text_color();
    ui.painter().text(
        vec2(r.min.x + 2.0, r.center().y - l.size.y * 0.5),
        &l,
        c,
    );
    let room = (w - l.size.x - 20.0).max(160.0);
    let ctl_w = max_width.min(room);
    let ctl = Rect::from_min_size(
        vec2(r.max.x - ctl_w, r.center().y - 17.0),
        vec2(ctl_w, 34.0),
    );
    let resp = ui.in_rect(("inline-seg", title), ctl, |ui| {
        ui.add(Segmented::new(selected, labels).width(ctl_w))
    });
    resp.changed()
}

// ---------------------------------------------------------------------------
// About
// ---------------------------------------------------------------------------

fn authors_cards(ui: &mut Ui) {
    group_caption(ui, tr("Разработка", "Development"));
    grouped(ui, "authors-repository", 112.0, |ui| {
        let width = ui.available_width();
        let color = ui.surface.text_color();
        let title = ui.layout_text("IO-Lumi", &TextStyle::new(17.0).weight(Weight::Bold));
        let row = ui.allocate(vec2(width, title.size.y + 4.0));
        ui.painter().text(row.min, &title, color);
        ui.styled_text(tr("Репозиторий проекта", "Project repository"), TextStyle::new(13.0), ui.surface.secondary_color());
        ui.space(6.0);
        if ui.add(GlassButton::new(tr("Скопировать ссылку", "Copy link")).icon(Icon::Copy).small()).clicked() {
            ui.ctx.copy_text("https://github.com/IO-Lumi/Mecta");
            ui.ctx.toast(Some(Icon::Check), tr("Ссылка скопирована", "Link copied"));
        }
    });
}

fn about_cards(ui: &mut Ui, app: &mut Mecta) {
    group_caption(ui, "Mecta");
    let brand_h = 118.0;
    grouped(ui, "about-brand", brand_h, |ui| {
        about_brand(ui, app);
    });

    group_caption(ui, "HWID");
    grouped(ui, "about-hwid", 92.0, |ui| {
        match crate::subscription::hwid() {
            Ok(id) => {
                ui.styled_text(&id, TextStyle::new(13.0), ui.surface.text_color());
                ui.space(5.0);
                if ui.add(GlassButton::new(tr("Копировать HWID", "Copy HWID")).icon(Icon::Copy).small()).clicked() {
                    ui.ctx.copy_text(id);
                    ui.ctx.toast(Some(Icon::Check), tr("HWID скопирован", "HWID copied"));
                }
            }
            Err(err) => { ui.styled_text(&err, TextStyle::new(12.0), ui.surface.secondary_color()); }
        }
    });

    group_caption(ui, tr("Файл настроек", "Settings file"));
    let path = config_path().display().to_string();
    let file_h = 96.0;
    grouped(ui, "about-file", file_h, |ui| {
        let width = ui.available_width();
        let secondary = ui.surface.secondary_color();
        let label = ui.layout_text(
            "config.json",
            &TextStyle::new(13.5).weight(Weight::Semibold),
        );
        let lr = ui.allocate(vec2(width, label.size.y + 2.0));
        ui.painter().text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
        let path_l = fit_text(ui, &path, &TextStyle::new(12.0), width);
        let pr = ui.allocate(path_l.size);
        ui.painter().text(pr.min, &path_l, secondary.fade(0.85));
        ui.space(2.0);
        let bl = ui.layout_text(
            tr("Копировать путь", "Copy path"),
            &TextStyle::new(12.0).weight(Weight::Semibold),
        );
        let bw = bl.size.x + 7.0 + 14.0 + 22.0;
        let bh = ui.ctx.theme.control_height * 0.8;
        let button_rect = Rect::from_min_size(
            vec2(ui.max_rect.max.x - bw, ui.cursor.y),
            vec2(bw, bh),
        );
        ui.in_rect("about-copy", button_rect, |ui| {
            if ui
                .add(
                    GlassButton::new(tr("Копировать путь", "Copy path"))
                        .icon(Icon::Copy)
                        .small()
                        .width(bw),
                )
                .on_hover_text(ui, tr("Скопировать путь к config.json", "Copy the path to config.json"))
                .clicked()
            {
                ui.ctx.copy_text(path.clone());
                ui.ctx.toast(Some(Icon::Check), tr("Путь скопирован", "Path copied"));
            }
        });
        ui.space(bh);
    });
}

/// Brand row: the app mark, the clickable name with the shake easter egg,
/// tagline and version.
fn about_brand(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    let accent = ui.ctx.theme.accent;
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();

    let logo_size = 56.0_f32;
    let row = ui.allocate(vec2(width, 56.0));
    let name = ui.layout_text(APP_NAME, &TextStyle::new(21.0).weight(Weight::Bold));
    let tagline = ui.layout_text(tr("Подписки и подключение в стекле", "Subscriptions and connection in glass"), &TextStyle::new(13.0));
    let version = ui.layout_text(&if i18n::is_english() { format!("Version {VERSION}") } else { format!("Версия {VERSION}") }, &TextStyle::new(12.0));
    let text_h = name.size.y + 2.0 + tagline.size.y + 1.0 + version.size.y;
    let logo_radius = (logo_size * 0.235).min(16.0);
    let logo_rect = Rect::from_min_size(
        vec2(row.min.x + 1.0, row.center().y - logo_size * 0.5),
        Vec2::splat(logo_size),
    );
    {
        let mut p = ui.painter();
        p.shadow(
            logo_rect.translate(vec2(0.0, 4.0)),
            logo_radius,
            12.0,
            Color::black(0.30),
        );
        if let Some(image) = app.brand.logo {
            p.image(
                logo_rect,
                logo_radius,
                image,
                rect(0.0, 0.0, 1.0, 1.0),
                Color::WHITE,
            );
            p.gradient(
                logo_rect,
                logo_radius,
                Color::white(0.16),
                Color::white(0.0),
                vec2(0.3, 0.7),
            );
            p.stroke(logo_rect, logo_radius, 1.2, Color::white(0.30));
        } else {
            p.gradient(
                logo_rect,
                logo_radius,
                accent.lerp(Color::WHITE, 0.26),
                Color::hex(0x7C3AED),
                vec2(0.25, 1.0),
            );
            p.stroke(logo_rect, logo_radius, 1.0, Color::white(0.30));
            p.icon(
                logo_rect.center(),
                logo_size * 0.52,
                Icon::Flash,
                Color::WHITE,
            );
        }
    }

    let x = logo_rect.max.x + 14.0;
    let text_top = row.center().y - text_h * 0.5;
    let name_rect = Rect::from_min_size(vec2(x, text_top), name.size);
    let name_id = ui.make_id("about-name");
    let name_resp = ui.interact(name_id, name_rect.expand2(vec2(5.0, 3.0)), Sense::Click);
    if name_resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    ui.ctx.focusable(name_id);
    if let Some(node) = ui.access(name_id, Role::Button, name_rect) {
        node.label(APP_NAME).value(tr("Нажмите, чтобы встряхнуть", "Click to shake"));
    }
    let hover = ui.ctx.animate_bool(name_id.with("hover"), name_resp.hovered, Tuning::SNAP);
    let shake = about::shake_offset(
        ui,
        name_id,
        name_resp.clicked(),
        app.state.prefs.reduce_motion,
    );
    {
        let mut p = ui.painter();
        if hover > 0.01 {
            p.fill(
                name_rect.expand2(vec2(8.0, 2.0)).translate(vec2(shake, 0.0)),
                8.0,
                accent.alpha(0.14 * hover),
            );
        }
        p.text(vec2(x + shake, text_top), &name, text_color);
        p.text(
            vec2(x, text_top + name.size.y + 2.0),
            &tagline,
            secondary,
        );
        p.text(
            vec2(x, text_top + name.size.y + 2.0 + tagline.size.y + 1.0),
            &version,
            secondary.fade(0.72),
        );
    }
}

// ---------------------------------------------------------------------------
// Reset
// ---------------------------------------------------------------------------

fn reset_cards(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    let card_h = 128.0;
    grouped(ui, "reset-card", card_h, |ui| {
        let width = ui.available_width();
        let bl = ui.layout_text(
            tr("Сбросить всё", "Reset everything"),
            &TextStyle::new(12.0).weight(Weight::Semibold),
        );
        let bw = bl.size.x + 7.0 + 14.0 + 22.0;
        let bh = ui.ctx.theme.control_height * 0.8;
        let text = tr("Удалить все профили, подписки и настройки оформления и вернуться к первому запуску. Отменить это действие нельзя.", "Delete all profiles, subscriptions and appearance settings and return to the first launch. This cannot be undone.");
        let text_w = (width - bw - 18.0).max(160.0);
        let text_l = ui.layout_text(text, &TextStyle::new(12.5).wrap(text_w));
        let secondary = ui.surface.secondary_color();
        let row = Rect::from_min_size(ui.cursor, vec2(width, card_h - 12.0));
        {
            let mut p = ui.painter();
            p.text(
                vec2(row.min.x + 2.0, row.center().y - text_l.size.y * 0.5),
                &text_l,
                secondary,
            );
        }
        let button_rect = Rect::from_min_size(
            vec2(row.max.x - bw, row.center().y - bh * 0.5),
            vec2(bw, bh),
        );
        let clicked = ui.in_rect("reset-action", button_rect, |ui| {
            ui.add(
                GlassButton::new(tr("Сбросить всё", "Reset everything"))
                    .icon(Icon::Trash)
                    .tinted(Color::RED)
                    .small()
                    .width(bw),
            )
        })
        .clicked();
        ui.space(row.height());
        if clicked {
            app.reset_open = true;
        }
    });
    let _ = width;
}

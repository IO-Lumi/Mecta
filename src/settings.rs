//! Settings tab in the spirit of modern macOS System Settings: a persistent
//! glass sidebar with categories on the left and grouped settings on the
//! right. What the app looks like sits on top, its connection behaviour follows
//! in Pro mode, and who made it and destructive actions close the list.

use std::time::Duration;

use crate::feedback::Notify;
use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::scroll_offset;

use crate::about;
use crate::appearance::{ACCENTS, accent_name_at, chosen_accent};
use crate::background::{BackgroundInk, GRADIENTS, SOLIDS};
use crate::blocks;
use crate::i18n::{self, Language, tr};
use crate::motion;
use crate::state::{
    APP_NAME, BackgroundMode, ConnectionMode, DnsMode, Engine, Experience, MaterialPreset,
    SplitMode, SplitTunnel, VERSION, config_path,
};
use crate::widgets::{GlassButton, color_well, fit_text, gradient_chip, selection_ring, swatch};
use crate::{Mecta, short};

/// Categories in the Settings sidebar.
const CATEGORIES: [(&str, Icon, u32); 10] = [
    ("Оформление", Icon::Palette, 0xFF375F),
    ("Фон", Icon::Photo, 0x0A84FF),
    ("Профиль", Icon::User, 0x7C3AED),
    ("Соединение", Icon::Sliders, 0x0A84FF),
    ("О приложении", Icon::Info, 0x22C55E),
    ("Авторы", Icon::User, 0xFF9F0A),
    ("Сброс", Icon::Warning, 0xFF453A),
    ("Эффекты", Icon::Drop, 0x0A84FF),
    ("Главный экран", Icon::Home, 0x0A84FF),
    ("Интерфейс", Icon::Window, 0x0A84FF),
];

/// Localized name of a Settings category.
pub(crate) fn category_label(index: usize) -> &'static str {
    match index {
        0 => tr("Оформление", "Appearance"),
        1 => tr("Фон", "Background"),
        2 => tr("Профиль", "Profile"),
        3 => tr("Соединение", "Connection"),
        4 => tr("О приложении", "About"),
        5 => tr("Авторы", "Authors"),
        7 => tr("Эффекты", "Effects"),
        8 => tr("Главный экран", "Home screen"),
        9 => tr("Интерфейс", "Interface"),
        _ => tr("Сброс", "Reset"),
    }
}

/// Draws the Settings page inside the page region: a single scrolling column
/// with the profile block on top and small category tabs right below it.
pub fn page(ui: &mut Ui, app: &mut Mecta) {
    motion::begin(ui.ctx, &app.state.prefs);
    let prefs = app.state.prefs.clone();
    let compact = prefs.effects.compact;
    let ink = app.bg_ink();
    ScrollArea::new()
        .id("settings-scroll")
        .insets(if compact { 12.0 } else { 24.0 }, 24.0)
        .fade(14.0, 26.0)
        .show(ui, |ui| {
            ui.with_max_width(
                if prefs.home.wide_settings {
                    1160.0
                } else {
                    900.0
                },
                |ui| {
                    ui.spacing = if compact { 9.0 } else { 14.0 };
                    header(ui, app, ink);
                    category_strip(ui, app);
                    detail_column(ui, app);
                },
            );
        });
    let offset = scroll_offset(ui, "settings-scroll").y;
    app.note_scroll(ui, offset);
    // Preferences are written as soon as they change, and the frame runs
    // again so every widget already uses the new theme.
    if app.state.prefs != prefs {
        app.state.prefs.glass_tint = app.state.prefs.glass_tint.clamp(0.0, 1.0);
        app.save();
        ui.ctx.request_relayout();
    }
}

fn header(ui: &mut Ui, app: &mut Mecta, ink: BackgroundInk) {
    let r = ui.allocate(vec2(
        ui.available_width(),
        if app.state.prefs.effects.compact {
            45.0
        } else {
            54.0
        },
    ));
    let k = motion::reveal(ui.ctx, "settings-header");
    let shown = r.translate(vec2(0.0, motion::rise(k)));
    let title = ui.layout_text(
        tr("Настройки", "Settings"),
        &TextStyle::new(ui.ctx.theme.title_size).weight(Weight::Bold),
    );
    motion::with_fade(ui, k, |ui| {
        ui.painter().text(
            vec2(shown.min.x, shown.center().y - title.size.y * 0.5),
            &title,
            ink.primary,
        );
    });
    let name = profile_name(app);
    let r = Rect::from_center_size(
        vec2(shown.max.x - 105.0, shown.center().y),
        vec2(210.0, 36.0),
    );
    motion::with_fade(ui, k, |ui| {
        ui.in_rect("settings-profile", r, |ui| {
            if ui
                .add(
                    GlassButton::new(&short(&name, 14))
                        .icon(Icon::User)
                        .width(r.width()),
                )
                .clicked()
            {
                app.profile_sheet_open = true;
                ui.ctx.request_relayout();
            }
        });
    });
}

/// Wrap instead of hiding the last categories beyond a horizontal scroll edge.
fn category_strip(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    let cols = if width < 570.0 {
        3
    } else if width < 730.0 {
        4
    } else {
        5
    };
    let rows = CATEGORIES.len().div_ceil(cols);
    let h = if app.state.prefs.effects.compact {
        35.0
    } else {
        40.0
    };
    let gap = 4.0;
    let r = ui.allocate(vec2(width, rows as f32 * (h + gap) + 7.0));
    let k = motion::reveal(ui.ctx, "settings-categories");
    let r = r.translate(vec2(0.0, motion::rise(k)));
    let saved_opacity = ui.opacity;
    ui.opacity = saved_opacity * motion::fade(k);
    let id = ui.make_id("section-nav");
    let surface = ui.glass(id, r, 22.0, ui.ctx.theme.regular, false);
    let w = (width - 12.0 + gap) / cols as f32 - gap;
    let cell = |i: usize| {
        Rect::from_min_size(
            r.min
                + vec2(
                    6.0 + (i % cols) as f32 * (w + gap),
                    6.0 + (i / cols) as f32 * (h + gap),
                ),
            vec2(w, h),
        )
    };
    if app.settings_section == 3 && !app.is_pro() {
        app.settings_section = 0;
    }
    let order = [0, 8, 7, 1, 9, 2, 3, 4, 5, 6];
    let selected = cell(
        order
            .iter()
            .position(|&i| i == app.settings_section)
            .unwrap_or(0),
    );
    let local = selected.center() - r.min;
    let spring = ui.ctx.animate_vec2(
        id.with("selection"),
        local,
        app.state.prefs.effects.spring(),
    );
    let pos = if ui.ctx.theme.reduce_motion || !app.state.prefs.effects.morph {
        local
    } else {
        spring.value()
    };
    let thumb = Rect::from_center_size(r.min + pos, selected.size());
    let accent = ui.ctx.theme.accent;
    let dark = ui.ctx.theme.dark;
    let thumb_fill = ui.ctx.theme.fill(accent);
    ui.painter().fill(
        thumb,
        15.0,
        thumb_fill.alpha(if dark { 0.36 } else { 0.18 }),
    );
    ui.painter()
        .stroke(thumb.shrink(0.5), 15.0, 1.0, accent.alpha(0.46));
    for (slot, &i) in order.iter().enumerate() {
        let icon = &CATEGORIES[i].1;
        let r = cell(slot);
        let id = id.with(i);
        let label = category_label(i);
        let selected = app.settings_section == i;
        let resp = ui.interact(id, r, Sense::Click);
        if let Some(node) = ui.access(id, Role::Tab, r) {
            node.label(label).selected(selected);
        }
        ui.ctx.focusable(id);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let hover = ui
            .ctx
            .animate_bool(id.with("hover"), resp.hovered && !selected, Tuning::SNAP);
        let text = ui.layout_text(
            label,
            &TextStyle::new(if w < 151.0 { 12.0 } else { 13.0 }).weight(Weight::Semibold),
        );
        let fg = surface.text_color().fade(if selected { 1.0 } else { 0.84 });
        let x = r.center().x - (text.size.x + 22.0) * 0.5;
        let mut p = ui.painter();
        if hover > 0.0 {
            p.fill(r, 15.0, fg.alpha(0.07 * hover));
        }
        p.icon(
            vec2(x + 7.0, r.center().y),
            16.0,
            *icon,
            if i == 6 { blocks::danger(dark) } else { fg },
        );
        p.text(vec2(x + 22.0, r.center().y - text.size.y * 0.5), &text, fg);
        ui.focus_ring(id, r, 15.0);
        if resp.clicked && !selected {
            if i == 3 && !app.is_pro() {
                ui.ctx.notify(
                    Some(Icon::Info),
                    tr("Выберите «Для профи» в профиле", "Choose Pro in Profile"),
                );
                app.settings_section = 2;
            } else {
                app.settings_section = i;
            }
            ui.ctx.set(Id::new("settings-section"), Spring::new(0.0));
            motion::reset(ui.ctx);
            ui.ctx.request_relayout();
        }
    }
    ui.opacity = saved_opacity;
}

fn detail_column(ui: &mut Ui, app: &mut Mecta) {
    let k = if ui.ctx.theme.reduce_motion {
        1.0
    } else {
        ui.ctx
            .animate(
                Id::new("settings-section"),
                1.0,
                app.state.prefs.effects.spring(),
            )
            .clamp(0.0, 1.0)
    };
    ui.opacity *= k * k * (3.0 - 2.0 * k);
    ui.space((1.0 - k) * 9.0);
    ui.spacing = if app.state.prefs.effects.compact {
        7.0
    } else {
        11.0
    };
    match app.settings_section {
        0 => look_cards(ui, app),
        1 => background_cards(ui, app),
        2 => profile_cards(ui, app),
        3 => connection_cards(ui, app),
        4 => about_cards(ui, app),
        5 => authors_cards(ui),
        7 => effects(ui, app),
        8 => crate::customize::editor(ui, &mut app.state.prefs, &mut app.power_photo),
        9 => crate::customize::interface(ui, &mut app.state.prefs),
        _ => reset_cards(ui, app),
    }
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
    let k = motion::reveal(ui.ctx, ("settings-group", &key));
    let rect = rect.translate(vec2(0.0, motion::rise(k)));
    let saved_opacity = ui.opacity;
    ui.opacity = saved_opacity * motion::fade(k);
    let pad = vec2(16.0, 6.0);
    let inner = rect.shrink2(pad);
    let surface = {
        let id = ui.make_id(("settings-group", &key));
        let mut m = ui.ctx.theme.thick;
        m.rim *= 0.68;
        m.shadow *= 0.52;
        let mut glass = Glass::new(rect, 20.0, m);
        // Keep the glass slightly quieter than the hero panels.
        glass.brightness = (glass.brightness + 0.01).min(1.0);
        let a = ui.ctx.prepare_glass(id, &mut glass, false);
        ui.painter().glass(&glass);
        a.surface()
    };
    let out = ui.in_rect(("settings-group-body", key), inner, |ui| {
        ui.surface = surface;
        ui.spacing = 0.0;
        f(ui)
    });
    ui.opacity = saved_opacity;
    out
}

/// Height of a category header above a grouped card, e.g. "Theme".
pub(crate) fn group_caption(ui: &mut Ui, title: &str) {
    let width = ui.available_width();
    let l = ui.layout_text(title, &TextStyle::new(13.5).weight(Weight::Semibold));
    let r = ui.allocate(vec2(width, l.size.y + 4.0));
    let k = motion::reveal(ui.ctx, ("settings-caption", title));
    let c = ui.surface.secondary_color();
    ui.painter().text(
        vec2(
            r.min.x + 4.0,
            r.center().y - l.size.y * 0.5 + motion::rise(k),
        ),
        &l,
        c.alpha(motion::fade(k)),
    );
}

/// Hairline between rows of a grouped card, starting at the text column.
fn group_divider(ui: &mut Ui, inset: f32) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 1.0));
    let c = blocks::inset_stroke(ui);
    let line = Rect::from_min_size(
        vec2(r.min.x + inset, r.min.y),
        vec2((w - inset).max(0.0), 1.0),
    );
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
            tr("Авто при запуске", "Auto at launch"),
            &TextStyle::new(11.5),
        );
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y + 10.0),
            &hint,
            secondary.fade(0.85),
        );
        // Three macOS-like previews on the right.
        let thumb_w = if width < 490.0 { 74.0 } else { 86.0 };
        let thumb_h = 56.0;
        let gap = 10.0;
        let total = thumb_w * 3.0 + gap * 2.0;
        let start_x = row.max.x - total;
        let accent = ui.ctx.theme.accent;
        let accent_fill = ui.ctx.theme.fill(accent);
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
                None => app.state.prefs.system_theme,
                Some(v) => !app.state.prefs.system_theme && *v == current,
            };
            let id = ui.make_id(("theme-option", i));
            let resp = ui.interact(id, r.expand(2.0), Sense::Click);
            if resp.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            ui.ctx.focusable(id);
            if let Some(node) = ui.access(id, Role::RadioButton, r.expand2(vec2(0.0, 10.0))) {
                node.label(*name).selected(selected);
            }
            let hover = ui
                .ctx
                .animate_bool(id.with("hover"), resp.hovered, Tuning::SNAP);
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
                let main = Rect::from_min_size(
                    r.min + vec2(31.0, 5.0),
                    vec2(thumb_w - 36.0, thumb_h - 10.0),
                );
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
                    accent_fill.lerp(Color::WHITE, if dark_thumb { 0.1 } else { 0.0 }),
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
                &TextStyle::new(11.5).weight(if selected {
                    Weight::Semibold
                } else {
                    Weight::Medium
                }),
            );
            ui.painter().text(
                vec2(r.center().x - ll.size.x * 0.5, r.max.y + 6.0),
                &ll,
                if selected { accent } else { secondary },
            );
            if resp.clicked {
                app.state.prefs.system_theme = value.is_none();
                if let Some(dark) = value.or(app.system_dark) {
                    app.state.prefs.dark = dark;
                }
                if value.is_none() && app.system_dark.is_none() {
                    ui.ctx.notify(
                        Some(Icon::Info),
                        tr(
                            "Система не сообщила тему. Сохранена текущая.",
                            "No system theme reported. Keeping the current theme.",
                        ),
                    );
                }
                ui.ctx.request_relayout();
            }
            ui.focus_ring(id, r.expand(4.0), 14.0);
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
                app.save();
                ui.ctx.request_relayout();
            }
        }
        let _ = secondary;
    });

    // Accent color row.
    group_caption(ui, tr("Акцентный цвет", "Accent color"));
    let height = 92.0;
    grouped(ui, "look-accent", height, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, height - 12.0));
        let label = ui.layout_text(
            tr("Цвет", "Color"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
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
                vec2(
                    start_x + i as f32 * (swatch_size + gap),
                    row.center().y - swatch_size * 0.5,
                ),
                Vec2::splat(swatch_size),
            );
            let id = ui.make_id(("settings-accent", i));
            let resp = ui.interact(id, r, Sense::Click);
            if resp.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            ui.ctx.focusable(id);
            let selected = app.state.prefs.accent_custom.is_none() && app.state.prefs.accent == i;
            if let Some(node) = ui.access(id, Role::RadioButton, r) {
                node.label(accent_name_at(i)).selected(selected);
            }
            ui.focus_ring(id, r.expand(5.0), Corner::Capsule);
            let light = color.luma() > 0.62;
            let check = if light {
                Color::black(0.72)
            } else {
                Color::WHITE
            };
            {
                let mut p = ui.painter();
                p.fill(r, Corner::Capsule, *color);
                p.stroke(r, Corner::Capsule, 1.0, Color::black(0.16));
                if selected {
                    p.icon(r.center(), 14.0, Icon::Check, check);
                }
            }
            if selected {
                chosen = Some((
                    r,
                    if light {
                        Color::black(0.38)
                    } else {
                        color.lerp(Color::WHITE, 0.16)
                    },
                ));
            }
            if resp.clicked {
                app.state.prefs.accent_custom = None;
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

    grouped(ui, "custom-accent", 58.0, |ui| {
        ui.space(7.0);
        ui.horizontal(|ui| {
            ui.spacing = 10.0;
            let mut custom = chosen_accent(&app.state.prefs);
            let label = tr("Свой цвет", "Custom accent");
            if color_well(ui, &mut custom, label) {
                let rgb = custom.to_hex();
                let prefs = &mut app.state.prefs;
                if let Some(prev) = prefs.accent_custom {
                    prefs.palette.retain(|v| *v != prev);
                }
                if !prefs.palette.contains(&rgb) {
                    if prefs.palette.len() >= crate::state::MAX_PALETTE {
                        prefs.palette.remove(0);
                    }
                    prefs.palette.push(rgb);
                }
                prefs.accent_custom = Some(rgb);
            }
            hex_label(ui, custom);
            ui.label(label);
        });
    });

    // Button and control fills.
    group_caption(ui, tr("Заливки", "Fills"));
    grouped(ui, "color-fills", 68.0, |ui| {
        settings_toggle(
            ui,
            tr("Цветные заливки", "Color fills"),
            tr(
                "Заливать кнопки и элементы цветом акцента",
                "Fill buttons and controls with the accent color",
            ),
            &mut app.state.prefs.color_fills,
        );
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
        ui.ctx
            .access_label(slider.id, tr("Насыщенность стекла", "Glass intensity"));
        ui.space(2.0);
        let secondary = ui.surface.secondary_color();
        ui.styled_text(
            tr(
                "Плотнее — панели заметнее, прозрачнее — сильнее виден фон.",
                "Higher makes panels more visible, lower reveals more of the background.",
            ),
            TextStyle::new(12.0),
            secondary.fade(0.85),
        );
    });

    // Accessibility card with two quiet switches.
    group_caption(ui, tr("Доступность", "Accessibility"));
    let access_h = 128.0;
    grouped(ui, "look-access", access_h, |ui| {
        settings_toggle(
            ui,
            tr("Уменьшение прозрачности", "Reduce transparency"),
            tr(
                "Панели становятся почти непрозрачными",
                "Panels become almost opaque",
            ),
            &mut app.state.prefs.reduce_transparency,
        );
        group_divider(ui, 0.0);
        settings_toggle(
            ui,
            tr("Повышение контрастности", "Increase contrast"),
            tr(
                "Заметнее границы и разделители",
                "Stronger borders and dividers",
            ),
            &mut app.state.prefs.increase_contrast,
        );
    });
}

/// One macOS-like switch row with a title, a quiet subtitle and the switch.
pub(crate) fn settings_toggle(ui: &mut Ui, title: &str, subtitle: &str, value: &mut bool) {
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
    let tr = Rect::from_min_size(vec2(r.max.x - 62.0, r.center().y - 17.0), vec2(62.0, 34.0));
    let accent = ui.ctx.theme.accent;
    ui.in_rect(("settings-toggle", title), tr, |ui| {
        let resp = ui.add(Toggle::new(value).tint(accent));
        ui.ctx.access_label(resp.id, title);
    });
}

pub(crate) fn adjustment(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    unit: &str,
) {
    let r = ui.allocate(vec2(ui.available_width(), 48.0));
    let width = (r.width() * 0.49).min(360.0);
    let title = fit_text(
        ui,
        label,
        &TextStyle::new(13.5).weight(Weight::Medium),
        r.width() - width - 76.0,
    );
    let output = match unit {
        "%" => format!("{:.0}%", 100.0 * *value),
        "×" => format!("{:.2}×", *value),
        _ => format!("{:.0} {unit}", *value),
    };
    let display = ui.layout_text(&output, &TextStyle::new(12.5).weight(Weight::Semibold));
    let fg = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let mut p = ui.painter();
    p.text(vec2(r.min.x, r.center().y - title.size.y * 0.5), &title, fg);
    p.text(
        vec2(
            r.max.x - display.size.x,
            r.center().y - display.size.y * 0.5,
        ),
        &display,
        secondary,
    );
    let area = Rect::from_min_size(
        vec2(r.max.x - width - 60.0, r.center().y - 18.0),
        vec2(width, 36.0),
    );
    ui.in_rect(label, area, |ui| {
        let response = ui.add(
            Slider::new(value, min..=max)
                .width(width)
                .tint(ui.ctx.theme.accent),
        );
        ui.ctx.access_label(response.id, label);
    });
}

/// Live palette samples double as one-click theme controls. They only change
/// colors, leaving the user's contrast, layout and quality intact.
fn schemes(ui: &mut Ui, app: &mut Mecta) {
    let choices = [
        (tr("Полночь", "Midnight"), 0x0B1330, 0x293461, 0, true),
        (tr("Хвоя", "Pine"), 0x071F24, 0x165555, 4, true),
        (tr("Сирень", "Lilac"), 0xEADEFF, 0xC8D6FE, 1, false),
        (tr("Персик", "Peach"), 0xFFF2D8, 0xFFCEBA, 2, false),
    ];
    let area = ui.allocate(vec2(ui.available_width(), 68.0));
    let width = (area.width() - 24.0) / 4.0;
    let prefs = &mut app.state.prefs;
    let mut marker = None;
    for (i, (name, from, to, accent, dark)) in choices.into_iter().enumerate() {
        let r = Rect::from_min_size(
            area.min + vec2(i as f32 * (width + 8.0), 0.0),
            vec2(width, 68.0),
        );
        let id = ui.make_id(("scheme", i));
        let selected = !prefs.system_theme
            && prefs.dark == dark
            && prefs.background == BackgroundMode::Gradient
            && prefs.gradient_from == from
            && prefs.gradient_to == to
            && prefs.accent == accent
            && prefs.accent_custom.is_none();
        let response = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::RadioButton, r) {
            node.label(name).selected(selected);
        }
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let hover = ui
            .ctx
            .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
        let c = crate::appearance::accent_color(accent);
        let fg = if dark {
            Color::WHITE
        } else {
            Color::hex(0x18223d)
        };
        let title = ui.layout_text(name, &TextStyle::new(13.0).weight(Weight::Semibold));
        let mut p = ui.painter();
        p.gradient(r, 16.0, Color::hex(from), Color::hex(to), vec2(0.9, 0.35));
        p.stroke(r.shrink(0.6), 16.0, 1.0, fg.alpha(0.17 + 0.38 * hover));
        p.fill(
            Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(32.0, 14.0)),
            Corner::Capsule,
            c,
        );
        p.fill(
            Rect::from_min_size(r.min + vec2(49.0, 12.0), vec2(14.0, 14.0)),
            Corner::Capsule,
            fg.fade(0.42),
        );
        p.text(r.min + vec2(12.0, 37.0), &title, fg);
        ui.focus_ring(id, r, 16.0);
        if selected {
            marker = Some((r, id, c));
        }
        if response.clicked() {
            prefs.dark = dark;
            prefs.system_theme = false;
            prefs.background = BackgroundMode::Gradient;
            prefs.accent = accent;
            prefs.accent_custom = None;
            prefs.gradient_from = from;
            prefs.gradient_to = to;
            app.photos.cancel();
            ui.ctx.request_relayout();
        }
    }
    if let Some((r, id, c)) = marker {
        let highlight = if prefs.effects.morph && !ui.ctx.theme.reduce_motion {
            ui.ctx.morph(Id::new("active-palette"), id, r)
        } else {
            r
        };
        let check = Rect::from_center_size(
            vec2(highlight.max.x - 19.0, highlight.min.y + 19.0),
            Vec2::splat(18.0),
        );
        let mut p = ui.painter();
        p.stroke(highlight.shrink(1.0), 16.0, 2.0, c);
        p.fill(check, Corner::Capsule, c);
        p.icon(
            check.center(),
            12.0,
            Icon::Check,
            crate::appearance::on_color(c),
        );
    }
}

fn effects(ui: &mut Ui, app: &mut Mecta) {
    group_caption(ui, tr("Цветовые схемы", "Color schemes"));
    schemes(ui, app);
    grouped(ui, "spacing", 64.0, |ui| {
        settings_toggle(
            ui,
            tr("Компактный режим", "Compact layout"),
            tr(
                "Меньше отступы и высота карточек",
                "Smaller gaps and shorter cards",
            ),
            &mut app.state.prefs.effects.compact,
        );
    });
    group_caption(ui, tr("Качество графики", "Graphics quality"));
    let prefs = &mut app.state.prefs;
    let fx = &mut prefs.effects;
    let reduce_motion = &mut prefs.reduce_motion;
    grouped(ui, "quality", 94.0, |ui| {
        ui.space(6.0);
        let labels = if i18n::is_english() {
            ["Adaptive", "Full", "Fast", "Power saver"]
        } else {
            ["Авто", "Максимум", "Быстро", "Экономия"]
        };
        let w = ui.available_width();
        ui.add(Segmented::new(&mut fx.quality, &labels).width(w));
        let info = [
            tr(
                "Rust Glass подбирает качество по времени отрисовки.",
                "Rust Glass adapts quality to rendering time.",
            ),
            tr(
                "Все оптические эффекты включены.",
                "All optical effects are available.",
            ),
            tr("Без теней стекла.", "Glass shadows are disabled."),
            tr(
                "Облегчённое размытие, меньше движения и бликов.",
                "Simplified blur with less motion and glare.",
            ),
        ][fx.quality];
        ui.space(7.0);
        ui.styled_text(info, TextStyle::new(12.5), ui.surface.secondary_color());
    });
    let material_labels = MaterialPreset::localized_labels();
    ui.collapsing(tr("Материалы", "Materials"), |ui| {
        grouped(ui, "optics", 316.0, |ui| {
            let width = ui.available_width();
            let mut material = fx.material.index();
            ui.space(6.0);
            ui.add(Segmented::new(&mut material, &material_labels).width(width));
            let picked = MaterialPreset::from_index(material);
            if picked != fx.material {
                fx.material = picked;
            }
            ui.space(2.0);
            adjustment(ui, tr("Размытие", "Blur"), &mut fx.blur, 0.0, 1.5, "%");
            adjustment(
                ui,
                tr("Преломление", "Refraction"),
                &mut fx.refraction,
                0.0,
                1.5,
                "%",
            );
            adjustment(
                ui,
                tr("Блики", "Highlights"),
                &mut fx.highlights,
                0.0,
                1.5,
                "%",
            );
            adjustment(ui, tr("Тени", "Shadows"), &mut fx.shadows, 0.0, 1.5, "%");
            adjustment(
                ui,
                tr("Скругление карточек", "Card corners"),
                &mut fx.radius,
                10.0,
                32.0,
                "pt",
            );
        });
    });
    ui.collapsing(tr("Движение", "Motion"), |ui| {
        grouped(ui, "motion", 224.0, |ui| {
            let mut animated = !*reduce_motion;
            let before = animated;
            settings_toggle(
                ui,
                tr("Пружинные анимации", "Spring animations"),
                tr(
                    "Плавные переходы вкладок и упругие нажатия кнопок",
                    "Smooth tab transitions and elastic button presses",
                ),
                &mut animated,
            );
            if animated != before {
                *reduce_motion = !animated;
            }
            group_divider(ui, 0.0);
            adjustment(
                ui,
                tr("Скорость анимаций", "Animation speed"),
                &mut fx.speed,
                0.5,
                1.6,
                "×",
            );
            adjustment(
                ui,
                tr("Упругость пружин", "Spring bounce"),
                &mut fx.liquidity,
                0.0,
                1.0,
                "%",
            );
        });
    });
    ui.collapsing(tr("Компоновка", "Layout"), |ui| {
        grouped(ui, "density", 288.0, |ui| {
            adjustment(
                ui,
                tr("Основной текст", "Body text"),
                &mut fx.text_size,
                13.0,
                17.0,
                "pt",
            );
            settings_toggle(
                ui,
                tr("Узкая боковая панель", "Slim sidebar"),
                tr(
                    "Показывать компактную навигацию и в широком окне",
                    "Use the narrow navigation rail in wide windows",
                ),
                &mut fx.mini_sidebar,
            );
            settings_toggle(
                ui,
                tr("Пинг на главной", "Ping on Home"),
                tr(
                    "Быстрая проверка выбранного сервера",
                    "Quickly check the selected server",
                ),
                &mut fx.quick_ping,
            );
            settings_toggle(
                ui,
                tr("Детали подключения", "Connection details"),
                tr(
                    "Адреса серверов на карточках и локальный порт",
                    "Server addresses on cards and local port",
                ),
                &mut fx.show_details,
            );
            settings_toggle(
                ui,
                tr("Иллюстрация", "Artwork"),
                tr(
                    "Горный пейзаж при первом запуске",
                    "Mountains during onboarding",
                ),
                &mut fx.landscape,
            );
        });
    });
    ui.horizontal(|ui| {
        if ui
            .add(GlassButton::new(tr("Сбросить эффекты", "Reset effects")).icon(Icon::Sliders))
            .clicked()
        {
            *fx = Default::default();
        }
    });
    ui.collapsing(
        tr("Перенос оформления", "Transfer appearance"),
        |ui| {
            grouped(ui, "transfer", 154.0, |ui| {
                ui.space(5.0);
                let label = tr(
                    "Только оформление, без фото, профилей и подписок.",
                    "Appearance only. Excludes photos, profiles and subscriptions.",
                );
                ui.styled_text(label, TextStyle::new(12.5), ui.surface.secondary_color());
                ui.space(10.0);
                ui.add(TextEdit::new(&mut app.appearance_draft).hint(tr(
                    "Вставьте код оформления Mecta",
                    "Paste a Mecta appearance code",
                )));
                ui.space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing = 8.0;
                    if ui
                        .add(GlassButton::new(tr("Копировать", "Copy")).icon(Icon::Copy))
                        .clicked()
                    {
                        if let Ok(code) = crate::appearance::export(&app.state.prefs) {
                            ui.ctx.copy_text(code);
                            ui.ctx.notify(
                                Some(Icon::Check),
                                tr("Оформление скопировано", "Appearance copied"),
                            );
                        } else {
                            ui.ctx.notify(
                                Some(Icon::Warning),
                                tr("Не удалось создать код", "Could not create code"),
                            );
                        }
                    }
                    if ui
                        .add(GlassButton::new(tr("Применить", "Apply")).prominent())
                        .clicked()
                    {
                        if let Some(prefs) =
                            crate::appearance::import(&app.appearance_draft, &app.state.prefs)
                        {
                            app.state.prefs = prefs;
                            app.appearance_draft.clear();
                            ui.ctx.notify(
                                Some(Icon::Check),
                                tr("Оформление применено", "Appearance applied"),
                            );
                        } else {
                            ui.ctx.notify(
                                Some(Icon::Warning),
                                tr("Проверьте код оформления", "Check the appearance code"),
                            );
                        }
                    }
                });
            });
        },
    );
}

fn background_cards(ui: &mut Ui, app: &mut Mecta) {
    group_caption(ui, tr("Фон окна", "Window background"));
    let well_h = 150.0;
    let card_h = well_h + 68.0;
    grouped(ui, "bg-card", card_h, |ui| {
        let width = ui.available_width();
        let row = ui.allocate(vec2(width, 44.0));
        let label = ui.layout_text(
            tr("Режим", "Mode"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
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
            app.photos.cancel();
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
        ui.in_rect(
            ("bg-well", background.index()),
            well.shrink2(vec2(14.0, 10.0)),
            |ui| {
                ui.spacing = 8.0;
                match background {
                    BackgroundMode::Gradient => gradient_options(ui, app),
                    BackgroundMode::Solid => solid_options(ui, app),
                    BackgroundMode::Photo => photo_options(ui, app),
                }
            },
        );
    });
    if app.state.prefs.background == BackgroundMode::Solid && app.state.prefs.solid_auto {
        grouped(ui, "ambient", 68.0, |ui| {
            settings_toggle(
                ui,
                tr("Цветная подсветка", "Ambient color"),
                tr(
                    "Мягкое свечение в цвет акцента",
                    "Soft lighting in the accent color",
                ),
                &mut app.state.prefs.effects.atmosphere,
            );
        });
    }
}

/// Two color wells and ready-made gradients.
fn gradient_options(ui: &mut Ui, app: &mut Mecta) {
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        let prefs = &mut app.state.prefs;
        let mut from = Color::hex(prefs.gradient_from & 0x00FF_FFFF);
        if color_well(
            ui,
            &mut from,
            tr("Начальный цвет градиента", "Gradient start color"),
        ) {
            prefs.gradient_from = from.to_hex() & 0x00FF_FFFF;
        }
        hex_label(ui, from);
        let c = ui.surface.secondary_color();
        let r = ui.allocate(vec2(14.0, 20.0));
        ui.painter().icon(r.center(), 14.0, Icon::ChevronRight, c);
        let mut to = Color::hex(prefs.gradient_to & 0x00FF_FFFF);
        if color_well(
            ui,
            &mut to,
            tr("Конечный цвет градиента", "Gradient end color"),
        ) {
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
            let (chip, clicked) = gradient_chip(
                ui,
                preset.from,
                preset.to,
                preset.localized_name(),
                selected,
            );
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
        tr(
            "Нажмите на цветной образец, чтобы выбрать свой оттенок.",
            "Click a color sample to pick your own shade.",
        ),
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
        if ui
            .add(GlassButton::new(tr("Цвет темы", "Theme color")).small())
            .clicked()
        {
            prefs.solid_auto = true;
        }
    });
    ui.horizontal(|ui| {
        ui.spacing = 7.0;
        let mut chosen = None;
        for preset in &SOLIDS {
            let selected =
                !app.state.prefs.solid_auto && app.state.prefs.solid_color == preset.color;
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
        tr(
            "Ровный цвет по всей площади — стекло добавляет ему глубину.",
            "One solid color across the window — glass adds depth.",
        ),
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
            .add(
                GlassButton::new(tr("Выбрать фото…", "Choose photo…"))
                    .icon(Icon::Folder)
                    .small(),
            )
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
        let line = if i18n::is_english() {
            format!("Current: {name} · {w}×{h}")
        } else {
            format!("Сейчас: {name} · {w}×{h}")
        };
        let style = TextStyle::new(13.0).weight(Weight::Medium);
        let layout = fit_text(ui, &line, &style, width - 24.0);
        let r = ui.allocate(layout.size);
        {
            let mut p = ui.painter();
            let icon = Rect::from_center_size(vec2(r.min.x + 8.0, r.center().y), Vec2::splat(16.0));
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
        let line = if i18n::is_english() {
            format!("Could not open the photo: {}.", short(&err, 120))
        } else {
            format!("Не удалось открыть фото: {}.", short(&err, 120))
        };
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
            tr(
                "Движок, режим подключения, порт и DNS вместо одного переключателя",
                "Engine, connection mode, port and DNS instead of a single switch",
            ),
            &mut app.pro_mode_toggle,
        );
        group_divider(ui, 0.0);
        let width = ui.available_width();
        let secondary = ui.surface.secondary_color();
        let details = match app.state.experience {
            Experience::Simple => tr(
                "Для новичков: на главной остаются ссылка и переключатель. Всё остальное Mecta выберет сама.",
                "For beginners: Home keeps just the link and the switch. Mecta picks everything else.",
            ),
            Experience::Pro => tr(
                "Для профи: на главной доступны движок, режим и сервер, а в настройках — DNS и порт.",
                "Pro: Home exposes engine, mode and server, while Settings add DNS and port.",
            ),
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
        let label = ui.layout_text(
            tr("Название", "Name"),
            &TextStyle::new(13.0).weight(Weight::Semibold),
        );
        let secondary = ui.surface.secondary_color();
        let lr = ui.allocate(vec2(width, label.size.y + 4.0));
        ui.painter()
            .text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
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
            if ui
                .add(GlassButton::new(tr("Сохранить", "Save")).width(btn_w))
                .clicked()
            {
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
    group_caption(
        ui,
        tr("Профили на этом компьютере", "Profiles on this computer"),
    );
    let profiles = &app.state.profiles;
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
            let accent_fill = ui.ctx.theme.fill(accent);
            let avatar_fill = ui
                .ctx
                .theme
                .fill(accent.lerp(Color::hex(0x7C3AED), if is_active { 0.25 } else { 0.52 }));
            let text_c = ui.surface.text_color();
            let secondary = ui.surface.secondary_color();
            let initial = profile
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".into());
            let avatar =
                Rect::from_center_size(vec2(r.min.x + 16.0, r.center().y), Vec2::splat(28.0));
            let initial_l = ui.layout_text(&initial, &TextStyle::new(12.5).weight(Weight::Bold));
            let name_l = fit_text(
                ui,
                &profile.name,
                &TextStyle::new(13.5).weight(Weight::Semibold),
                (width - 110.0).max(60.0),
            );
            let detail_l = ui.layout_text(
                &if i18n::is_english() {
                    format!("Subscriptions: {}", profile.subscriptions.len())
                } else {
                    format!("Подписок: {}", profile.subscriptions.len())
                },
                &TextStyle::new(11.5),
            );
            let hint = ui.layout_text(
                tr("Перейти", "Switch"),
                &TextStyle::new(11.5).weight(Weight::Medium),
            );
            {
                let mut p = ui.painter();
                if is_active {
                    p.fill(r, 10.0, accent_fill.alpha(0.12));
                }
                p.fill(avatar, Corner::Capsule, avatar_fill);
                p.text_centered(
                    avatar,
                    &initial_l,
                    crate::appearance::on_color(avatar_fill),
                    1.0,
                );
                let tx = r.min.x + 38.0;
                p.text(
                    vec2(tx, r.center().y - name_l.size.y + 1.0),
                    &name_l,
                    text_c,
                );
                p.text(
                    vec2(tx, r.center().y + 3.0),
                    &detail_l,
                    secondary.fade(0.85),
                );
                if is_active {
                    let check = Rect::from_center_size(
                        vec2(r.max.x - 18.0, r.center().y),
                        Vec2::splat(20.0),
                    );
                    p.fill(check, Corner::Capsule, accent_fill);
                    p.icon(
                        check.center(),
                        12.0,
                        Icon::Check,
                        crate::appearance::on_color(accent_fill),
                    );
                } else {
                    p.text(
                        vec2(
                            r.max.x - hint.size.x - 4.0,
                            r.center().y - hint.size.y * 0.5,
                        ),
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
                &if i18n::is_english() {
                    format!(
                        "{} more — open the switcher in the sidebar",
                        profiles.len() - 4
                    )
                } else {
                    format!(
                        "Ещё {} — откройте переключатель в сайдбаре",
                        profiles.len() - 4
                    )
                },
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
        let title = ui.layout_text(
            tr("Движок и режим", "Engine and mode"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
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
                vec2(
                    row.max.x - value.size.x,
                    row.center().y - value.size.y * 0.5,
                ),
                &value,
                secondary,
            );
        }
        group_divider(ui, 0.0);
        // Engine segmented row.
        let mut eng = engine.index();
        if labeled_segmented_inline(ui, tr("Движок", "Engine"), &mut eng, &Engine::LABELS, 210.0)
        {
            app.state.connection.engine = Engine::from_index(eng);
            app.save();
        }
        group_divider(ui, 0.0);
        let mut md = mode.index();
        let mode_labels = ConnectionMode::localized_labels();
        if labeled_segmented_inline(ui, tr("Режим", "Mode"), &mut md, &mode_labels, 330.0) {
            app.state.connection.mode = ConnectionMode::from_index(md);
            app.save();
        }
    });

    // DNS card.
    group_caption(ui, "DNS");
    let dns_h = 170.0;
    grouped(ui, "conn-dns", dns_h, |ui| {
        let width = ui.available_width();
        let text_c = ui.surface.text_color();
        let secondary = ui.surface.secondary_color();
        let danger = blocks::danger_color(ui);
        let row = ui.allocate(vec2(width, 40.0));
        let title = ui.layout_text(
            tr("Сервер DNS", "DNS server"),
            &TextStyle::new(14.0).weight(Weight::Medium),
        );
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - title.size.y * 0.5),
            &title,
            text_c,
        );
        let current = if app.dns_draft.is_some() {
            DnsMode::Custom
        } else {
            app.state.connection.dns
        };
        if current != DnsMode::Custom {
            let addr = ui.layout_text(
                &if i18n::is_english() {
                    format!("via proxy · {}", app.state.connection.dns_server())
                } else {
                    format!("через прокси · {}", app.state.connection.dns_server())
                },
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
            app.dns_error = None;
            let selected = DnsMode::from_index(idx);
            if selected == DnsMode::Custom {
                app.dns_draft = Some(app.state.connection.dns_custom.clone());
            } else {
                app.dns_draft = None;
                app.state.connection.dns = selected;
                app.runner.clear_error();
                app.save();
            }
            ui.ctx.request_relayout();
        }
        ui.space(8.0);
        if DnsMode::from_index(idx) == DnsMode::Custom {
            let draft = app
                .dns_draft
                .get_or_insert_with(|| app.state.connection.dns_custom.clone());
            let mut apply = false;
            ui.horizontal(|ui| {
                ui.spacing = 8.0;
                let input = ui.add(
                    TextEdit::new(draft)
                        .hint(tr("IP-адрес DNS", "DNS IP address"))
                        .icon(Icon::Link)
                        .width(width - 120.0),
                );
                ui.ctx
                    .access_label(input.id, tr("Адрес DNS", "DNS address"));
                if input.changed() {
                    app.dns_error = None;
                }
                let submit = ui.add(GlassButton::new(tr("Применить", "Apply")).width(110.0));
                ui.ctx
                    .access_label(submit.id, tr("Применить DNS", "Apply DNS"));
                apply = submit.clicked();
            });
            if apply {
                if let Ok(ip) = draft.trim().parse::<std::net::IpAddr>() {
                    app.state.connection.dns = DnsMode::Custom;
                    app.state.connection.dns_custom = ip.to_string();
                    app.runner.clear_error();
                    app.dns_error = None;
                    app.dns_draft = None;
                    app.save();
                    ui.ctx.notify(
                        Some(Icon::Check),
                        tr("Адрес DNS сохранён", "DNS address saved"),
                    );
                } else {
                    app.dns_error = Some(
                        tr(
                            "Введите адрес IPv4 или IPv6.",
                            "Enter an IPv4 or IPv6 address.",
                        )
                        .into(),
                    );
                }
                ui.ctx.request_relayout();
            }
            if let Some(error) = &app.dns_error {
                ui.styled_text(error, TextStyle::new(12.0).weight(Weight::Medium), danger);
            } else {
                let current = format!(
                    "{}  ·  {}",
                    tr("Текущий DNS", "Current DNS"),
                    app.state.connection.dns_server()
                );
                ui.styled_text(&current, TextStyle::new(12.0), secondary);
            }
        } else {
            ui.styled_text(
                tr(
                    "Выбранный DNS используется в режиме TUN и в смешанном режиме.",
                    "This DNS server is used in TUN and Mixed modes.",
                ),
                TextStyle::new(12.5).wrap(width - 2.0),
                secondary,
            );
        }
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
        ui.painter()
            .text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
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
            if ui
                .add(GlassButton::new(tr("Применить", "Apply")).width(btn_w))
                .clicked()
            {
                apply = true;
            }
        });
        if apply {
            if app.commit_port_draft() {
                app.port_error = None;
                app.runner.clear_error();
                ui.ctx
                    .notify(Some(Icon::Check), tr("Порт сохранён", "Port saved"));
                ui.ctx.request_relayout();
            } else {
                app.port_error = Some(
                    tr(
                        "Порт должен быть числом от 1024 до 65534.",
                        "Port must be a number from 1024 to 65534.",
                    )
                    .into(),
                );
                ui.ctx.request_relayout();
            }
        }
        if let Some(err) = &app.port_error {
            ui.styled_text(err, TextStyle::new(12.0).weight(Weight::Medium), danger);
        } else {
            let hint = if app.state.connection.engine == Engine::Xray {
                tr(
                    "Xray занимает port и port + 1 для SOCKS и HTTP.",
                    "Xray uses port and port + 1 for SOCKS and HTTP.",
                )
            } else {
                tr(
                    "Локальный SOCKS/HTTP-прокси на 127.0.0.1. TUN-режим использует порт только в «Смешанном».",
                    "Local SOCKS/HTTP proxy on 127.0.0.1. TUN mode uses the port only in Mixed mode.",
                )
            };
            ui.styled_text(
                hint,
                TextStyle::new(12.0).wrap(width - 2.0),
                secondary.fade(0.88),
            );
        }
    });

    // Per-application split tunneling.
    app.refresh_running_processes(ui.ctx, false);
    ui.ctx.request_repaint_after(Duration::from_secs(2));
    let split_query = app.split_draft.trim().to_lowercase();
    let all_processes = app.running_processes().len();
    let process_matches: Vec<_> = app
        .running_processes()
        .iter()
        .filter(|process| process.matches_lower(&split_query))
        .cloned()
        .collect();
    const PROCESS_ROWS: usize = 5;
    let shown_processes = process_matches.len().min(PROCESS_ROWS);
    let process_list_h = if shown_processes == 0 {
        30.0
    } else {
        shown_processes as f32 * 30.0 + (shown_processes - 1) as f32 * 4.0
    };
    let process_h = 22.0 + 4.0 + process_list_h;
    group_caption(ui, tr("Раздельное туннелирование", "Split tunneling"));
    let split_rows = app.state.connection.split.apps.len().max(1) as f32;
    let split_h = 12.0
        + 56.0
        + 6.0
        + 22.0
        + 38.0
        + 8.0
        + 42.0
        + 4.0
        + process_h
        + 8.0
        + split_rows * 38.0
        + 4.0
        + 40.0
        + if app.split_error.is_some() { 24.0 } else { 0.0 };
    grouped(ui, "conn-split", split_h, |ui| {
        let width = ui.available_width();
        let secondary = ui.surface.secondary_color();
        let danger = blocks::danger_color(ui);
        let recalc = |ui: &mut Ui| ui.ctx.request_relayout();

        let mut enabled = app.state.connection.split.enabled;
        settings_toggle(
            ui,
            tr("Раздельное туннелирование", "Split tunneling"),
            tr(
                "Отдельная маршрутизация для выбранных приложений",
                "Separate routing for selected applications",
            ),
            &mut enabled,
        );
        if enabled != app.state.connection.split.enabled {
            app.state.connection.split.enabled = enabled;
            app.runner.clear_error();
            app.save();
            recalc(ui);
        }
        ui.space(6.0);

        let label = ui.layout_text(
            tr("Правило", "Rule"),
            &TextStyle::new(13.0).weight(Weight::Semibold),
        );
        let lr = ui.allocate(vec2(width, 22.0));
        ui.painter()
            .text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
        let mut mode_idx = app.state.connection.split.mode.index();
        let mode_labels = SplitMode::localized_labels();
        let seg = ui.add(Segmented::new(&mut mode_idx, &mode_labels).width(width));
        if seg.changed() {
            let next = SplitMode::from_index(mode_idx);
            if next != app.state.connection.split.mode {
                app.state.connection.split.mode = next;
                app.runner.clear_error();
                app.save();
                recalc(ui);
            }
        }
        ui.space(4.0);

        let btn_w = 116.0;
        let field_w = (width - btn_w - 8.0).max(120.0);
        let mut add = false;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            let resp = ui.add(
                TextEdit::new(&mut app.split_draft)
                    .hint(tr(
                        "Поиск процесса, например firefox",
                        "Search processes, e.g. firefox",
                    ))
                    .icon(Icon::Search)
                    .width(field_w),
            );
            if resp.changed() {
                app.split_error = None;
            }
            if ui
                .add(
                    GlassButton::new(tr("Добавить", "Add"))
                        .icon(Icon::Plus)
                        .width(btn_w),
                )
                .clicked()
            {
                add = true;
            }
        });
        if add {
            let raw = app.split_draft.clone();
            try_add_split_target(app, ui, &raw);
        }
        ui.space(4.0);

        let header = if split_query.is_empty() {
            format!(
                "{} · {}",
                tr("Запущенные сейчас", "Running now"),
                all_processes
            )
        } else {
            format!(
                "{} · {} / {}",
                tr("Найдено", "Matches"),
                process_matches.len(),
                all_processes
            )
        };
        let header_l = fit_text(
            ui,
            &header,
            &TextStyle::new(12.0).weight(Weight::Semibold),
            width - 4.0,
        );
        let hr = ui.allocate(vec2(width, 22.0));
        ui.painter().text(
            vec2(hr.min.x + 2.0, hr.center().y - header_l.size.y * 0.5),
            &header_l,
            secondary,
        );
        ui.space(4.0);

        let text_c = ui.surface.text_color();
        let fill = blocks::inset_fill(ui);
        let stroke = blocks::inset_stroke(ui);
        let accent = ui.ctx.theme.accent;
        let mut add_process = None;
        if shown_processes == 0 {
            let message = if all_processes == 0 {
                tr(
                    "Нет доступных запущенных процессов.",
                    "No running processes are available.",
                )
            } else {
                tr(
                    "Процесс не найден — можно ввести имя вручную.",
                    "No matching process — you can enter the name manually.",
                )
            };
            let msg = fit_text(ui, message, &TextStyle::new(12.0), width - 4.0);
            let r = ui.allocate(vec2(width, 30.0));
            ui.painter().text(
                vec2(r.min.x + 2.0, r.center().y - msg.size.y * 0.5),
                &msg,
                secondary.fade(0.85),
            );
        } else {
            for (i, process) in process_matches.iter().take(PROCESS_ROWS).enumerate() {
                let r = ui.allocate(vec2(width, 30.0));
                let id = ui.make_id(("split-process", &process.name, i));
                let added = app
                    .state
                    .connection
                    .split
                    .apps
                    .iter()
                    .any(|entry| entry.target.eq_ignore_ascii_case(&process.name));
                let sense = if added { Sense::Hover } else { Sense::Click };
                let resp = ui.interact(id, r, sense);
                if resp.hovered && !added {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                if !added {
                    ui.ctx.focusable(id);
                    if let Some(node) = ui.access(id, Role::Button, r) {
                        node.label(format!(
                            "{} {}",
                            tr("Добавить процесс", "Add process"),
                            process.name
                        ));
                    }
                }
                let name_l = fit_text(
                    ui,
                    &process.name,
                    &TextStyle::new(12.5).weight(Weight::Medium),
                    width - 46.0,
                );
                let icon_c = if added || resp.hovered {
                    accent
                } else {
                    secondary.fade(0.85)
                };
                {
                    let mut p = ui.painter();
                    p.fill(r, 9.0, fill);
                    if resp.hovered && !added {
                        p.fill(r, 9.0, text_c.fade(0.06));
                    }
                    p.stroke(r, 9.0, 1.0, stroke);
                    p.text(
                        vec2(r.min.x + 10.0, r.center().y - name_l.size.y * 0.5),
                        &name_l,
                        if added { text_c.fade(0.68) } else { text_c },
                    );
                    p.icon(
                        vec2(r.max.x - 17.0, r.center().y),
                        14.0,
                        if added { Icon::Check } else { Icon::Plus },
                        icon_c,
                    );
                }
                if resp.clicked() && !added {
                    add_process = Some(process.name.clone());
                }
                if i + 1 < shown_processes {
                    ui.space(4.0);
                }
            }
        }
        if let Some(name) = add_process {
            try_add_split_target(app, ui, &name);
        }
        ui.space(4.0);

        if app.state.connection.split.apps.is_empty() {
            let empty = ui.layout_text(
                tr(
                    "Список пока пуст — добавьте .exe или процесс.",
                    "The list is empty — add an .exe or process.",
                ),
                &TextStyle::new(12.0),
            );
            let r = ui.allocate(vec2(width, 28.0));
            ui.painter().text(
                vec2(r.min.x + 2.0, r.center().y - empty.size.y * 0.5),
                &empty,
                secondary.fade(0.85),
            );
        } else {
            let mut remove = None;
            for entry in app.state.connection.split.apps.iter() {
                let r = ui.allocate(vec2(width, 34.0));
                let rid = ui.make_id(("split-remove", entry.id));
                let btn =
                    Rect::from_center_size(vec2(r.max.x - 18.0, r.center().y), Vec2::splat(28.0));
                let resp = ui.interact(rid, btn, Sense::Click);
                if resp.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                ui.ctx.focusable(rid);
                if let Some(node) = ui.access(rid, Role::Button, btn) {
                    node.label(tr("Удалить приложение", "Remove application"));
                }
                let target_l = fit_text(
                    ui,
                    &entry.target,
                    &TextStyle::new(12.5).weight(Weight::Medium),
                    (width - 58.0).max(40.0),
                );
                {
                    let mut p = ui.painter();
                    p.fill(r, 11.0, fill);
                    p.stroke(r, 11.0, 1.0, stroke);
                    p.text(
                        vec2(r.min.x + 12.0, r.center().y - target_l.size.y * 0.5),
                        &target_l,
                        text_c,
                    );
                    p.icon(
                        btn.center(),
                        15.0,
                        Icon::Trash,
                        if resp.hovered {
                            danger
                        } else {
                            secondary.fade(0.8)
                        },
                    );
                }
                if resp.clicked {
                    remove = Some(entry.id);
                }
                ui.space(4.0);
            }
            if let Some(id) = remove {
                app.state.connection.split.remove(id);
                app.split_error = None;
                app.runner.clear_error();
                app.save();
                recalc(ui);
            }
        }

        let hint = if app.state.connection.split.mode == SplitMode::Bypass {
            tr(
                "Выбранные приложения подключаются напрямую, остальные — через VPN. Работает в режимах «Смешанный» и «Только TUN»; в режиме «Только прокси» правило действует для приложений, использующих локальный прокси.",
                "Selected applications connect directly, everything else through the VPN. Works in Mixed and TUN modes; in Proxy mode the rule applies to applications that use the local proxy.",
            )
        } else {
            tr(
                "Через VPN идут только выбранные приложения, остальные подключаются напрямую. Работает в режимах «Смешанный» и «Только TUN»; в режиме «Только прокси» правило действует для приложений, использующих локальный прокси.",
                "Only selected applications use the VPN, everything else connects directly. Works in Mixed and TUN modes; in Proxy mode the rule applies to applications that use the local proxy.",
            )
        };
        ui.styled_text(
            hint,
            TextStyle::new(11.5).wrap(width - 2.0),
            secondary.fade(0.88),
        );
        if let Some(err) = &app.split_error {
            ui.styled_text(err, TextStyle::new(12.0).weight(Weight::Medium), danger);
        }
    });
}

/// Validates and adds one split tunneling target, reporting errors and saving.
fn try_add_split_target(app: &mut Mecta, ui: &mut Ui, raw: &str) -> bool {
    let cleaned = raw.trim_matches(|c| c == '"' || c == '\'').trim();
    let split = &app.state.connection.split;
    let duplicate = split
        .apps
        .iter()
        .any(|app| app.target.eq_ignore_ascii_case(cleaned));
    let error = if cleaned.is_empty() {
        Some(tr(
            "Введите имя программы или путь к ней.",
            "Enter an application name or path.",
        ))
    } else if cleaned.chars().count() > SplitTunnel::MAX_TARGET {
        Some(tr(
            "Слишком длинное имя или путь.",
            "The application name or path is too long.",
        ))
    } else if split.apps.len() >= SplitTunnel::MAX_APPS {
        Some(tr(
            "Достигнут лимит приложений.",
            "The application limit has been reached.",
        ))
    } else if duplicate {
        Some(tr(
            "Это приложение уже в списке.",
            "This application is already in the list.",
        ))
    } else {
        None
    };
    if let Some(message) = error {
        app.split_error = Some(message.into());
        ui.ctx.request_relayout();
        false
    } else if app.state.connection.split.add(raw) {
        app.split_draft.clear();
        app.split_error = None;
        app.runner.clear_error();
        app.save();
        ui.ctx.notify(
            Some(Icon::Check),
            tr("Приложение добавлено", "Application added"),
        );
        ui.ctx.request_relayout();
        true
    } else {
        false
    }
}

/// Inline caption + segmented control on one row, used inside connection cards.
pub(crate) fn labeled_segmented_inline(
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
    ui.painter()
        .text(vec2(r.min.x + 2.0, r.center().y - l.size.y * 0.5), &l, c);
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
        ui.styled_text(
            tr("Репозиторий проекта", "Project repository"),
            TextStyle::new(13.0),
            ui.surface.secondary_color(),
        );
        ui.space(6.0);
        if ui
            .add(
                GlassButton::new(tr("Скопировать ссылку", "Copy link"))
                    .icon(Icon::Copy)
                    .small(),
            )
            .clicked()
        {
            ui.ctx.copy_text("https://github.com/IO-Lumi/Mecta");
            ui.ctx
                .notify(Some(Icon::Check), tr("Ссылка скопирована", "Link copied"));
        }
    });
}

fn about_cards(ui: &mut Ui, app: &mut Mecta) {
    app.brand.ensure_about(ui.ctx);
    group_caption(ui, "Mecta");
    let brand_h = 118.0;
    grouped(ui, "about-brand", brand_h, |ui| {
        about_brand(ui, app);
    });

    group_caption(ui, "HWID");
    grouped(ui, "about-hwid", 92.0, |ui| {
        let Some(result) = &app.brand.hwid else {
            ui.label(tr("Загрузка…", "Loading…"));
            return;
        };
        match result {
            Ok(id) => {
                ui.styled_text(id, TextStyle::new(13.0), ui.surface.text_color());
                ui.space(5.0);
                if ui
                    .add(
                        GlassButton::new(tr("Копировать HWID", "Copy HWID"))
                            .icon(Icon::Copy)
                            .small(),
                    )
                    .clicked()
                {
                    ui.ctx.copy_text(id.clone());
                    ui.ctx
                        .notify(Some(Icon::Check), tr("HWID скопирован", "HWID copied"));
                }
            }
            Err(err) => {
                ui.styled_text(err, TextStyle::new(12.0), ui.surface.secondary_color());
            }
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
        ui.painter()
            .text(vec2(lr.min.x + 1.0, lr.min.y), &label, secondary);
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
        let button_rect =
            Rect::from_min_size(vec2(ui.max_rect.max.x - bw, ui.cursor.y), vec2(bw, bh));
        ui.in_rect("about-copy", button_rect, |ui| {
            if ui
                .add(
                    GlassButton::new(tr("Копировать путь", "Copy path"))
                        .icon(Icon::Copy)
                        .small()
                        .width(bw),
                )
                .on_hover_text(
                    ui,
                    tr(
                        "Скопировать путь к config.json",
                        "Copy the path to config.json",
                    ),
                )
                .clicked()
            {
                ui.ctx.copy_text(path.clone());
                ui.ctx
                    .notify(Some(Icon::Check), tr("Путь скопирован", "Path copied"));
            }
        });
        ui.space(bh);
    });
    if let Some(banner) = app.brand.svg {
        let w = ui.available_width();
        let r = ui.allocate(vec2(w, (w / banner.aspect()).min(222.0)));
        about::draw_svg(ui, &banner, r, 18.0);
    }
    if app.brand.fallback {
        ui.label(tr(
            "Ошибка в about.svg. Использован встроенный баннер.",
            "Invalid about.svg. Using the built-in banner.",
        ));
    }
}

/// Brand row: the app mark, the clickable name with the shake easter egg,
/// tagline and version.
fn about_brand(ui: &mut Ui, app: &mut Mecta) {
    let width = ui.available_width();
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let brand_end = ui.ctx.theme.fill(Color::hex(0x7C3AED));
    let brand_ink = if ui.ctx.theme.color_fills {
        Color::WHITE
    } else {
        crate::appearance::on_color(accent_fill)
    };
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();

    let logo_size = 56.0_f32;
    let row = ui.allocate(vec2(width, 56.0));
    let name = ui.layout_text(APP_NAME, &TextStyle::new(21.0).weight(Weight::Bold));
    let tagline = ui.layout_text(
        tr(
            "Подписки и подключение в стекле",
            "Subscriptions and connection in glass",
        ),
        &TextStyle::new(13.0),
    );
    let version = ui.layout_text(
        &if i18n::is_english() {
            format!("Version {VERSION}")
        } else {
            format!("Версия {VERSION}")
        },
        &TextStyle::new(12.0),
    );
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
                accent_fill.lerp(Color::WHITE, 0.26),
                brand_end,
                vec2(0.25, 1.0),
            );
            p.stroke(logo_rect, logo_radius, 1.0, Color::white(0.30));
            p.icon(logo_rect.center(), logo_size * 0.52, Icon::Flash, brand_ink);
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
        node.label(APP_NAME)
            .value(tr("Нажмите, чтобы встряхнуть", "Click to shake"));
    }
    let hover = ui
        .ctx
        .animate_bool(name_id.with("hover"), name_resp.hovered, Tuning::SNAP);
    let shake = about::shake_offset(ui, name_id, name_resp.clicked(), ui.ctx.theme.reduce_motion);
    {
        let mut p = ui.painter();
        if hover > 0.01 {
            p.fill(
                name_rect
                    .expand2(vec2(8.0, 2.0))
                    .translate(vec2(shake, 0.0)),
                8.0,
                accent_fill.alpha(0.14 * hover),
            );
        }
        p.text(vec2(x + shake, text_top), &name, text_color);
        p.text(vec2(x, text_top + name.size.y + 2.0), &tagline, secondary);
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
        let text = tr(
            "Удалить все профили, подписки и настройки оформления и вернуться к первому запуску. Отменить это действие нельзя.",
            "Delete all profiles, subscriptions and appearance settings and return to the first launch. This cannot be undone.",
        );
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
        let clicked = ui
            .in_rect("reset-action", button_rect, |ui| {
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

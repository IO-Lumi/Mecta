//! Settings tab: bento blocks for background, appearance, glass, motion,
//! about and reset.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use crate::about::{self, SvgSource};
use crate::appearance::ACCENTS;
use crate::background::{BackgroundInk, GRADIENTS, SOLIDS};
use crate::blocks::{self, Cell};
use crate::state::{APP_NAME, BackgroundMode, VERSION, config_path};
use crate::widgets::{
    GlassButton, color_well, fit_text, gradient_chip, selection_ring, swatch,
};
use crate::{Mecta, short};

/// Height of the full-width background block.
const BG_HEIGHT: f32 = 246.0;
/// Height of the full-width background block in the single-column layout,
/// where the hint under the options takes an extra line.
const BG_HEIGHT_COMPACT: f32 = 262.0;
/// Height of the mode options well inside the background block.
const BG_WELL_HEIGHT: f32 = 120.0;
/// Height of the options well in the single-column layout.
const BG_WELL_HEIGHT_COMPACT: f32 = 138.0;
/// Height of the appearance block.
const LOOK_HEIGHT: f32 = 272.0;
/// Height of the glass block.
const GLASS_HEIGHT: f32 = 276.0;
/// Height of the motion block.
const MOTION_HEIGHT: f32 = 214.0;
/// Height of the reset block; it shares a row with the motion block.
const RESET_HEIGHT: f32 = 214.0;
/// Height of the reset block in the single-column layout, where the warning
/// and the button still fit in the well.
const RESET_HEIGHT_COMPACT: f32 = 156.0;
/// Height of the full-width about block with the custom SVG banner.
const ABOUT_HEIGHT: f32 = 332.0;
/// Height of the about block in the single-column layout, where the banner
/// sits under the brand row.
const ABOUT_HEIGHT_COMPACT: f32 = 408.0;
/// Height of the SVG banner panel inside the about block.
const ABOUT_PANEL_HEIGHT: f32 = 140.0;

/// Draws the Settings page inside the page region.
pub fn page(ui: &mut Ui, app: &mut Mecta) {
    let before = app.state.prefs.clone();
    let ink = app.bg_ink();
    ScrollArea::new()
        .id("settings-scroll")
        .insets(28.0, 136.0)
        .fade(14.0, 26.0)
        .show(ui, |ui| {
            ui.with_max_width(900.0, |ui| {
                ui.spacing = 18.0;
                header(ui, ink);
                grid(ui, app);
                ui.space(0.0);
                ui.styled_text(
                    "Mecta · Liquid Glass UI",
                    TextStyle::new(12.5).align(TextAlign::Center),
                    ink.secondary.fade(0.8),
                );
            });
        });
    // Preferences are written as soon as they change, and the frame runs
    // again so every widget already uses the new theme.
    if app.state.prefs != before {
        app.state.prefs.glass_tint = app.state.prefs.glass_tint.clamp(0.0, 1.0);
        app.state.save();
        ui.ctx.request_relayout();
    }
}

/// Large page title.
fn header(ui: &mut Ui, ink: BackgroundInk) {
    let width = ui.available_width();
    let rect = ui.allocate(vec2(width, 62.0));
    let text_color = ink.primary;
    let secondary = ink.secondary;
    let title = ui.layout_text("Настройки", &TextStyle::new(34.0).weight(Weight::Bold));
    let subtitle = ui.layout_text("Фон, оформление, стекло и доступность", &TextStyle::new(14.5));
    let total = title.size.y + 1.0 + subtitle.size.y;
    let top = rect.center().y - total * 0.5;
    let mut p = ui.painter();
    p.text(vec2(rect.min.x, top), &title, text_color);
    p.text(vec2(rect.min.x + 1.0, top + title.size.y + 1.0), &subtitle, secondary.fade(0.92));
}

/// The bento grid with every settings block.
fn grid(ui: &mut Ui, app: &mut Mecta) {
    let compact = blocks::columns(ui.available_width()) == 1;
    let cells = [
        Cell::new(2, if compact { BG_HEIGHT_COMPACT } else { BG_HEIGHT }),
        Cell::new(1, LOOK_HEIGHT),
        Cell::new(1, GLASS_HEIGHT),
        Cell::new(1, MOTION_HEIGHT),
        Cell::new(1, if compact { RESET_HEIGHT_COMPACT } else { RESET_HEIGHT }),
        Cell::new(2, if compact { ABOUT_HEIGHT_COMPACT } else { ABOUT_HEIGHT }),
    ];
    blocks::bento(ui, &cells, |ui, index, rect| match index {
        0 => {
            blocks::block(ui, "settings-bg", rect, Material::THICK, |ui| {
                background_block(ui, app, compact);
            });
        }
        1 => {
            blocks::block(ui, "settings-look", rect, Material::THICK, |ui| {
                appearance_block(ui, app);
            });
        }
        2 => {
            blocks::block(ui, "settings-glass", rect, Material::THICK, |ui| {
                glass_block(ui, app);
            });
        }
        3 => {
            blocks::block(ui, "settings-motion", rect, Material::THICK, |ui| {
                motion_block(ui, app);
            });
        }
        4 => {
            blocks::block(ui, "settings-reset", rect, Material::THICK, |ui| {
                reset_block(ui, app);
            });
        }
        _ => {
            blocks::block(ui, "settings-about", rect, Material::THICK, |ui| {
                about_block(ui, app, compact);
            });
        }
    });
}

/// Background mode with its own controls: gradient, solid color or photo.
fn background_block(ui: &mut Ui, app: &mut Mecta, compact: bool) {
    blocks::header(
        ui,
        Icon::Photo,
        Color::hex(0x0A84FF),
        "Фон",
        "Градиент, цвет или фото",
    );
    let mut mode = app.state.prefs.background.index();
    if labeled_segmented(
        ui,
        "Оформление фона",
        &mut mode,
        &BackgroundMode::LABELS,
        340.0,
    ) {
        app.state.prefs.background = BackgroundMode::from_index(mode);
    }
    let background = app.state.prefs.background;
    let well_h = if compact { BG_WELL_HEIGHT_COMPACT } else { BG_WELL_HEIGHT };
    let well = ui.allocate(vec2(ui.available_width(), well_h));
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    {
        let mut p = ui.painter();
        p.fill(well, 16.0, fill);
        p.stroke(well, 16.0, 1.0, stroke);
    }
    ui.in_rect(
        ("bg-well", background.index()),
        well.shrink2(vec2(14.0, 12.0)),
        |ui| {
            ui.spacing = 8.0;
            match background {
                BackgroundMode::Gradient => gradient_options(ui, app),
                BackgroundMode::Solid => solid_options(ui, app),
                BackgroundMode::Photo => photo_options(ui, app),
            }
        },
    );
}

/// A caption on the left with a segmented control on the right. Returns
/// `true` when a segment was picked.
fn labeled_segmented(
    ui: &mut Ui,
    title: &str,
    selected: &mut usize,
    labels: &[&str],
    max_width: f32,
) -> bool {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 38.0));
    let l = ui.layout_text(title, &TextStyle::new(14.0).weight(Weight::Medium));
    let c = ui.surface.text_color();
    let id = ui.next_id();
    if let Some(n) = ui.access(id, Role::Label, r) {
        n.label(title);
    }
    let room = (w - l.size.x - 18.0).max(180.0);
    let ctl_w = max_width.min(room);
    let ctl = Rect::from_min_size(
        vec2(r.max.x - ctl_w, r.center().y - 17.0),
        vec2(ctl_w, 34.0),
    );
    let resp = ui.in_rect(id.with("control"), ctl, |ui| {
        ui.add(Segmented::new(selected, labels).width(ctl_w))
    });
    ui.painter().text(
        vec2(r.min.x + 1.0, r.center().y - l.size.y * 0.5),
        &l,
        c,
    );
    resp.changed()
}

/// Two color wells and ready-made gradients.
fn gradient_options(ui: &mut Ui, app: &mut Mecta) {
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        let prefs = &mut app.state.prefs;
        let mut from = Color::hex(prefs.gradient_from & 0x00FF_FFFF);
        if color_well(ui, &mut from, "Начальный цвет градиента") {
            prefs.gradient_from = from.to_hex() & 0x00FF_FFFF;
        }
        hex_label(ui, from);
        let c = ui.surface.secondary_color();
        let r = ui.allocate(vec2(14.0, 20.0));
        ui.painter().icon(r.center(), 14.0, Icon::ChevronRight, c);
        let mut to = Color::hex(prefs.gradient_to & 0x00FF_FFFF);
        if color_well(ui, &mut to, "Конечный цвет градиента") {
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
            let (chip, clicked) = gradient_chip(ui, preset.from, preset.to, preset.name, selected);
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
        "Первый цвет ложится в левый верхний угол, второй — в правый нижний. Нажмите на цветной образец, чтобы выбрать свой оттенок.",
        TextStyle::new(12.5),
        secondary,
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
        if color_well(ui, &mut solid, "Цвет фона") {
            prefs.solid_color = solid.to_hex() & 0x00FF_FFFF;
        }
        hex_label(ui, solid);
    });
    ui.horizontal(|ui| {
        ui.spacing = 7.0;
        let mut chosen = None;
        for preset in &SOLIDS {
            let selected = app.state.prefs.solid_color == preset.color;
            let color = Color::hex(preset.color);
            let (rect, clicked) = swatch(ui, color, preset.name, selected);
            if clicked {
                app.state.prefs.solid_color = preset.color;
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
        "Однотонный фон остаётся ровным по всей площади — стекло само добавляет ему глубину и мягкие блики.",
        TextStyle::new(12.5),
        secondary,
    );
}

/// Photo picker with the current file name and a remove button.
fn photo_options(ui: &mut Ui, app: &mut Mecta) {
    let had_path = !app.state.prefs.background_photo.trim().is_empty();
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        if ui
            .add(GlassButton::new("Выбрать фото…").icon(Icon::Folder).small())
            .clicked()
        {
            app.pick_photo(ui.ctx);
        }
        if had_path
            && ui
                .add(
                    GlassButton::new("Убрать")
                        .icon(Icon::Trash)
                        .tinted(Color::RED)
                        .small(),
                )
                .clicked()
        {
            app.clear_photo(ui.ctx);
        }
    });

    // The row may have changed the state above, so read it fresh.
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
        let line = format!("Сейчас: {name} · {w}×{h}");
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
        let hint = "Фото заполняет окно без искажений. Другой файл можно просто перетащить в окно.";
        ui.styled_text(hint, TextStyle::new(12.5), secondary);
    } else if let Some(err) = error {
        let line = format!("Не удалось открыть фото: {}.", short(&err, 120));
        ui.styled_text(&line, TextStyle::new(12.5).weight(Weight::Medium), danger);
        ui.styled_text(
            "Выберите другой файл или перетащите изображение в окно. Пока показан градиент.",
            TextStyle::new(12.5),
            secondary,
        );
    } else if has_path {
        ui.styled_text(
            "Фото не найдено. Выберите файл заново или перетащите изображение в окно — пока показан градиент.",
            TextStyle::new(12.5),
            secondary,
        );
    } else {
        ui.styled_text(
            "Фото пока не выбрано — показан градиент. Поддерживаются PNG, JPEG, WebP, GIF и BMP; файл можно перетащить прямо в окно.",
            TextStyle::new(12.5),
            secondary,
        );
    }
}

/// Theme switch, accent swatches and a small preview of the accent color.
fn appearance_block(ui: &mut Ui, app: &mut Mecta) {
    blocks::header(
        ui,
        Icon::Palette,
        Color::hex(0xFF375F),
        "Оформление",
        "Тема и акцент",
    );
    blocks::toggle_row(
        ui,
        Icon::Moon,
        Color::hex(0x5E5CE6),
        "Тёмное оформление",
        &mut app.state.prefs.dark,
    );
    ui.separator();
    let secondary = ui.surface.secondary_color();
    ui.styled_text(
        "Акцентный цвет",
        TextStyle::new(13.0).weight(Weight::Semibold),
        secondary,
    );
    ui.horizontal(|ui| {
        ui.spacing = 10.0;
        let mut chosen = None;
        for (i, (color, name)) in ACCENTS.iter().enumerate() {
            let selected = app.state.prefs.accent == i;
            let (rect, clicked) = swatch(ui, *color, name, selected);
            if clicked {
                app.state.prefs.accent = i;
                ui.ctx.request_relayout();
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
                Id::new("accent-selection"),
                rect.expand(3.5),
                Corner::Capsule,
                ring,
            );
        }
    });
    ui.styled_text(
        "Цвет кнопок, переключателей и выделения.",
        TextStyle::new(12.5),
        secondary,
    );
    accent_preview(ui);
}

/// A quiet inset strip with a sample button, switch and slider in the
/// current accent color.
fn accent_preview(ui: &mut Ui) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 50.0));
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let accent = ui.ctx.theme.accent;
    let dark = ui.surface.darkness() > 0.5;
    let label = ui.layout_text("Кнопка", &TextStyle::new(12.0).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.fill(r, 14.0, fill);
    p.stroke(r, 14.0, 1.0, stroke);
    let cy = r.center().y;

    // Sample button.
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

    // Sample switch.
    let track = Rect::from_min_size(vec2(btn.max.x + 12.0, cy - 10.0), vec2(36.0, 20.0));
    p.fill(track, Corner::Capsule, accent);
    let knob = Rect::from_center_size(vec2(track.max.x - 10.0, cy), Vec2::splat(16.0));
    p.fill(knob, Corner::Capsule, Color::WHITE);

    // Sample slider.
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

/// Glass tint and the two contrast related switches.
fn glass_block(ui: &mut Ui, app: &mut Mecta) {
    let accent = ui.ctx.theme.accent;
    ui.spacing = 8.0;
    blocks::header(
        ui,
        Icon::Drop,
        Color::hex(0x0EA5E9),
        "Стекло",
        "Плотность и контраст",
    );

    // Caption with the current percentage at the right.
    let w = ui.available_width();
    let percent = (app.state.prefs.glass_tint.clamp(0.0, 1.0) * 100.0).round();
    let label = ui.layout_text(
        "Насыщенность стекла",
        &TextStyle::new(13.0).weight(Weight::Semibold),
    );
    let value = ui.layout_text(
        &format!("{percent:.0}%"),
        &TextStyle::new(13.0).weight(Weight::Semibold),
    );
    let r = ui.allocate(vec2(w, label.size.y.max(value.size.y)));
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
    ui.ctx.access_label(slider.id, "Насыщенность стекла");

    blocks::toggle_row(
        ui,
        Icon::Layers,
        Color::hex(0x2563EB),
        "Уменьшение прозрачности",
        &mut app.state.prefs.reduce_transparency,
    );
    blocks::toggle_row(
        ui,
        Icon::Eye,
        Color::hex(0xFF9500),
        "Повышение контрастности",
        &mut app.state.prefs.increase_contrast,
    );
    let secondary = ui.surface.secondary_color();
    ui.styled_text(
        "Насыщенность меняет плотность стекла. «Уменьшение прозрачности» делает панели почти непрозрачными.",
        TextStyle::new(12.5),
        secondary,
    );
}

/// Calm motion switch with a small live preview of the motion style.
fn motion_block(ui: &mut Ui, app: &mut Mecta) {
    blocks::header(
        ui,
        Icon::Flash,
        Color::hex(0xAF52DE),
        "Движение",
        "Плавность",
    );
    blocks::toggle_row(
        ui,
        Icon::Flash,
        Color::hex(0xAF52DE),
        "Уменьшение движения",
        &mut app.state.prefs.reduce_motion,
    );
    let secondary = ui.surface.secondary_color();
    ui.styled_text(
        "Убирает пружинистые эффекты и делает переходы короткими и спокойными.",
        TextStyle::new(12.5),
        secondary,
    );
    motion_preview(ui, app.state.prefs.reduce_motion);
}

/// A quiet inset strip with a thumb that glides on a spring when motion is
/// full, and rests at the calm end when motion is reduced.
fn motion_preview(ui: &mut Ui, calm: bool) {
    let w = ui.available_width();
    let r = ui.allocate(vec2(w, 46.0));
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let accent = ui.ctx.theme.accent;
    let dark = ui.surface.darkness() > 0.5;
    {
        let mut p = ui.painter();
        p.fill(r, 14.0, fill);
        p.stroke(r, 14.0, 1.0, stroke);
    }
    let track = Rect::from_min_size(
        vec2(r.min.x + 18.0, r.center().y - 3.0),
        vec2(r.width() - 36.0, 6.0),
    );
    let id = ui.make_id("motion-preview");
    let target = if calm { 0.0 } else { 1.0 };
    let v = ui.ctx.animate(id, target, Tuning::new(0.34, 0.72)).clamp(0.0, 1.0);
    let x = track.min.x + 12.0 + (track.width() - 24.0) * v;
    let thumb = Rect::from_center_size(vec2(x, track.center().y), vec2(24.0, 18.0));
    let mut p = ui.painter();
    p.fill(
        track,
        Corner::Capsule,
        if dark { Color::white(0.10) } else { Color::black(0.08) },
    );
    let dot = if dark { Color::white(0.30) } else { Color::black(0.20) };
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let c = vec2(
            track.min.x + 12.0 + (track.width() - 24.0) * t,
            track.center().y,
        );
        p.fill(Rect::from_center_size(c, Vec2::splat(4.0)), Corner::Capsule, dot);
    }
    p.shadow(
        thumb.translate(vec2(0.0, 2.0)),
        Corner::Capsule,
        6.0,
        accent.alpha(0.35),
    );
    p.fill(thumb, Corner::Capsule, accent);
    p.stroke(thumb, Corner::Capsule, 1.0, Color::white(0.30));
}

/// Brand block with the app logo, the clickable name, the custom SVG banner
/// and the configuration file location.
fn about_block(ui: &mut Ui, app: &mut Mecta, stacked: bool) {
    let path = config_path().display().to_string();
    let accent = ui.ctx.theme.accent;
    blocks::header(ui, Icon::Info, Color::hex(0x0A84FF), "О приложении", "");
    let width = ui.available_width();
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let danger = blocks::danger_color(ui);

    let name = ui.layout_text(APP_NAME, &TextStyle::new(21.0).weight(Weight::Bold));
    let tagline = ui.layout_text("Подписки и подключение в стекле", &TextStyle::new(13.0));
    let version = ui.layout_text(&format!("Версия {VERSION}"), &TextStyle::new(12.0));
    let text_h = name.size.y + 2.0 + tagline.size.y + 1.0 + version.size.y;
    let logo_size: f32 = if stacked { 60.0 } else { 64.0 };
    let brand_h = logo_size.max(text_h);

    // The banner sits to the right of the brand on wide layouts and under it
    // in a narrow window.
    let (brand_x, brand_cy, svg_area) = if stacked {
        let row = ui.allocate(vec2(width, brand_h));
        let panel = ui.allocate(vec2(width, ABOUT_PANEL_HEIGHT));
        (row.min.x, row.center().y, panel)
    } else {
        let row = ui.allocate(vec2(width, ABOUT_PANEL_HEIGHT));
        let left_w = 340.0_f32.min(row.width() * 0.48);
        let panel = Rect::from_min_size(
            vec2(row.min.x + left_w + 16.0, row.min.y),
            vec2((row.width() - left_w - 16.0).max(40.0), row.height()),
        );
        (row.min.x, row.center().y, panel)
    };

    if let Some(svg) = app.brand.svg {
        about::draw_svg(ui, &svg, svg_area, 20.0);
    } else {
        let fill = blocks::inset_fill(ui);
        let stroke = blocks::inset_stroke(ui);
        let mut p = ui.painter();
        p.fill(svg_area, 20.0, fill);
        p.stroke(svg_area, 20.0, 1.0, stroke);
        p.icon(svg_area.center(), 34.0, Icon::Photo, secondary.fade(0.7));
    }

    // App mark: the real logo, or the old gradient glyph if it failed to load.
    let logo_radius = (logo_size * 0.235).min(16.0);
    let logo_rect = Rect::from_min_size(
        vec2(brand_x, brand_cy - logo_size * 0.5),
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
            p.image(logo_rect, logo_radius, image, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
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
            p.icon(logo_rect.center(), logo_size * 0.52, Icon::Flash, Color::WHITE);
        }
    }

    let x = logo_rect.max.x + 14.0;
    let text_top = brand_cy - text_h * 0.5;
    let name_rect = Rect::from_min_size(vec2(x, text_top), name.size);
    let name_id = ui.make_id("about-name");
    let name_resp = ui.interact(name_id, name_rect.expand2(vec2(5.0, 3.0)), Sense::Click);
    if name_resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    ui.ctx.focusable(name_id);
    if let Some(node) = ui.access(name_id, Role::Button, name_rect) {
        node.label(APP_NAME).value("Нажмите, чтобы встряхнуть");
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
        p.text(vec2(x, text_top + name.size.y + 2.0), &tagline, secondary);
        p.text(
            vec2(x, text_top + name.size.y + 2.0 + tagline.size.y + 1.0),
            &version,
            secondary.fade(0.72),
        );
    }

    // Caption under the banner: its source or why a custom file failed.
    let status = if let Some(err) = &app.brand.svg_error {
        (
            format!(
                "Свой about.svg не открылся: {} — показан шаблон",
                short(err, 96)
            ),
            danger,
        )
    } else if app.brand.svg_source == SvgSource::Custom {
        let path = app
            .brand
            .svg_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "about.svg".to_string());
        (format!("Свой баннер: {path}"), secondary)
    } else {
        (
            "Шаблон about.svg — замените своим SVG в папке проекта или рядом с config.json"
                .to_string(),
            secondary,
        )
    };
    let status_l = fit_text(ui, &status.0, &TextStyle::new(12.0), width);
    let status_rect = ui.allocate(status_l.size);
    ui.painter().text(status_rect.min, &status_l, status.1);

    ui.separator();

    // Config file row: caption and copy button.
    let row = ui.allocate(vec2(width, 36.0));
    let label = ui.layout_text("Файл настроек", &TextStyle::new(13.0).weight(Weight::Semibold));
    let secondary = ui.surface.secondary_color();
    ui.painter().text(
        vec2(row.min.x + 1.0, row.center().y - label.size.y * 0.5),
        &label,
        secondary,
    );
    let bl = ui.layout_text(
        "Копировать путь",
        &TextStyle::new(12.0).weight(Weight::Semibold),
    );
    let bw = bl.size.x + 7.0 + 14.0 + 22.0;
    let bh = ui.ctx.theme.control_height * 0.8;
    let button_rect = Rect::from_min_size(
        vec2(row.max.x - bw, row.center().y - bh * 0.5),
        vec2(bw, bh),
    );
    ui.in_rect("about-copy", button_rect, |ui| {
        if ui
            .add(
                GlassButton::new("Копировать путь")
                    .icon(Icon::Copy)
                    .small()
                    .width(bw),
            )
            .on_hover_text(ui, "Скопировать путь к config.json")
            .clicked()
        {
            ui.ctx.copy_text(path.clone());
            ui.ctx.toast(Some(Icon::Check), "Путь скопирован");
        }
    });
    let path_l = fit_text(ui, &path, &TextStyle::new(12.0), width);
    let pr = ui.allocate(path_l.size);
    ui.painter().text(pr.min, &path_l, secondary.fade(0.85));
}

/// Destructive reset action, confirmed through an alert. The warning and the
/// button sit inside a quiet inset well centered in the card.
fn reset_block(ui: &mut Ui, app: &mut Mecta) {
    blocks::header(
        ui,
        Icon::Warning,
        Color::hex(0xFF453A),
        "Сброс",
        "Удалить подписки и настройки",
    );
    let width = ui.available_width();
    let well_h = (ui.max_rect.max.y - ui.cursor.y - ui.spacing).max(84.0);
    let well = ui.allocate(vec2(width, well_h));
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let secondary = ui.surface.secondary_color();
    let text =
        "Удалить все подписки и вернуть оформление по умолчанию. Отменить это действие нельзя.";
    let inner_w = (width - 28.0).max(80.0);
    let text_l = ui.layout_text(text, &TextStyle::new(12.5).wrap(inner_w));
    let bl = ui.layout_text(
        "Сбросить всё",
        &TextStyle::new(12.0).weight(Weight::Semibold),
    );
    let bw = bl.size.x + 7.0 + 14.0 + 22.0;
    let bh = ui.ctx.theme.control_height * 0.8;
    let total = text_l.size.y + 10.0 + bh;
    let top = well.center().y - total * 0.5;
    {
        let mut p = ui.painter();
        p.fill(well, 16.0, fill);
        p.stroke(well, 16.0, 1.0, stroke);
        p.text(vec2(well.min.x + 14.0, top), &text_l, secondary);
    }
    let button_rect = Rect::from_min_size(
        vec2(well.min.x + 14.0, top + text_l.size.y + 10.0),
        vec2(bw, bh),
    );
    let clicked = ui.in_rect("reset-action", button_rect, |ui| {
        ui.add(
            GlassButton::new("Сбросить всё")
                .icon(Icon::Trash)
                .tinted(Color::RED)
                .small()
                .width(bw),
        )
        .clicked()
    });
    if clicked {
        app.reset_open = true;
    }
}

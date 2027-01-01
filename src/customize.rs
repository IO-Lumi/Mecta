//! Shared Home editor, available both in Settings and as a sheet on Home.

use crate::background::LoadedPhoto;
use crate::feedback::Notify;
use crate::i18n::tr;
use crate::jobs::{PhotoSource, Photos};
use crate::settings::{
    adjustment, category_label, group_caption, labeled_segmented_inline, settings_toggle,
};
use crate::state::{NavLayout, UiPrefs};
use crate::widgets::{GlassButton, fit_text};
use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomePrefs {
    pub cards: bool,
    pub style: usize,
    pub clear_lens: bool,
    pub ring: usize,
    pub power_right: bool,
    pub power_size: f32,
    pub timer: bool,
    pub options: bool,
    pub actions: bool,
    pub protocol: bool,
    pub flags: bool,
    pub row_height: f32,
    pub favorites_first: bool,
    pub wide: bool,
    pub fold_groups: bool,
    pub sidebar_right: bool,
    pub start_tab: usize,
    pub start_section: usize,
    pub wide_settings: bool,
}

impl Default for HomePrefs {
    fn default() -> Self {
        Self {
            cards: false,
            style: 5,
            clear_lens: false,
            ring: 0,
            power_right: false,
            power_size: 160.0,
            timer: true,
            options: true,
            actions: true,
            protocol: true,
            flags: true,
            row_height: 54.0,
            favorites_first: true,
            wide: true,
            fold_groups: false,
            sidebar_right: false,
            start_tab: 0,
            start_section: 0,
            wide_settings: false,
        }
    }
}

impl HomePrefs {
    pub fn normalize(&mut self) {
        if self.style > 5 {
            self.style = 4;
        }
        if self.start_tab > 2 {
            self.start_tab = 0;
        }
        self.ring = self.ring.min(2);
        self.start_section = self.start_section.min(9);
        self.power_size = self.power_size.clamp(104.0, 186.0);
        self.row_height = self.row_height.clamp(46.0, 76.0);
    }

    fn reset_home(&mut self) {
        *self = Self {
            sidebar_right: self.sidebar_right,
            start_tab: self.start_tab,
            start_section: self.start_section,
            wide_settings: self.wide_settings,
            ..Self::default()
        };
    }
}

/// The power panel can have its own artwork while the window uses a
/// different photo, a gradient or a plain background.
#[derive(Default)]
pub struct PowerPhoto {
    pub image: Option<LoadedPhoto>,
    jobs: Photos,
    attempted: Option<PathBuf>,
}
impl PowerPhoto {
    pub fn clear(&mut self, ctx: &mut Context) {
        self.jobs.cancel();
        self.attempted = None;
        if let Some(old) = self.image.take() {
            ctx.remove_image(old.image);
        }
    }
    pub fn update(&mut self, ctx: &mut Context, prefs: &mut UiPrefs) -> bool {
        if prefs.home.style != 3 {
            if self.attempted.is_some() || self.jobs.busy() {
                self.clear(ctx);
                self.jobs.poll();
            }
            return false;
        }
        let mut changed = false;
        if let Some(done) = self.jobs.poll()
            && let Some((path, result)) = done.result
        {
            match result {
                Ok(data) => {
                    if let Some(old) = self.image.take() {
                        ctx.remove_image(old.image);
                    }
                    if done.adopt {
                        prefs.power_photo = path.to_string_lossy().into_owned();
                        changed = true;
                    }
                    self.attempted = Some(path.clone());
                    self.image = Some(LoadedPhoto {
                        image: ctx.add_image(data.width, data.height, data.rgba),
                        width: data.width,
                        height: data.height,
                        luminance: data.luminance,
                        path,
                    });
                }
                Err(_) => ctx.notify(
                    Some(Icon::Warning),
                    tr(
                        "Не удалось открыть фото кнопки",
                        "Unable to open the button photo",
                    ),
                ),
            }
            ctx.request_relayout();
        }
        let want = Path::new(&prefs.power_photo);
        if !self.jobs.busy()
            && !prefs.power_photo.is_empty()
            && self.attempted.as_deref() != Some(want)
        {
            self.attempted = Some(want.to_owned());
            self.jobs
                .request(ctx, PhotoSource::File(want.to_owned()), false);
        }
        if self.jobs.busy() && ctx.waker().is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
        }
        changed
    }
}

pub fn sheet_editor(ctx: &mut Context, app: &mut crate::Mecta) {
    let width = (ctx.screen.width() - 36.0).clamp(300.0, 760.0);
    let height = (ctx.screen.height() - 38.0).clamp(280.0, 810.0);
    let mut open = app.customize_open;
    let mut close = false;
    sheet(
        ctx,
        Id::new("customize-home"),
        &mut open,
        width,
        height,
        |ui| {
            let prefs = &mut app.state.prefs;
            let before = (
                prefs.home,
                prefs.effects.quick_ping,
                prefs.effects.show_details,
            );
            let head = ui.allocate(vec2(ui.available_width(), 38.0));
            let title = fit_text(
                ui,
                tr("Главный экран", "Home screen"),
                &TextStyle::new(21.0).weight(Weight::Bold),
                head.width() - 102.0,
            );
            let fg = ui.surface.text_color();
            ui.painter().text(
                vec2(head.min.x, head.center().y - title.size.y * 0.5),
                &title,
                fg,
            );
            let done = Rect::from_min_size(
                vec2(head.max.x - 90.0, head.min.y),
                vec2(90.0, head.height()),
            );
            close = ui.in_rect("customize-done", done, |ui| {
                ui.add(
                    GlassButton::new(tr("Готово", "Done"))
                        .prominent()
                        .width(done.width()),
                )
                .clicked()
            });
            ScrollArea::new()
                .id("customize-scroll")
                .height((ui.available_height() - ui.spacing).max(80.0))
                .insets(4.0, 10.0)
                .fade(8.0, 12.0)
                .show(ui, |ui| {
                    ui.spacing = 7.0;
                    editor(ui, prefs, &mut app.power_photo);
                });
            if (
                prefs.home,
                prefs.effects.quick_ping,
                prefs.effects.show_details,
            ) != before
            {
                app.save();
                ui.ctx.request_relayout();
            }
        },
    );
    app.customize_open = open && !close;
}

fn dial_sample(ui: &mut Ui, home: &HomePrefs, fx: &crate::state::Effects) {
    use crate::scene::{Pose, Touch, inks};
    let width = ui.available_width();
    let area = ui.allocate(vec2(width, 152.));
    if !area.intersects(&ui.clip) {
        return;
    }
    let id = ui.make_id("dial-sample");
    let swatch = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let pose = Pose::sample(ui.ctx, id.with("pose"), area, fx);
    let d = (home.power_size * 0.61).clamp(64., 111.);
    let offset = if home.power_right { width - 85. } else { 85. };
    let at = Rect::from_center_size(vec2(area.min.x + offset, area.center().y), Vec2::splat(d));
    let label = tr("Проверить кнопку", "Try the button");
    let response = ui.interact(id, at, Sense::Click);
    let mut enabled: bool = ui.ctx.get(id.with("value"));
    if response.clicked() {
        enabled = !enabled;
        ui.ctx.set(id.with("value"), enabled);
    }
    crate::surprises::observe(ui, crate::surprises::Spot::Sample, at);
    ui.ctx.focusable(id);
    if response.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(node) = ui.access(id, Role::Switch, at) {
        node.label(label).toggled(enabled);
    }
    let active = ui
        .ctx
        .animate_bool(id.with("active"), enabled, fx.spring())
        .clamp(0., 1.);
    let touch = Touch::sample(ui, &response, true, fx);
    let x = area.min.x + if home.power_right { 22. } else { 166. };
    let title = fit_text(
        ui,
        label,
        &TextStyle::new(17.).weight(Weight::Semibold),
        width - 185.,
    );
    let sub = ui.layout_text(
        tr("Предпросмотр без подключения", "Preview without connecting"),
        &TextStyle::new(13.).wrap((width - 188.).max(60.)),
    );
    let y = area.center().y - (title.size.y + sub.size.y + 6.) * 0.5;
    let mut p = ui.painter();
    p.ribbon(area, fx.radius, inks(swatch), pose.phase, 0.42, pose.offset);
    p.gradient(
        area,
        fx.radius,
        Color::black(0.58),
        Color::black(0.02),
        vec2(if home.power_right { 1. } else { -1. }, 0.),
    );
    p.text(vec2(x, y), &title, Color::WHITE);
    p.text(vec2(x, y + title.size.y + 6.), &sub, Color::white(0.83));
    crate::home::Dial {
        id,
        area: at,
        touch,
        active,
        symbol: None,
        ink: Color::WHITE,
        busy: false,
    }
    .draw(ui, home, fx);
    ui.focus_ring(id, at.expand(4.), Corner::Capsule);
}

pub fn editor(ui: &mut Ui, prefs: &mut UiPrefs, photo: &mut PowerPhoto) {
    let home = &mut prefs.home;
    let fx = &mut prefs.effects;
    dial_sample(ui, home, fx);
    group_caption(ui, tr("Фон кнопки", "Button background"));
    let styles = [
        tr("Сияние", "Aurora"),
        tr("Градиент", "Gradient"),
        tr("Горы", "Mountains"),
        tr("Фото", "Photo"),
        tr("Без фона", "None"),
        tr("Шёлк", "Silk"),
    ];
    if let Some(style) = choices(ui, "style", &styles, home.style, |ui, r, style| {
        preview(ui, r, home, style, photo.image.as_ref());
    }) {
        home.style = style;
    }
    if home.style == 3 {
        ui.horizontal(|ui| {
            if ui
                .add(
                    GlassButton::new(tr("Выбрать фото кнопки…", "Choose button photo…"))
                        .icon(Icon::Folder),
                )
                .clicked()
                && !photo.jobs.busy()
                && crate::pro::custom_background_allowed()
            {
                let dir = Path::new(&prefs.power_photo).parent().map(Path::to_owned);
                photo.jobs.request(ui.ctx, PhotoSource::Picker(dir), true);
            }
            if !prefs.power_photo.is_empty()
                && ui
                    .add(GlassButton::new(tr("Убрать фото", "Remove photo")).icon(Icon::Trash))
                    .clicked()
            {
                photo.clear(ui.ctx);
                prefs.power_photo.clear();
                home.style = 4;
            }
        });
    } else if photo.jobs.busy() {
        photo.clear(ui.ctx);
    }
    panel(ui, |ui| {
        settings_toggle(
            ui,
            tr("Прозрачная кнопка", "Transparent button"),
            tr(
                "Оставить только контур и значок",
                "Keep only the outline and power icon",
            ),
            &mut home.clear_lens,
        );
        labeled_segmented_inline(
            ui,
            tr("Ободок", "Ring"),
            &mut home.ring,
            &[tr("Ореол", "Halo"), tr("Шкала", "Ticks"), tr("Нет", "Off")],
            268.,
        );
        adjustment(
            ui,
            tr("Размер кнопки", "Button size"),
            &mut home.power_size,
            104.0,
            186.0,
            "pt",
        );
        switches(
            ui,
            [
                (tr("Кнопка справа", "Power on right"), &mut home.power_right),
                (tr("Таймер", "Session timer"), &mut home.timer),
                (tr("Режим и движок", "Mode and engine"), &mut home.options),
                (tr("Пинг сервера", "Quick ping"), &mut fx.quick_ping),
                (tr("Быстрые действия", "Quick actions"), &mut home.actions),
                (tr("На всю ширину", "Full width"), &mut home.wide),
            ],
        );
    });

    group_caption(ui, tr("Подписки и серверы", "Subscriptions and servers"));
    let layouts = [tr("Список", "List"), tr("Карточки", "Cards")];
    if let Some(layout) = choices(
        ui,
        "layout",
        &layouts,
        usize::from(home.cards),
        |ui, r, i| {
            server_preview(ui, r, home, i == 1);
        },
    ) {
        home.cards = layout == 1;
    }
    panel(ui, |ui| {
        switches(
            ui,
            [
                (tr("Флаги стран", "Country flags"), &mut home.flags),
                (tr("Протоколы", "Protocols"), &mut home.protocol),
                (
                    tr("Детали подключения", "Connection details"),
                    &mut fx.show_details,
                ),
                (
                    tr("Избранное вверху", "Favorites first"),
                    &mut home.favorites_first,
                ),
            ],
        );
        if !home.cards {
            settings_toggle(
                ui,
                tr("Свернуть подписки", "Collapse groups"),
                tr(
                    "При открытии развернуть только активную",
                    "Initially expand only the active subscription",
                ),
                &mut home.fold_groups,
            );
            adjustment(
                ui,
                tr("Высота строк", "Row height"),
                &mut home.row_height,
                46.0,
                76.0,
                "pt",
            );
        }
    });

    if ui
        .add(
            GlassButton::new(tr("Сбросить главную", "Reset Home"))
                .icon(Icon::Home)
                .small(),
        )
        .clicked()
    {
        home.reset_home();
        photo.clear(ui.ctx);
        prefs.power_photo.clear();
        let defaults = crate::state::Effects::default();
        fx.quick_ping = defaults.quick_ping;
        fx.show_details = defaults.show_details;
    }
}

pub fn interface(ui: &mut Ui, prefs: &mut UiPrefs) {
    let home = &mut prefs.home;
    let fx = &mut prefs.effects;
    group_caption(ui, tr("Навигация", "Navigation"));
    let nav = match prefs.nav_layout {
        NavLayout::Dock => 2,
        NavLayout::Sidebar => usize::from(home.sidebar_right),
    };
    let positions = [
        tr("Слева", "Left"),
        tr("Справа", "Right"),
        tr("Док", "Dock"),
    ];
    if let Some(index) = choices(ui, "navigation", &positions, nav, |ui, r, i| {
        nav_preview(ui, r, i, fx.mini_sidebar);
    }) {
        prefs.nav_layout = if index == 2 {
            NavLayout::Dock
        } else {
            NavLayout::Sidebar
        };
        home.sidebar_right = index == 1;
    }
    panel(ui, |ui| {
        labeled_segmented_inline(
            ui,
            tr("Вкладки", "Tabs"),
            &mut fx.tab_style,
            &[
                tr("С подписью", "Labeled"),
                tr("Текст", "Text"),
                tr("Значки", "Icons"),
            ],
            330.,
        );
        ui.space(7.);
        let explanation = if prefs.increase_contrast || prefs.reduce_transparency {
            tr(
                "Эффект скрыт настройками доступности",
                "Hidden by accessibility settings",
            )
        } else if fx.quality == 3 {
            tr(
                "Эффект скрыт в режиме энергосбережения",
                "Hidden while saving power",
            )
        } else {
            tr(
                "Блики и преломление в заголовках и названии Mecta",
                "Highlights and refraction in headings and the Mecta name",
            )
        };
        settings_toggle(
            ui,
            tr("Стеклянный текст", "Glass text"),
            explanation,
            &mut fx.glass_text,
        );
        switches(
            ui,
            [
                (tr("Узкая панель", "Slim sidebar"), &mut fx.mini_sidebar),
                (
                    tr("Широкие настройки", "Wide settings"),
                    &mut home.wide_settings,
                ),
                (tr("Компактный режим", "Compact layout"), &mut fx.compact),
                (tr("Широкая главная", "Full-width Home"), &mut home.wide),
            ],
        );
        adjustment(
            ui,
            tr("Размер текста", "Text size"),
            &mut fx.text_size,
            13.0,
            17.0,
            "pt",
        );
        adjustment(
            ui,
            tr("Скругление", "Corner radius"),
            &mut fx.radius,
            10.0,
            32.0,
            "pt",
        );
    });

    group_caption(ui, tr("При запуске", "On launch"));
    panel(ui, |ui| {
        let tabs = crate::shell::tabs().map(|(_, label)| label);
        labeled_segmented_inline(ui, tr("Вкладка", "Tab"), &mut home.start_tab, &tabs, 286.0);
        let names = std::array::from_fn::<_, 10, _>(category_label);
        let row = ui.allocate(vec2(ui.available_width(), 46.0));
        let width = (row.width() * 0.56).clamp(168.0, 286.0);
        let label = fit_text(
            ui,
            tr("Раздел настроек", "Settings section"),
            &TextStyle::new(14.0).weight(Weight::Medium),
            row.width() - width - 12.0,
        );
        let fg = ui.surface.text_color();
        ui.painter().text(
            vec2(row.min.x + 2.0, row.center().y - label.size.y * 0.5),
            &label,
            fg,
        );
        let picker =
            Rect::from_min_size(vec2(row.max.x - width, row.min.y + 4.0), vec2(width, 38.0));
        ui.in_rect("launch-section", picker, |ui| {
            ComboBox::new(&mut home.start_section, &names)
                .width(width)
                .show(ui);
        });
    });
}

fn panel(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    ui.card(|ui| {
        ui.spacing = 0.0;
        body(ui);
    });
}

/// Keep rows clickable across their entire width, including the text label.
fn switches<const N: usize>(ui: &mut Ui, toggles: [(&str, &mut bool); N]) {
    let max_label = toggles
        .iter()
        .map(|(name, _)| {
            ui.layout_text(name, &TextStyle::new(ui.ctx.theme.body_size))
                .size
                .x
        })
        .fold(0.0, f32::max);
    let cols = if ui.available_width() >= 2.0 * (max_label + 76.0) + 30.0 {
        2
    } else {
        1
    };
    let width = (ui.available_width() - 30.0 * (cols - 1) as f32) / cols as f32;
    let area = ui.allocate(vec2(ui.available_width(), N.div_ceil(cols) as f32 * 40.0));
    for (i, (name, value)) in toggles.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            area.min
                + vec2(
                    (i % cols) as f32 * (width + 30.0),
                    (i / cols) as f32 * 40.0 + 5.0,
                ),
            vec2(width, 31.0),
        );
        ui.in_rect(("option", name), cell, |ui| {
            ui.add(Toggle::new(value).label(name).tint(ui.ctx.theme.accent));
        });
    }
}

/// Miniatures double as keyboard-accessible radio buttons. The final row
/// stretches to fill the window when the five backgrounds need two rows.
fn choices(
    ui: &mut Ui,
    key: &str,
    labels: &[&str],
    selected: usize,
    draw: impl Fn(&mut Ui, Rect, usize),
) -> Option<usize> {
    let gap = 7.0;
    let height = 84.0;
    let capacity = ((ui.available_width() + gap) / 106.0).floor().max(2.0) as usize;
    let rows = labels.len().div_ceil(capacity);
    let cols = labels.len().div_ceil(rows);
    let area = ui.allocate(vec2(
        ui.available_width(),
        (height + gap) * rows as f32 - gap,
    ));
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let fg = ui.surface.text_color();
    let mut picked = None;
    for (i, &label) in labels.iter().enumerate() {
        let row = i / cols;
        let count = (labels.len() - row * cols).min(cols);
        let width = (area.width() + gap) / count as f32 - gap;
        let tile = Rect::from_min_size(
            area.min
                + vec2(
                    (i % cols) as f32 * (width + gap),
                    row as f32 * (height + gap),
                ),
            vec2(width, height),
        );
        let id = ui.make_id(("customize", key, i));
        let response = ui.interact(id, tile, Sense::Click);
        let active = i == selected;
        if let Some(node) = ui.access(id, Role::RadioButton, tile) {
            node.label(label).selected(active);
        }
        ui.ctx.focusable(id);
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if response.clicked() {
            picked = Some(i);
        }
        let hover = ui
            .ctx
            .animate_bool(id.with("hover"), response.hovered, Tuning::SNAP);
        let base = if active {
            accent_fill.alpha(0.18)
        } else {
            fg.alpha(0.06 + 0.06 * hover)
        };
        ui.painter().fill(tile, 16.0, base);
        let body = Rect::from_min_size(tile.min + vec2(5.0, 5.0), vec2(width - 10.0, 51.0));
        draw(ui, body, i);
        let text = fit_text(
            ui,
            label,
            &TextStyle::new(12.5).weight(Weight::Semibold),
            width - 10.0,
        );
        let mut p = ui.painter();
        p.text(
            vec2(
                tile.center().x - text.size.x * 0.5,
                tile.max.y - 14.0 - text.size.y * 0.5,
            ),
            &text,
            fg,
        );
        if active {
            p.stroke(tile.shrink(1.0), 16.0, 2.0, accent);
            let mark =
                Rect::from_center_size(vec2(body.max.x - 8.0, body.min.y + 8.0), Vec2::splat(16.0));
            p.fill(mark, Corner::Capsule, accent_fill);
            p.icon(
                mark.center(),
                11.0,
                Icon::Check,
                crate::appearance::on_color(accent_fill),
            );
        }
        ui.focus_ring(id, tile, 16.0);
    }
    picked
}

fn preview(ui: &mut Ui, r: Rect, home: &HomePrefs, style: usize, photo: Option<&LoadedPhoto>) {
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let fg = if style == 4 {
        ui.surface.text_color()
    } else {
        Color::WHITE
    };
    let colors = crate::scene::inks(accent_fill);
    let mut p = ui.painter();
    match style {
        5 => p.ribbon(r, 12., colors, 0., 0.46, Vec2::ZERO),
        0 => {
            p.gradient(
                r,
                12.0,
                Color::hex(0x10213e),
                Color::hex(0x394290),
                vec2(0.86, 0.4),
            );
            for i in 0..5 {
                let point = |j: i32| {
                    let t = j as f32 / 18.0;
                    let y = (t * TAU + i as f32 * 0.32).sin() * 8.0 + i as f32 * 2.0;
                    vec2(r.min.x + 3.0 + t * (r.width() - 6.0), r.center().y + y)
                };
                for j in 0..18 {
                    p.line(
                        point(j),
                        point(j + 1),
                        0.9,
                        Color::hex(0x3eebde).alpha(0.57),
                    );
                }
            }
        }
        1 => p.gradient(
            r,
            12.0,
            Color::hex(0x20243b),
            accent_fill.lerp(Color::hex(0x112658), 0.42),
            vec2(0.85, 0.65),
        ),
        2 => {
            p.gradient(
                r,
                12.0,
                Color::hex(0x38477b),
                Color::hex(0xf1a787),
                vec2(0.2, 1.0),
            );
            p.fill(
                Rect::from_center_size(r.center() - vec2(0.0, 9.0), Vec2::splat(13.0)),
                Corner::Capsule,
                Color::hex(0xffefd0),
            );
            let x = r.min.x + 6.0;
            let w = r.width() - 12.0;
            let points = [
                (0.0, 0.0),
                (0.25, 13.0),
                (0.39, 6.0),
                (0.63, 23.0),
                (0.73, 12.0),
                (0.81, 16.0),
                (1.0, 0.0),
            ]
            .map(|(t, h)| vec2(x + w * t, r.max.y - 9.0 - h));
            for seg in points.windows(2) {
                p.line(seg[0], seg[1], 3.0, Color::hex(0x465180));
            }
        }
        3 if photo.is_some() => {
            let img = photo.unwrap();
            p.image(
                r,
                12.,
                img.image,
                crate::background::cover_uv(img.width, img.height, r),
                Color::WHITE,
            );
        }
        3 => {
            p.gradient(
                r,
                12.0,
                Color::hex(0x163f54),
                Color::hex(0x387c79),
                vec2(0.45, 1.0),
            );
            p.icon(
                r.center() + vec2(if home.power_right { -15.0 } else { 15.0 }, 0.0),
                23.0,
                Icon::Photo,
                Color::white(0.72),
            );
        }
        _ => p.stroke(r.shrink(1.0), 12.0, 1.0, fg.alpha(0.23)),
    }
    let center = vec2(
        r.center().x
            + if home.power_right {
                r.width() * 0.19
            } else {
                -r.width() * 0.19
            },
        r.center().y,
    );
    let radius = home.power_size * 0.091;
    let lens = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    if !home.clear_lens {
        p.fill(lens, Corner::Capsule, accent_fill.alpha(0.95));
    }
    p.stroke(lens, Corner::Capsule, 1.2, fg.fade(0.72));
    let ink = if home.clear_lens {
        fg
    } else {
        crate::appearance::on_color(accent_fill)
    };
    p.arc(
        center + vec2(0.0, 0.7),
        radius * 0.46,
        1.9,
        -0.155 * TAU,
        0.81 * TAU,
        ink,
        ink,
    );
    p.line(center - vec2(0.0, radius * 0.55), center, 1.9, ink);
}

fn server_preview(ui: &mut Ui, area: Rect, home: &HomePrefs, cards: bool) {
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let color = ui.surface.text_color();
    let r = area.shrink2(vec2(8.0, 5.0));
    let mut p = ui.painter();
    if cards {
        let w = (r.width() - 12.0) / 3.0;
        for i in 0..3 {
            let card =
                Rect::from_min_size(r.min + vec2((w + 6.0) * i as f32, 0.0), vec2(w, r.height()));
            p.fill(
                card,
                8.0,
                if i == 0 {
                    accent_fill.alpha(0.32)
                } else {
                    color.alpha(0.1)
                },
            );
            p.fill(
                Rect::from_min_size(card.min + vec2(6.0, 7.0), vec2(w * 0.32, 10.0)),
                Corner::Capsule,
                accent_fill,
            );
            p.fill(
                Rect::from_min_size(card.min + vec2(6.0, 25.0), vec2(w * 0.56, 4.0)),
                Corner::Capsule,
                color.fade(0.54),
            );
        }
    } else {
        for i in 0..3 {
            let y = r.center().y + (i as f32 - 1.0) * (home.row_height * 0.22);
            let mut x = r.min.x;
            if home.flags {
                p.fill(
                    Rect::from_center_size(vec2(x + 5.0, y), vec2(10.0, 7.0)),
                    2.0,
                    accent_fill,
                );
                x += 16.0;
            }
            p.fill(
                Rect::from_min_size(
                    vec2(x, y - 2.0),
                    vec2(r.width() * (0.4 - i as f32 * 0.05), 4.0),
                ),
                Corner::Capsule,
                color.fade(0.6),
            );
            if home.protocol {
                p.fill(
                    Rect::from_min_size(vec2(r.max.x - 39.0, y - 2.0), vec2(17.0, 4.0)),
                    Corner::Capsule,
                    color.fade(0.25),
                );
            }
            p.fill(
                Rect::from_min_size(vec2(r.max.x - 15.0, y - 2.0), vec2(15.0, 4.0)),
                Corner::Capsule,
                accent_fill,
            );
        }
    }
}

fn nav_preview(ui: &mut Ui, area: Rect, nav: usize, slim: bool) {
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let fg = ui.surface.text_color();
    let r = area.shrink2(vec2(8.0, 5.0));
    let mut p = ui.painter();
    let mut body = r;
    let bar = if nav == 2 {
        body.max.y -= 15.0;
        Rect::from_center_size(
            vec2(r.center().x, r.max.y - 5.0),
            vec2(r.width() * 0.6, 10.0),
        )
    } else {
        let w = r.width() * if slim { 0.13 } else { 0.26 };
        let x = if nav == 0 {
            body.min.x += w + 5.0;
            r.min.x
        } else {
            body.max.x -= w + 5.0;
            r.max.x - w
        };
        Rect::from_min_size(vec2(x, r.min.y), vec2(w, r.height()))
    };
    p.fill(bar, 7.0, accent_fill.alpha(0.87));
    p.fill(body, 6.0, fg.alpha(0.13));
    for (i, size) in [0.42, 0.64].into_iter().enumerate() {
        p.fill(
            Rect::from_min_size(
                body.min + vec2(7.0, 7.0 + 8.0 * i as f32),
                vec2(body.width() * size, 4.0),
            ),
            Corner::Capsule,
            fg.alpha(0.42),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_home_prefs_pick_up_new_defaults_and_clamp_sizes() {
        let mut prefs: HomePrefs = serde_json::from_str(
            r#"{"power_size":300,"row_height":24,"style":99,"start_tab":10,"start_section":30}"#,
        )
        .unwrap();
        prefs.normalize();
        assert_eq!(
            prefs,
            HomePrefs {
                power_size: 186.0,
                row_height: 46.0,
                style: 4,
                start_tab: 0,
                start_section: 9,
                ..HomePrefs::default()
            }
        );
    }

    #[test]
    fn home_reset_preserves_navigation_and_launch_options() {
        let mut prefs = HomePrefs {
            style: 3,
            clear_lens: true,
            cards: true,
            start_tab: 1,
            start_section: 8,
            sidebar_right: true,
            wide_settings: true,
            ..HomePrefs::default()
        };
        prefs.reset_home();
        assert_eq!(
            prefs,
            HomePrefs {
                start_tab: 1,
                start_section: 8,
                sidebar_right: true,
                wide_settings: true,
                ..HomePrefs::default()
            }
        );
    }
}

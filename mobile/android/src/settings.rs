use super::*;
use mecta_shared::{
    appearance,
    i18n::{Language, tr},
    identity, motion,
    state::*,
    surprises::{self, Spot},
    wallpaper,
};

fn choice(ui: &mut Ui, title: &str, i: &mut usize, labels: &[&str]) -> bool {
    ui.caption(title);
    let w = ui.available_width();
    ComboBox::new(i, labels).width(w).show(ui)
}
fn step(ui: &mut Ui, title: &str, v: &mut f32, min: f32, max: f32) {
    let w = ui.available_width();
    ui.caption(&format!("{title}   {:.2}", *v));
    ui.add(Slider::new(v, min..=max).width(w));
}
fn tint(ui: &mut Ui, label: &str, value: &mut u32) {
    let mut c = Color::hex(*value);
    ui.horizontal(|ui| {
        if ui.color_picker(&mut c).changed() {
            *value = c.to_hex() & 0xffffff;
        }
        ui.label(label);
    });
}
fn edit(ui: &mut Ui, cmd: &mut Option<serde_json::Value>, title: &str, initial: &str, code: i32) {
    if ui.button(title).clicked() {
        *cmd = Some(json!({"cmd":"edit","title":title,"value":initial,"code":code}));
    }
}
const GROUPS: [(&str, &str); 8] = [
    ("Оформление", "Appearance"),
    ("Обои", "Wallpaper"),
    ("Стекло и движение", "Glass and motion"),
    ("Главная и навигация", "Home and navigation"),
    ("Подключение и DNS", "Connection and DNS"),
    ("Графика и запуск", "Graphics and launch"),
    ("Для разработчиков", "Developer tools"),
    ("О приложении", "About"),
];

impl Phone {
    pub fn settings(&mut self, ui: &mut Ui, info: &FrameInfo) {
        let section = self.section;
        let w = ui.available_width();
        if section == 0 {
            use crate::routes::{line, surface, tap};
            let ink = ui.surface.text_color();
            let icons = [
                Icon::Palette,
                Icon::Photo,
                Icon::Drop,
                Icon::Window,
                Icon::Wifi,
                Icon::Sliders,
                Icon::Keyboard,
                Icon::Info,
            ];
            motion::detail(ui.ctx);
            ui.spacing = 0.;
            for (start, end) in [(0, 4), (4, 6), (6, 8)] {
                ui.space(if start == 0 { 8. } else { 18. });
                let panel = ui.allocate(vec2(w, 56. * (end - start) as f32));
                let id = ui.make_id(("group", start));
                surface(ui, id, panel, 23.);
                for i in start..end {
                    let k = motion::reveal(ui.ctx, ("settings-item", i));
                    motion::with_fade(ui, k, |ui| {
                        let row = rect(panel.min.x, panel.min.y + 56. * (i - start) as f32, w, 56.);
                        let label = tr(GROUPS[i].0, GROUPS[i].1);
                        let (click, held) = tap(ui, id.with(i), row, label);
                        let mut paint = ui.painter();
                        if i > start {
                            paint.line(
                                row.min + vec2(50., 0.),
                                row.min + vec2(w - 14., 0.),
                                0.7,
                                ink.fade(0.16),
                            );
                        }
                        if held > 0.001 {
                            paint.fill(row.shrink(3.), 19., ink.fade(0.10 * held));
                        }
                        paint.icon(row.min + vec2(26., 28.), 21., icons[i], ink.fade(0.88));
                        paint.icon(
                            row.min + vec2(w - 21., 28.),
                            16.,
                            Icon::ChevronRight,
                            ink.fade(0.6),
                        );
                        line(
                            ui,
                            rect(row.min.x + 49., row.min.y, w - 86., 56.),
                            label,
                            15.,
                            ink,
                            false,
                        );
                        if click {
                            self.section = i + 1;
                            ui.ctx.request_relayout();
                        }
                    });
                }
            }
            ui.space(22.);
            let k = motion::reveal(ui.ctx, "settings-footer");
            motion::with_fade(ui, k, |ui| {
                ui.translated(motion::rise(k), |ui| {
                    ui.caption(concat!(
                        "Mecta  ",
                        env!("CARGO_PKG_VERSION"),
                        "   ·   Fushiguro megumi"
                    ));
                });
            });
            return;
        }
        let Some(&(ru, en)) = GROUPS.get(section - 1) else {
            self.section = 0;
            return;
        };
        let mut back = false;
        let k = motion::reveal(ui.ctx, "settings-back");
        motion::with_fade(ui, k, |ui| {
            ui.translated(motion::rise(k), |ui| {
                if ui
                    .add(Button::new(tr(ru, en)).icon(Icon::ChevronLeft).width(w))
                    .clicked()
                {
                    back = true;
                }
            });
        });
        if back {
            self.section = 0;
            ui.ctx.request_relayout();
            return;
        }
        motion::detail(ui.ctx);
        let k = motion::reveal(ui.ctx, "detail");
        let saved = ui.opacity;
        ui.opacity = saved * (0.62 + 0.38 * motion::fade(k));
        ui.translated(motion::rise(k), |ui| {
            self.settings_detail(ui, info, section)
        });
        ui.opacity = saved;
    }

    pub(crate) fn settings_detail(&mut self, ui: &mut Ui, info: &FrameInfo, section: usize) {
        let w = ui.available_width();
        let p = &mut self.data.prefs;
        let before = p.clone();
        let top = self.data.top_tabs;
        let net_before = self.data.connection.clone();
        let fx = &mut p.effects;
        match section {
            1 => {
                let mut theme = if p.system_theme {
                    0
                } else if p.dark {
                    2
                } else {
                    1
                };
                if choice(
                    ui,
                    tr("Тема", "Theme"),
                    &mut theme,
                    &[
                        tr("Системная", "System"),
                        tr("Светлая", "Light"),
                        tr("Тёмная", "Dark"),
                    ],
                ) {
                    p.system_theme = theme == 0;
                    p.dark = theme == 2;
                }
                let mut lang = p.language.index();
                if choice(ui, tr("Язык", "Language"), &mut lang, &Language::LABELS) {
                    p.language = Language::from_index(lang);
                }
                let accents: Vec<_> = (0..8).map(appearance::accent_name_at).collect();
                if choice(ui, tr("Акцент", "Accent"), &mut p.accent, &accents) {
                    p.accent_custom = None;
                }
                let mut c = appearance::chosen_accent(p);
                ui.horizontal(|ui| {
                    if ui.color_picker(&mut c).changed() {
                        p.accent_custom = Some(c.to_hex() & 0xffffff);
                    }
                    ui.label(tr("Свой цвет", "Custom color"));
                });
                ui.toggle(&mut p.color_fills, tr("Цветные заливки", "Color fills"));
                ui.toggle(
                    &mut p.increase_contrast,
                    tr("Высокий контраст", "Higher contrast"),
                );
                ui.toggle(
                    &mut p.reduce_transparency,
                    tr("Меньше прозрачности", "Reduce transparency"),
                );
                step(
                    ui,
                    tr("Размер текста", "Text size"),
                    &mut p.effects.text_size,
                    13.,
                    17.,
                );
                if ui
                    .button(tr("Поделиться оформлением", "Share appearance"))
                    .clicked()
                    && let Ok(code) = appearance::export(p)
                {
                    self.action = Some(json!({"cmd":"share","text":code}));
                }
                edit(
                    ui,
                    &mut self.action,
                    tr("Импорт оформления", "Import appearance"),
                    "",
                    13,
                );
                if ui
                    .button(tr("Сбросить оформление", "Reset appearance"))
                    .clicked()
                {
                    self.action = Some(json!({"cmd":"reset"}));
                }
            }
            2 => {
                let mut bg = p.background.index();
                if choice(
                    ui,
                    tr("Фон", "Background"),
                    &mut bg,
                    &BackgroundMode::localized_labels(),
                ) {
                    if bg == 2 {
                        self.action = Some(json!({"cmd":"photo","power":false}));
                    } else {
                        p.background = BackgroundMode::from_index(bg);
                    }
                }
                match p.background {
                    BackgroundMode::Live => {
                        wallpaper::gallery(ui, p);
                        let mut colors = p.wallpaper.colors(p.wallpaper.index);
                        ui.horizontal(|ui| {
                            let a = ui.color_picker(&mut colors[0]).changed();
                            let b = ui.color_picker(&mut colors[1]).changed();
                            if a || b {
                                p.wallpaper.recolor(Some(colors));
                            }
                            if ui.button(tr("Исходные", "Original")).clicked() {
                                p.wallpaper.recolor(None);
                            }
                        });
                        let modes = [Ambience::Still, Ambience::Reactive, Ambience::Continuous];
                        let mut mode = modes
                            .iter()
                            .position(|v| *v == p.effects.ambience)
                            .unwrap_or(1);
                        if choice(
                            ui,
                            tr("Движение", "Motion"),
                            &mut mode,
                            &[
                                tr("Нет", "Still"),
                                tr("От касания", "Reactive"),
                                tr("Постоянно", "Continuous"),
                            ],
                        ) {
                            p.effects.ambience = modes[mode];
                        }
                        step(ui, tr("Скорость", "Speed"), &mut p.wallpaper.speed, 0.1, 2.);
                        step(
                            ui,
                            tr("Детализация", "Detail"),
                            &mut p.wallpaper.detail,
                            0.1,
                            1.,
                        );
                        choice(
                            ui,
                            tr("Качество обоев", "Wallpaper quality"),
                            &mut p.wallpaper.quality,
                            &[
                                tr("Авто", "Auto"),
                                tr("Экономия", "Low"),
                                tr("Высокое", "High"),
                            ],
                        );
                    }
                    BackgroundMode::Solid => {
                        ui.toggle(&mut p.solid_auto, tr("Цвет темы", "Theme color"));
                        if !p.solid_auto {
                            tint(ui, tr("Цвет", "Color"), &mut p.solid_color);
                        }
                    }
                    BackgroundMode::Gradient => {
                        tint(ui, tr("Начало", "Start"), &mut p.gradient_from);
                        tint(ui, tr("Конец", "End"), &mut p.gradient_to);
                    }
                    BackgroundMode::Photo => {
                        if ui.button(tr("Сменить фото", "Change photo")).clicked() {
                            self.action = Some(json!({"cmd":"photo","power":false}));
                        }
                    }
                }
            }
            3 => {
                let mut m = fx.material.index();
                if choice(
                    ui,
                    tr("Материал", "Material"),
                    &mut m,
                    &MaterialPreset::localized_labels(),
                ) {
                    fx.material = MaterialPreset::from_index(m);
                }
                ui.toggle(&mut fx.glass_text, tr("Стеклянный текст", "Glass text"));
                ui.toggle(
                    &mut fx.parallax,
                    tr("Параллакс и блики", "Parallax and highlights"),
                );
                ui.toggle(
                    &mut p.reduce_motion,
                    tr("Уменьшение движения", "Reduced motion"),
                );
                ui.toggle(&mut fx.morph, tr("Переходы страниц", "Page transitions"));
                step(
                    ui,
                    tr("Плотность стекла", "Glass tint"),
                    &mut p.glass_tint,
                    0.,
                    1.,
                );
                step(ui, tr("Размытие", "Blur"), &mut fx.blur, 0., 1.5);
                step(
                    ui,
                    tr("Преломление", "Refraction"),
                    &mut fx.refraction,
                    0.,
                    1.5,
                );
                step(ui, tr("Блики", "Highlights"), &mut fx.highlights, 0., 1.5);
                step(ui, tr("Тени", "Shadows"), &mut fx.shadows, 0., 1.5);
                step(ui, tr("Текучесть", "Liquidity"), &mut fx.liquidity, 0., 1.);
                step(
                    ui,
                    tr("Скорость анимаций", "Animation speed"),
                    &mut fx.speed,
                    0.5,
                    1.6,
                );
                step(
                    ui,
                    tr("Масса пружины", "Spring mass"),
                    &mut fx.mass,
                    0.65,
                    1.65,
                );
                step(ui, tr("Радиус", "Radius"), &mut fx.radius, 10., 32.);
            }
            4 => {
                let home = &mut p.home;
                let mut nav = if self.data.top_tabs {
                    0
                } else if p.nav_layout == NavLayout::Dock {
                    1
                } else {
                    2
                };
                if choice(
                    ui,
                    tr("Навигация", "Navigation"),
                    &mut nav,
                    &[tr("Сверху", "Top"), "Dock", tr("Боковая панель", "Sidebar")],
                ) {
                    self.data.top_tabs = nav == 0;
                    p.nav_layout = if nav == 2 {
                        NavLayout::Sidebar
                    } else {
                        NavLayout::Dock
                    };
                }
                if nav == 2 {
                    ui.toggle(
                        &mut home.sidebar_right,
                        tr("Панель справа", "Right sidebar"),
                    );
                }
                choice(
                    ui,
                    tr("Стартовая вкладка", "Start tab"),
                    &mut home.start_tab,
                    &crate::tabs(),
                );
                ui.toggle(
                    &mut home.timer,
                    tr("Таймер подключения", "Connection timer"),
                );
                ui.toggle(&mut home.flags, tr("Флаги стран", "Country flags"));
                ui.toggle(
                    &mut home.protocol,
                    tr("Протокол сервера", "Server protocol"),
                );
                ui.toggle(
                    &mut home.clear_lens,
                    tr("Прозрачная кнопка", "Clear power button"),
                );
                step(
                    ui,
                    tr("Диаметр кнопки", "Button diameter"),
                    &mut home.power_size,
                    104.,
                    186.,
                );
                step(
                    ui,
                    tr("Высота строки", "Row height"),
                    &mut home.row_height,
                    46.,
                    76.,
                );
                choice(
                    ui,
                    tr("Индикатор", "Indicator"),
                    &mut home.ring,
                    &[
                        tr("Дуга", "Arc"),
                        tr("Кольцо", "Ring"),
                        tr("Без кольца", "Off"),
                    ],
                );
                choice(
                    ui,
                    tr("Сортировка", "Server order"),
                    &mut fx.server_order,
                    &[tr("По подписке", "Provider"), tr("По имени", "Name")],
                );
                ui.toggle(
                    &mut home.favorites_first,
                    tr("Избранное в начале", "Favorites first"),
                );
                if ui.button(tr("Фото для кнопки", "Button image")).clicked() {
                    self.action = Some(json!({"cmd":"photo","power":true}));
                }
                if !p.power_photo.is_empty()
                    && ui.button(tr("Убрать фото", "Clear image")).clicked()
                {
                    p.power_photo.clear();
                    self.reload = true;
                }
            }
            5 => {
                let c = &mut self.data.connection;
                let idle = !matches!(self.status, 1 | 2);
                if !idle {
                    ui.caption(tr(
                        "Отключитесь для изменения настроек",
                        "Disconnect before editing",
                    ));
                }
                ui.add_enabled(idle, |ui| {
                    let mut mode = c.mode.index();
                    if choice(
                        ui,
                        tr("Режим Xray", "Xray mode"),
                        &mut mode,
                        &ConnectionMode::localized_labels(),
                    ) {
                        c.mode = ConnectionMode::from_index(mode);
                    }
                    if c.mode.has_proxy() {
                        edit(
                            ui,
                            &mut self.action,
                            &format!("SOCKS  {}    HTTP  {}", c.port, c.port.saturating_add(1)),
                            &c.port.to_string(),
                            15,
                        );
                        ui.caption(tr(
                            "Локальные порты доступны приложениям телефона",
                            "Other apps can use these local ports",
                        ));
                    }
                    if c.mode.uses_tun() {
                        let mut d = c.dns.index();
                        if choice(ui, "DNS", &mut d, &DnsMode::localized_labels()) {
                            if d == 4 && c.dns_custom.is_empty() {
                                c.dns_custom = "1.1.1.1".into();
                            }
                            c.dns = DnsMode::from_index(d);
                        }
                        if c.dns == DnsMode::Custom {
                            edit(
                                ui,
                                &mut self.action,
                                &format!("DNS   {}", c.dns_custom),
                                &c.dns_custom,
                                14,
                            );
                        }
                        ui.toggle(
                            &mut c.split.enabled,
                            tr("Раздельное туннелирование", "Split tunneling"),
                        );
                        if c.split.enabled {
                            let mut m = c.split.mode.index();
                            if choice(
                                ui,
                                tr("Приложения", "Applications"),
                                &mut m,
                                &SplitMode::localized_labels(),
                            ) {
                                c.split.mode = SplitMode::ALL[m];
                            }
                            edit(
                                ui,
                                &mut self.action,
                                tr("Добавить пакет Android", "Add Android package"),
                                "",
                                16,
                            );
                            let mut remove = None;
                            for a in &c.split.apps {
                                if ui.add(Button::new(&a.target).icon(Icon::Trash)).clicked() {
                                    remove = Some(a.id);
                                }
                            }
                            if let Some(id) = remove {
                                c.split.remove(id);
                            }
                        }
                    }
                });
            }
            6 => {
                ui.toggle(
                    &mut fx.vulkan,
                    tr("Vulkan вместо OpenGL ES", "Vulkan instead of OpenGL ES"),
                );
                ui.caption(tr(
                    "По умолчанию OpenGL ES. При ошибке Vulkan отключится сам. Применится после перезапуска.",
                    "OpenGL ES is the default. Vulkan turns itself off on error. Applies after restart.",
                ));
                choice(
                    ui,
                    tr("Качество графики", "Graphics quality"),
                    &mut fx.quality,
                    &[
                        tr("Авто", "Auto"),
                        tr("Полное", "Full"),
                        tr("Сниженное", "Reduced"),
                        tr("Энергосбережение", "Power saving"),
                    ],
                );
                let mut fps = Effects::LIMITS
                    .iter()
                    .position(|v| *v == fx.frame_limit)
                    .unwrap_or(0);
                if choice(
                    ui,
                    tr("Предел FPS", "Frame limit"),
                    &mut fps,
                    &[
                        tr("По дисплею", "Display"),
                        "30",
                        "60",
                        "90",
                        "120",
                        "144",
                        "165",
                        "240",
                    ],
                ) {
                    fx.frame_limit = Effects::LIMITS[fps];
                }
                ui.toggle(&mut fx.launch, tr("Анимация запуска", "Launch animation"));
                if fx.launch {
                    choice(
                        ui,
                        tr("Стиль запуска", "Launch style"),
                        &mut fx.launch_style,
                        &[
                            tr("Рукопись", "Handwriting"),
                            "ASCII",
                            tr("Узел", "Trefoil"),
                        ],
                    );
                    if ui.button(tr("Повторить запуск", "Replay launch")).clicked() {
                        self.started = None;
                        self.tab = 0;
                    }
                }
            }
            7 => {
                ui.toggle(&mut self.dev, tr("Режим разработчика", "Developer mode"));
                if self.dev {
                    ui.caption(&ui.ctx.adapter.clone());
                    ui.label(&format!(
                        "UI {:.2} ms   GPU {:?} ms",
                        info.ui_ms, info.gpu.gpu_ms
                    ));
                    ui.caption(&format!(
                        "{} draws  ·  {} passes  ·  {} textures",
                        info.gpu.draw_calls, info.gpu.render_passes, info.gpu.textures
                    ));
                    ui.strong(tr(
                        "Пробы без записи прогресса",
                        "Previews without discovery credit",
                    ));
                    let count = surprises::COUNT;
                    ui.horizontal(|ui| {
                        if ui.icon_button(Icon::ChevronLeft).clicked() {
                            self.preview = (self.preview + count - 1) % count;
                        }
                        ui.label(&format!("{} / {}", self.preview + 1, count));
                        if ui.icon_button(Icon::ChevronRight).clicked() {
                            self.preview = (self.preview + 1) % count;
                        }
                    });
                    if ui
                        .add(Button::new(surprises::label(self.preview)).width(w))
                        .clicked()
                    {
                        self.eggs.preview(ui.ctx, self.preview);
                    }
                }
            }
            _ => {
                let r = ui.allocate(vec2(w, 126.));
                let hit = ui.interact(ui.make_id("knot"), r, Sense::Click);
                if hit.clicked() {
                    self.wire = !self.wire;
                }
                surprises::observe(ui, Spot::Knot, r);
                let t = if p.reduce_motion {
                    0.
                } else {
                    ui.ctx.motion.time as f32
                };
                identity::draw_knot(ui, r, t, Color::hex(0x74d9ff), self.wire);
                if !p.reduce_motion && fx.quality != 3 {
                    ui.ctx
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
                let mark = ui.allocate(vec2(w, 68.));
                identity::wordmark(ui, mark, ui.surface.text_color(), 1.);
                surprises::observe(ui, Spot::Mark, mark);
                self.about(ui);
            }
        }
        self.dirty |= before != self.data.prefs
            || top != self.data.top_tabs
            || net_before != self.data.connection;
    }
}

//! Opt-in, session-only tools. Nothing here is serialized or included in appearance exports.
//! Use fixed event types rather than collecting potentially sensitive application messages.

use std::{collections::VecDeque, time::Duration};

use rust_glass::prelude::*;

use crate::{
    Mecta,
    i18n::tr,
    settings::{group_caption, settings_toggle},
    state::{ConnectionMode, Engine},
    widgets::{GlassButton, fit_text},
};

mod inspect;
mod monitor;
pub(crate) mod search;
mod sensors;

const SAMPLES: usize = 180;
const EVENTS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Stopped,
    Starting,
    Running,
    Failed,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Stopped => tr("Остановлен", "Stopped"),
            Self::Starting => tr("Запуск", "Starting"),
            Self::Running => tr("Работает", "Running"),
            Self::Failed => tr("Ошибка запуска", "Failed to start"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Runtime {
    engine: Engine,
    mode: ConnectionMode,
    status: Status,
    fetching: usize,
    errors: usize,
    probing: bool,
    tab: usize,
    dark: bool,
}

impl Runtime {
    fn read(app: &Mecta) -> Self {
        Self {
            engine: app.state.connection.engine,
            mode: app.state.connection.mode,
            status: if app.runner.is_connected() {
                Status::Running
            } else if app.runner.is_connecting() {
                Status::Starting
            } else if app.runner.last_error().is_some() {
                Status::Failed
            } else {
                Status::Stopped
            },
            fetching: app.fetching.len(),
            errors: app.fetch_errors.len(),
            probing: app.timings.progress().is_some(),
            tab: app.tab,
            dark: app.state.prefs.dark,
        }
    }
}

// This is the complete allowlist. It cannot represent a URL, a profile name,
// a system path, an endpoint, a shader source or a raw error string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Start,
    Engine(Engine, ConnectionMode, Status),
    Refresh(usize, usize),
    Probe(bool),
    Page(usize),
    Dark(bool),
    ShaderError,
    Launch,
}

impl Event {
    fn label(self) -> String {
        match self {
            Self::Start => tr("Диагностика включена", "Diagnostics started").into(),
            Self::Engine(engine, mode, status) => format!(
                "{}  ·  {}  ·  {}",
                engine.label(),
                mode.label(),
                status.label()
            ),
            Self::Refresh(busy, errors) => format!(
                "{} {busy}  ·  {} {errors}",
                tr("Загрузок", "Downloads"),
                tr("Ошибок", "Errors")
            ),
            Self::Probe(true) => tr("Проверка задержки начата", "Latency check started").into(),
            Self::Probe(false) => tr("Проверка задержки остановлена", "Latency check ended").into(),
            Self::Page(tab) => tr_page(tab).into(),
            Self::Dark(true) => tr("Тёмная тема", "Dark appearance").into(),
            Self::Dark(false) => tr("Светлая тема", "Light appearance").into(),
            Self::ShaderError => tr("Ошибка шейдера", "Shader failure").into(),
            Self::Launch => tr("Повтор запуска", "Launch replay").into(),
        }
    }
}

fn tr_page(tab: usize) -> &'static str {
    match tab {
        0 => tr("Главная", "Home"),
        1 => tr("Настройки", "Settings"),
        _ => "Support",
    }
}

#[derive(Default)]
struct Journal {
    entries: VecDeque<(f64, Event)>,
    previous: Option<Runtime>,
    shader_error: bool,
}

impl Journal {
    fn push(&mut self, time: f64, event: Event) {
        if self.entries.len() >= EVENTS {
            self.entries.pop_front();
        }
        self.entries.push_back((time, event));
    }

    fn observe(&mut self, time: f64, now: Runtime, error: bool) {
        let old = self.previous.replace(now);
        if old.is_none() {
            self.push(time, Event::Start);
        }
        if old.is_none_or(|s| (s.engine, s.mode, s.status) != (now.engine, now.mode, now.status)) {
            self.push(time, Event::Engine(now.engine, now.mode, now.status));
        }
        if old.map(|s| (s.fetching, s.errors)).unwrap_or_default() != (now.fetching, now.errors) {
            self.push(time, Event::Refresh(now.fetching, now.errors));
        }
        if old.is_some_and(|s| s.probing) != now.probing {
            self.push(time, Event::Probe(now.probing));
        }
        if old.is_some_and(|s| s.tab != now.tab) {
            self.push(time, Event::Page(now.tab));
        }
        if old.is_some_and(|s| s.dark != now.dark) {
            self.push(time, Event::Dark(now.dark));
        }
        if error && !self.shader_error {
            self.push(time, Event::ShaderError);
        }
        self.shader_error = error;
    }
}

#[derive(Default)]
struct Frames {
    info: FrameInfo,
    history: VecDeque<f32>,
    last_time: Option<f64>,
    latest: Option<f32>,
}

impl Frames {
    fn record(&mut self, now: f64, info: &FrameInfo) {
        // The layout pass can run several times before a single present.
        if self.last_time == Some(now) {
            return;
        }
        self.last_time = Some(now);
        self.info = *info;
        let dt = info.last.interval_ms;
        self.latest = (dt.is_finite() && dt > 0.).then_some(dt);
        if let Some(dt) = self.latest {
            if self.history.len() >= SAMPLES {
                self.history.pop_front();
            }
            self.history.push_back(dt);
        }
    }
    fn fps(&self) -> String {
        if self.latest.is_none() {
            return "—".into();
        }
        let recent = self.history.len().min(30);
        let sum: f32 = self.history.iter().rev().take(recent).sum();
        format!("{:.0}", 1000. * recent as f32 / sum)
    }
}

/// Allocated only for the lifetime of a manually enabled diagnostic session.
#[derive(Default)]
pub(crate) struct Developer {
    pub(crate) search: Option<search::Index>,
    frames: Frames,
    journal: Journal,
    sensors: Option<sensors::Sensors>,
    inspector: inspect::Inspect,
    pinned: bool,
    tab: usize,
    material: usize,
    secret: usize,
    field: usize,
}

fn stop(ctx: &mut Context, app: &mut Mecta) {
    ctx.inspect = false;
    app.developer = None;
    ctx.motion.set_rate(1.);
    ctx.layout_rects = Vec::new();
    ctx.request_relayout();
}

pub(crate) fn begin(ctx: &mut Context, app: &mut Mecta, info: &FrameInfo) {
    if !app.state.onboarded && app.developer.is_some() {
        stop(ctx, app);
        return;
    }
    let Some(dev) = app.developer.as_deref_mut() else {
        return;
    };
    ctx.inspect = true;
    if let Some(index) = &mut dev.search {
        index.sync(&app.state.subscriptions);
    }
    dev.frames.record(ctx.time, info);
    dev.inspector.shortcuts(ctx);
}

pub(crate) fn end(ctx: &mut Context, app: &mut Mecta) {
    if app.developer.is_none() {
        return;
    }
    let snapshot = Runtime::read(app);
    if let Some(dev) = app.developer.as_deref_mut() {
        dev.journal
            .observe(ctx.time, snapshot, ctx.shader_error.is_some());
        if ctx.visible {
            dev.inspector.draw(ctx, &dev.frames);
            dev.inspector.transport(ctx, &dev.frames, dev.pinned);
        }
    }
}

pub(crate) fn settings(ui: &mut Ui, app: &mut Mecta) {
    group_caption(ui, tr("Дополнительно", "Advanced"));
    let mut enabled = app.developer.is_some();
    ui.card(|ui| {
        ui.spacing = 10.;
        settings_toggle(
            ui,
            tr("Режим разработчика", "Developer mode"),
            tr(
                "Локальная диагностика до закрытия приложения",
                "Local diagnostics until the app closes",
            ),
            &mut enabled,
        );
        if enabled != app.developer.is_some() {
            if enabled {
                app.developer = Some(Box::default());
                ui.ctx.inspect = true;
                ui.ctx.request_relayout();
            } else {
                stop(ui.ctx, app);
            }
        }
        if let Some(mut dev) = app.developer.take() {
            ui.separator();
            let mut threaded = dev.search.is_some();
            settings_toggle(
                ui,
                tr("Многопоточность · бета", "Multithreading · Beta"),
                if dev.search.as_ref().is_some_and(search::Index::failed) {
                    tr(
                        "Поток недоступен. Обычный поиск активен",
                        "Worker unavailable. Using standard search",
                    )
                } else {
                    tr(
                        "Фоновый индекс поиска и сортировки от 256 серверов",
                        "Background search and sort index for 256+ servers",
                    )
                },
                &mut threaded,
            );
            if threaded != dev.search.is_some() {
                dev.search = threaded.then(search::Index::default);
                ui.ctx.request_repaint();
            }
            ui.separator();
            let labels = [
                tr("Кадры", "Frames"),
                tr("Движение", "Motion"),
                tr("Журнал", "Runtime"),
                tr("Пробы", "Preview"),
            ];
            let width = ui.available_width();
            if ui
                .add(
                    Segmented::new(&mut dev.tab, &labels)
                        .width(width)
                        .scale(if width < 400. { 0.9 } else { 1. }),
                )
                .changed()
            {
                ui.ctx.request_relayout();
            }
            ui.scope_id(ui.make_id(("diagnostics", dev.tab)), |ui| {
                ui.spacing = 9.;
                match dev.tab {
                    0 => monitor::overview(ui, &mut dev),
                    1 => dev.inspector.panel(ui, app),
                    2 => monitor::runtime(ui, app, &mut dev.journal),
                    _ => preview(ui, app, &mut dev),
                }
            });
            app.developer = Some(dev);
        }
    });
}

fn pair(ui: &mut Ui, label: &str, value: &str) {
    let width = ui.available_width();
    let row = ui.allocate(vec2(width, 19.));
    if !ui.clip.intersects(&row) {
        return;
    }
    let v = fit_text(ui, value, &TextStyle::new(12.5).mono(), width * 0.58);
    let l = fit_text(ui, label, &TextStyle::new(12.5), width - v.size.x - 12.);
    let fg = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let mut p = ui.painter();
    p.text(
        vec2(row.min.x, row.center().y - l.size.y / 2.),
        &l,
        secondary,
    );
    p.text(
        vec2(row.max.x - v.size.x, row.center().y - v.size.y / 2.),
        &v,
        fg,
    );
    if ui.ctx.accessibility() {
        let id = ui.next_id();
        if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Label, row) {
            node.label(format!("{label}  {value}"));
        }
    }
}

fn choose(
    ui: &mut Ui,
    key: &str,
    index: &mut usize,
    total: usize,
    name: fn(usize) -> &'static str,
) {
    let area = ui.allocate(vec2(ui.available_width(), 36.));
    for (i, icon, label) in [
        (0, Icon::ChevronLeft, tr("Назад", "Previous")),
        (1, Icon::ChevronRight, tr("Вперёд", "Next")),
    ] {
        let x = if i == 0 { area.min.x } else { area.max.x - 36. };
        let button = Rect::from_min_size(vec2(x, area.min.y + 3.), vec2(36., 30.));
        ui.in_rect((key, i), button, |ui| {
            let r = ui.add(GlassButton::icon_only(icon).small().width(36.));
            ui.ctx.access_label(r.id, label);
            if r.clicked() {
                *index = (*index + if i == 0 { total - 1 } else { 1 }) % total;
                ui.ctx.request_repaint();
            }
        });
    }
    let label = format!("{:02} / {total}  ·  {}", *index + 1, name(*index));
    let text = fit_text(
        ui,
        &label,
        &TextStyle::new(13.).weight(Weight::Semibold),
        area.width() - 86.,
    );
    let fg = ui.surface.text_color();
    ui.painter().text_centered(area, &text, fg, 1.);
}

fn preview(ui: &mut Ui, app: &mut Mecta, dev: &mut Developer) {
    let width = ui.available_width();
    ui.strong(tr("Оптика", "Optics"));
    let labels = [
        tr("Чистое", "Clear"),
        tr("Обычное", "Regular"),
        tr("Плотное", "Thick"),
        tr("Линза", "Lens"),
    ];
    ui.add(Segmented::new(&mut dev.material, &labels).width(width));
    let area = ui.allocate_response(vec2(width, 146.), Sense::Drag);
    let r = area.rect;
    let theme = &ui.ctx.theme;
    let material = [theme.clear, theme.regular, theme.thick, theme.lens][dev.material];
    if r.intersects(&ui.clip) {
        let accent = theme.accent;
        let mut p = ui.painter();
        p.gradient(r, 16., Color::hex(0x151d3c), accent, vec2(0.85, 0.2));
        for n in 1..16 {
            let x = r.min.x + r.width() * (n as f32 / 16.);
            p.line(
                vec2(x, r.min.y + 8.),
                vec2(x, r.max.y - 8.),
                1.3,
                Color::white(0.8),
            );
        }
        let location = if area.held || area.hovered {
            area.pointer.unwrap_or(r.center())
        } else {
            r.center()
        };
        let inner = r.shrink(54.);
        let xy = location.max(inner.min).min(inner.max);
        let sample = Rect::from_center_size(xy, vec2(96., 96.));
        let mut glass = Glass::new(sample, 48., material);
        ui.ctx.prepare_glass(area.id, &mut glass, true);
        glass.light_bend = (xy.x - r.center().x) / width;
        ui.painter().glass(&glass);
    }
    ui.caption(tr(
        "Переместите указатель по образцу для проверки преломления.",
        "Move the pointer across the sample to inspect refraction.",
    ));
    pair(
        ui,
        tr(
            "Глубина / преломление / размытие",
            "Depth / refraction / blur",
        ),
        &format!(
            "{:.1} / {:.1} / {:.1}",
            material.depth, material.refraction, material.blur
        ),
    );
    ui.separator();
    ui.strong(tr("Живые обои", "Live wallpapers"));
    choose(
        ui,
        "wallpaper-test",
        &mut dev.field,
        crate::wallpaper::COUNT,
        crate::wallpaper::name,
    );
    let sample = ui.allocate(vec2(width, 158.));
    crate::wallpaper::preview(ui, sample, dev.field, &app.state.prefs);
    ui.separator();
    ui.strong(tr("Запуск", "Launch"));
    if ui.ctx.theme.reduce_motion {
        ui.caption(tr(
            "Снимите ограничение движения для повтора.",
            "Turn off reduced motion to replay.",
        ));
    } else if ui
        .add(
            GlassButton::new(tr("Повторить запуск", "Replay launch"))
                .icon(Icon::Play)
                .small(),
        )
        .clicked()
    {
        app.launch_at = Some(ui.ctx.motion.time);
        dev.journal.push(ui.ctx.time, Event::Launch);
        ui.ctx.request_repaint();
    }
    ui.separator();
    ui.strong(tr("Секреты", "Secrets"));
    ui.caption(tr(
        "Просмотр не влияет на коллекцию.",
        "Previewing has no effect on your collection.",
    ));
    choose(
        ui,
        "secret-preview",
        &mut dev.secret,
        crate::surprises::COUNT,
        crate::surprises::label,
    );
    if ui
        .add(
            GlassButton::new(tr("Открыть пробную сцену", "Preview scene"))
                .small()
                .width(width),
        )
        .clicked()
    {
        app.secrets.preview(ui.ctx, dev.secret);
        ui.ctx.request_relayout();
    }
}

#[cfg(test)]
mod tests;

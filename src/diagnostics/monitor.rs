use super::*;

fn ms(value: Option<f32>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n:.2} {}", tr("мс", "ms")))
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / 1048576.)
}

/// Plot only real, non-idle intervals. The guide marks the selected frame
/// budget or 60 Hz as a labelled reference when the display rate is unknown.
fn plot(ui: &mut Ui, area: Rect, samples: &VecDeque<f32>, hz: u16) {
    let target = 1000. / f32::from(hz);
    let extent = samples.iter().copied().fold(target * 1.35, f32::max);
    let point = |i: usize, t: f32| {
        vec2(
            area.max.x - area.width() * i as f32 / (SAMPLES - 1) as f32,
            area.max.y - area.height() * t / extent,
        )
    };
    let fg = ui.surface.text_color();
    let line = if ui.surface.darkness() > 0.5 {
        Color::hex(0x64d9ef)
    } else {
        Color::hex(0x006f92)
    };
    let warning = if ui.surface.darkness() > 0.5 {
        Color::hex(0xffb76b)
    } else {
        Color::hex(0xb24b00)
    };
    let mut p = ui.painter();
    for x in 0..=4 {
        let x = area.min.x + area.width() * x as f32 * 0.25;
        p.line(vec2(x, area.min.y), vec2(x, area.max.y), 0.7, fg.fade(0.11));
    }
    p.line(area.max, vec2(area.min.x, area.max.y), 1., fg.fade(0.18));
    let y = point(0, target).y;
    p.line(
        vec2(area.min.x, y),
        vec2(area.max.x, y),
        1.,
        warning.fade(0.48),
    );
    let mut last = None;
    for (i, t) in samples.iter().copied().rev().enumerate() {
        let pos = point(i, t);
        let c = if t > target * 1.06 { warning } else { line };
        if let Some(prev) = last {
            p.line(prev, pos, 1.8, c);
        }
        if i == 0 {
            p.fill(Rect::from_center_size(pos, vec2(5., 5.)), 2.5, c);
        }
        last = Some(pos);
    }
}

pub(super) fn overview(ui: &mut Ui, dev: &mut Developer) {
    let frames = &dev.frames;
    let stats = frames.info.gpu;
    let hz = if ui.ctx.frame_limit == 0 {
        60
    } else {
        ui.ctx.frame_limit
    };
    let width = ui.available_width();
    let visible = Rect::from_min_size(ui.next_pos(), vec2(width, 528.)).intersects(&ui.clip)
        && !ui.ctx.is_hidden();
    let mut reading = sensors::Reading::default();
    if visible {
        // Counters involving files or driver calls are polled by a single
        // worker. The UI only receives completed snapshots.
        reading = dev
            .sensors
            .get_or_insert_with(|| sensors::Sensors::spawn(ui.ctx.adapter.clone()))
            .poll(ui.ctx.time);
        if ui.ctx.motion.rate() > 0. {
            ui.ctx.request_repaint();
        } else {
            ui.ctx.request_repaint_after(Duration::from_millis(750));
        }
    }
    let peak = frames.history.iter().copied().reduce(f32::max);
    let summary = [
        ("FPS", frames.fps()),
        (tr("Кадр", "Frame"), ms(frames.latest)),
        (tr("Пик", "Peak"), ms(peak)),
    ];
    ui.grid(3, 10., |ui, i| {
        ui.spacing = 2.;
        ui.caption(summary[i].0);
        ui.styled_text(
            &summary[i].1,
            TextStyle::new(if width < 435. { 16. } else { 19. }).weight(Weight::Semibold),
            ui.surface.text_color(),
        );
    });
    let r = ui.allocate(vec2(width, 82.));
    if r.intersects(&ui.clip) {
        plot(ui, r.shrink2(vec2(5., 3.)), &frames.history, hz);
    }
    let guide = ms(Some(1000. / f32::from(hz)));
    ui.caption(&format!(
        "{}  ·  {} {guide} ({hz} {})",
        tr("Интервалы кадров", "Frame intervals"),
        tr("ориентир", "guide"),
        tr("Гц", "Hz")
    ));
    settings_toggle(
        ui,
        tr("Закрепить FPS", "Pin FPS"),
        tr("Показывать на всех экранах", "Show on every screen"),
        &mut dev.pinned,
    );
    ui.separator();
    ui.strong(tr("Вычисления", "Processing"));
    let adapter = ui.ctx.adapter.clone();
    ui.caption(if adapter.is_empty() {
        tr("Адаптер неизвестен", "Unknown adapter")
    } else {
        &adapter
    });
    let window = ui.ctx.screen.size() * ui.ctx.pixels_per_point;
    let pct = stats.redrawn_px as f64 * 100. / (window.x * window.y).max(1.) as f64;
    let time = ms(stats.gpu_ms);
    let cpu = reading
        .cpu
        .map_or_else(|| "—".into(), |v| format!("{v:.1}%"));
    let rss = reading.resident.map_or_else(|| "—".into(), mib);
    let busy = reading.gpu.map_or_else(|| "—".into(), |v| format!("{v}%"));
    let memory = reading.vram.map_or_else(
        || "—".into(),
        |(used, total)| format!("{} / {} MiB", used / 1048576, total / 1048576),
    );
    ui.spacing = 5.;
    pair(ui, "CPU  ·  Mecta", &cpu);
    pair(ui, "RAM  ·  Mecta", &rss);
    pair(ui, tr("GPU  ·  устройство", "GPU  ·  device"), &busy);
    pair(ui, tr("VRAM  ·  устройство", "VRAM  ·  device"), &memory);
    ui.caption(tr(
        "100% CPU соответствует одному ядру. Прочерк означает, что измерение недоступно.",
        "100% CPU means one core. A dash means no reading is available.",
    ));
    ui.space(4.);
    ui.separator();
    ui.space(4.);
    ui.strong(tr("Отрисовка", "Renderer"));
    pair(
        ui,
        tr("Окно", "Window"),
        &format!(
            "{:.0} × {:.0} px  ·  {:.2}×",
            window.x, window.y, ui.ctx.pixels_per_point
        ),
    );
    pair(
        ui,
        tr("Качество кадра", "Frame quality"),
        &format!("{:?}", stats.quality),
    );
    pair(
        ui,
        tr("UI / отправка / GPU", "UI / encode / GPU"),
        &format!(
            "{:.2} / {:.2} / {time}",
            frames.info.ui_ms, frames.info.encode_ms
        ),
    );
    pair(
        ui,
        tr("Вызовы / проходы", "Draw calls / passes"),
        &format!("{} / {}", stats.draw_calls, stats.render_passes),
    );
    pair(
        ui,
        tr("Фигуры / стёкла", "Shapes / glass"),
        &format!("{} / {}", stats.shapes, stats.glasses),
    );
    pair(
        ui,
        tr("Обновлено полей", "Procedural updates"),
        &stats.field_updates.to_string(),
    );
    pair(ui, tr("Перерисовка", "Redrawn"), &format!("{pct:.1}%"));
    pair(
        ui,
        tr("Текстуры", "Textures"),
        &format!("{}  ·  {}", stats.textures, mib(stats.texture_bytes)),
    );
    pair(
        ui,
        tr("Буферы", "Buffers"),
        &format!("{}  ·  {}", stats.buffers, mib(stats.buffer_bytes)),
    );
    pair(
        ui,
        tr("Текст в кэше", "Cached layouts"),
        &ui.ctx.text.cached_layouts().to_string(),
    );
    ui.caption(tr(
        "Объёмы ресурсов указаны без накладных расходов драйвера. Панель входит в стоимость кадра.",
        "Resource sizes exclude driver overhead. Frame cost includes this panel.",
    ));
}

pub(super) fn runtime(ui: &mut Ui, app: &Mecta, journal: &mut Journal) {
    let rt = Runtime::read(app);
    let elapsed = app.running_since.map_or_else(
        || "—".into(),
        |t| {
            let s = (ui.ctx.time - t).max(0.) as u64;
            format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
        },
    );
    let progress = app
        .timings
        .progress()
        .map_or_else(|| "—".into(), |(done, total)| format!("{done} / {total}"));
    ui.spacing = 6.;
    ui.strong(tr("Сетевое ядро", "Network runtime"));
    pair(ui, tr("Процесс", "Process"), rt.status.label());
    pair(
        ui,
        tr("Движок / режим", "Engine / mode"),
        &format!("{}  ·  {}", rt.engine.label(), rt.mode.label()),
    );
    pair(ui, tr("Время работы", "Uptime"), &elapsed);
    pair(ui, tr("Проверка задержки", "Latency checks"), &progress);
    pair(
        ui,
        tr("Загрузок / ошибок", "Downloads / errors"),
        &format!("{} / {}", rt.fetching, rt.errors),
    );
    if rt.status == Status::Running && ui.clip.intersects(&ui.used()) {
        ui.ctx.request_repaint_after(Duration::from_secs(1));
    }
    ui.separator();
    ui.strong(tr("Ошибки шейдеров", "Shader errors"));
    if let Some(error) = &ui.ctx.shader_error {
        // This is a local renderer message from validating built-in WGSL.
        // Never copy the text into the session journal.
        let summary = error
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(10)
            .map(|s| crate::short(s, 148))
            .collect::<Vec<_>>()
            .join("\n");
        ui.styled_text(
            &summary,
            TextStyle::new(12.).mono(),
            ui.surface.text_color(),
        );
        if ui
            .add(GlassButton::new(tr("Скрыть ошибку", "Dismiss error")).small())
            .clicked()
        {
            ui.ctx.shader_error = None;
            ui.ctx.request_relayout();
        }
    } else {
        ui.caption(tr(
            "Ошибок не зарегистрировано",
            "No shader errors recorded",
        ));
    }
    ui.separator();
    ui.horizontal_centered(|ui| {
        ui.strong(tr("Журнал сеанса", "Session log"));
        if !journal.entries.is_empty()
            && ui
                .add(GlassButton::new(tr("Очистить", "Clear")).small())
                .clicked()
        {
            journal.entries.clear();
            ui.ctx.request_relayout();
        }
    });
    ui.caption(tr(
        "До 64 событий в памяти. Время с запуска Mecta.",
        "Up to 64 events in memory. Time since Mecta started.",
    ));
    for &(time, event) in journal.entries.iter().rev() {
        let stamp = format!("{:02}:{:05.2}", (time / 60.) as u64, time % 60.);
        pair(ui, &event.label(), &stamp);
    }
}

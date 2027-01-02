use super::*;
use crate::state::Persisted;
use rust_glass::{
    headless::Headless,
    input::{Event as Input, Key, Modifiers},
};

#[test]
fn no_sampling_or_layout_while_disabled() {
    let mut ctx = Context::new();
    let mut app = Mecta::with_state(Persisted::default());
    let info = FrameInfo::default();
    ctx.begin_frame(vec2(640., 520.), 1., 1., &[]);
    begin(&mut ctx, &mut app, &info);
    end(&mut ctx, &mut app);
    assert!(!ctx.inspect);
    assert!(ctx.layout_rects.is_empty());
    assert!(app.developer.is_none());
    assert_eq!(ctx.motion.rate(), 1.);
    assert!(ctx.repaint_deadline().is_none());
    app.developer = Some(Box::default());
    begin(&mut ctx, &mut app, &info);
    assert!(ctx.inspect);
    ctx.motion.set_rate(0.);
    app.state.onboarded = false;
    begin(&mut ctx, &mut app, &info);
    assert!(!ctx.inspect && app.developer.is_none());
    assert_eq!(ctx.motion.rate(), 1.);
    ctx.end_frame();
}

#[test]
fn history_uses_presented_intervals_only() {
    let mut frames = Frames::default();
    let mut info = FrameInfo::default();
    frames.record(0., &info);
    assert!(frames.history.is_empty());
    info.last.interval_ms = 1000. / 144.;
    for i in 1..=240 {
        frames.record(i as f64, &info);
        frames.record(i as f64, &info);
        assert_eq!(frames.history.len(), i.min(SAMPLES));
    }
    assert_eq!(frames.fps(), "144");
    info.last.interval_ms = 0.;
    frames.record(300., &info);
    assert_eq!(frames.fps(), "—");
    info.last.interval_ms = f32::NAN;
    frames.record(301., &info);
    assert_eq!(frames.fps(), "—");
}

#[test]
fn journal_is_bounded_and_ignores_sensitive_state() {
    let mut app = Mecta::with_state(Persisted::default());
    let mut journal = Journal::default();
    journal.observe(1., Runtime::read(&app), false);
    app.editor.url = "https://invalid.invalid/?token=do-not-log".into();
    app.fetch_errors.insert(5, "do-not-log".into());
    app.quick_link = "do-not-log".into();
    app.profile_name_draft = "do-not-log".into();
    journal.observe(2., Runtime::read(&app), true);
    let count = journal.entries.len();
    journal.observe(3., Runtime::read(&app), true);
    assert_eq!(journal.entries.len(), count);
    assert!(
        journal
            .entries
            .iter()
            .all(|(_, e)| !e.label().contains("do-not-log"))
    );
    for i in 0..250 {
        app.tab = i % 3;
        journal.observe(i as f64, Runtime::read(&app), true);
    }
    assert_eq!(journal.entries.len(), EVENTS);
    assert_eq!(journal.entries.back().unwrap().0, 249.);
}

#[test]
fn overlay_uses_physical_damage_and_independent_visual_time() {
    let r = inspect::damage([200, 90, 600, 300], 2.);
    assert_eq!(r.min, vec2(100., 45.));
    assert_eq!(r.max, vec2(400., 195.));
    let mut ctx = Context::new();
    let mut controls = inspect::Inspect::default();
    let modifier = Input::Modifiers(Modifiers {
        ctrl: true,
        alt: true,
        ..Default::default()
    });
    let size = vec2(640., 520.);
    ctx.frame_limit = 120;
    ctx.begin_frame(size, 1., 1., &[modifier, Input::Key(Key::Space)]);
    controls.shortcuts(&mut ctx);
    ctx.end_frame();
    let paused_at = ctx.motion.time;
    ctx.begin_frame(size, 1., 5., &[Input::Key(Key::Right)]);
    controls.shortcuts(&mut ctx);
    assert_eq!(ctx.motion.time, paused_at);
    assert_eq!(ctx.repaint_deadline(), Some(5.));
    ctx.end_frame();
    ctx.begin_frame(size, 1., 5.1, &[]);
    controls.shortcuts(&mut ctx);
    assert!((ctx.motion.time - paused_at - 1. / 120.).abs() < 1e-6);
    ctx.end_frame();
    ctx.begin_frame(size, 1., 6., &[]);
    assert!((ctx.motion.time - paused_at - 1. / 120.).abs() < 1e-6);
    ctx.end_frame();
}

struct Panel(Mecta);
impl App for Panel {
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        crate::appearance::apply(ctx, &self.0.state.prefs);
        begin(ctx, &mut self.0, info);
        crate::background::draw(ctx, &self.0.state.prefs, None);
        region(ctx, "panel", ctx.screen.shrink(20.), |ui| {
            settings(ui, &mut self.0)
        });
        end(ctx, &mut self.0);
    }
}

fn click(h: &mut Headless, app: &mut Panel, label: &str) {
    let target = h
        .ctx
        .access_nodes()
        .iter()
        .find(|node| node.label == label)
        .unwrap_or_else(|| panic!("no control {label}"))
        .rect
        .center();
    for event in [
        Input::PointerMoved(target),
        Input::PointerDown,
        Input::PointerUp,
    ] {
        h.step(app, 1. / 60., &[event]);
    }
    h.step(app, 1. / 60., &[]);
}

#[test]
#[ignore = "renders diagnostics with a GPU"]
fn developer_gallery() {
    for (width, height, ppp, dark) in [(740, 1024, 1., true), (928, 2048, 2., false)] {
        let mut h = Headless::new(width, height, ppp).unwrap();
        let mut app = Panel(Mecta::with_state(Persisted::default()));
        app.0.state.prefs.dark = dark;
        crate::widgets::load_fonts(&mut h.ctx);
        h.ctx.set_accessibility(true);
        let toggle = tr("Режим разработчика", "Developer mode");
        h.step(&mut app, 1. / 60., &[]);
        assert!(app.0.developer.is_none());
        click(&mut h, &mut app, toggle);
        assert!(app.0.developer.is_some() && h.ctx.inspect);
        let beta = tr("Многопоточность · бета", "Multithreading · Beta");
        assert!(app.0.developer.as_ref().unwrap().search.is_none());
        click(&mut h, &mut app, beta);
        assert!(app.0.developer.as_ref().unwrap().search.is_some());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/mecta-tests/shots");
        std::fs::create_dir_all(&dir).unwrap();
        for (i, label) in [
            tr("Кадры", "Frames"),
            tr("Движение", "Motion"),
            tr("Журнал", "Runtime"),
            tr("Пробы", "Preview"),
        ]
        .iter()
        .enumerate()
        {
            click(&mut h, &mut app, label);
            for _ in 0..24 {
                h.step(&mut app, 1. / 60., &[]);
            }
            assert_eq!(app.0.developer.as_ref().unwrap().tab, i);
            assert!(h.ctx.shader_error.is_none(), "{:?}", h.ctx.shader_error);
            assert!(h.info.gpu.draw_calls > 0 && h.info.gpu.textures > 0);
            let name = format!("diagnostics-{width}-{i}.png");
            image::save_buffer(
                dir.join(name),
                &h.pixels(),
                width,
                height,
                image::ColorType::Rgba8,
            )
            .unwrap();
            if i == 0 {
                eprintln!(
                    "{}  {:?}",
                    h.describe(),
                    app.0
                        .developer
                        .as_mut()
                        .unwrap()
                        .sensors
                        .as_mut()
                        .unwrap()
                        .poll(h.ctx.time)
                );
            }
        }
        click(&mut h, &mut app, toggle);
        assert!(!h.ctx.inspect && app.0.developer.is_none());
    }
}

//! Headless visual and interaction checks.
//!
//! Tests that render need a GPU; they are ignored by default and run with
//! `cargo test -- --ignored --test-threads=1`.

use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rust_glass::accessibility::{Node, Role};
use rust_glass::headless::Headless;
use rust_glass::input::{Event, Key};
use rust_glass::prelude::*;

use crate::Mecta;
use crate::runtime;
use crate::state::{
    BackgroundMode, ConnectionMode, ConnectionPrefs, Engine, Experience, Persisted, Server,
    ServerKind, Subscription, TileSize, Transport, UiPrefs,
};

const W: u32 = 1080;
const H: u32 = 740;

fn shots_dir() -> PathBuf {
    let dir = PathBuf::from("/tmp/opencode/shots");
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn save_png(name: &str, w: u32, h: u32, rgba: &[u8]) {
    let path = shots_dir().join(name);
    let file = fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(rgba).unwrap();
}

fn demo_server(id: u64, name: &str, host: &str) -> Server {
    Server {
        id,
        name: name.into(),
        kind: ServerKind::Vless,
        host: host.into(),
        port: 443,
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        transport: Transport::Ws,
        path: "/ws".into(),
        host_header: "example.com".into(),
        tls: true,
        sni: "example.com".into(),
        ..Default::default()
    }
}

fn sample() -> Persisted {
    Persisted {
        subscriptions: vec![
            Subscription {
                id: 1,
                name: "Домашняя сеть".into(),
                url: "https://sub.example.com/api/v1/subscribe?token=home".into(),
                servers: vec![
                    demo_server(1, "Франкфурт", "203.0.113.10"),
                    demo_server(2, "Амстердам", "203.0.113.11"),
                ],
                selected_server: Some(1),
                size: TileSize::Small,
            },
            Subscription {
                id: 2,
                name: "Рабочая — Европа".into(),
                url: "https://vpn.work.example/sub/eu-central-1".into(),
                servers: vec![Server {
                    id: 1,
                    name: "Стокгольм".into(),
                    kind: ServerKind::Hysteria2,
                    host: "203.0.113.20".into(),
                    port: 443,
                    password: "demo-password".into(),
                    tls: true,
                    sni: "hy.example.com".into(),
                    ..Default::default()
                }],
                selected_server: Some(1),
                size: TileSize::Small,
            },
            Subscription {
                id: 3,
                name: "Резервная".into(),
                url: "https://backup.example.org/config.yaml".into(),
                servers: vec![Server {
                    id: 1,
                    name: "Цюрих".into(),
                    kind: ServerKind::Trojan,
                    host: "203.0.113.30".into(),
                    port: 443,
                    password: "demo-password".into(),
                    tls: true,
                    sni: "tr.example.org".into(),
                    ..Default::default()
                }],
                selected_server: Some(1),
                size: TileSize::Small,
            },
        ],
        active: Some(1),
        enabled: false,
        next_id: 4,
        prefs: UiPrefs::default(),
        connection: ConnectionPrefs::default(),
        ..Persisted::default()
    }
}

fn use_config(state: &Persisted) -> PathBuf {
    let dir = PathBuf::from("/tmp/opencode/mecta-test-config");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.json"), serde_json::to_string_pretty(state).unwrap()).unwrap();
    // SAFETY: the rendering tests run sequentially with `--test-threads=1`.
    unsafe { std::env::set_var("MECTA_CONFIG_DIR", &dir) };
    dir
}

fn saved(dir: &Path) -> Persisted {
    let text = fs::read_to_string(dir.join("config.json")).expect("config.json was written");
    serde_json::from_str(&text).expect("config.json is valid")
}

fn shot(name: &str, h: &Headless) {
    let (w, hgt) = (h.ctx.screen.width().round() as u32, h.ctx.screen.height().round() as u32);
    save_png(name, w, hgt, &h.pixels());
}

fn find<'a>(h: &'a Headless, label: &str, role: Option<Role>) -> &'a Node {
    let nodes = h.ctx.access_nodes();
    nodes
        .iter()
        .rev()
        .find(|n| n.label == label && role.is_none_or(|r| n.role == r))
        .unwrap_or_else(|| {
            let all: Vec<String> = nodes.iter().map(|n| format!("{:?}:{}", n.role, n.label)).collect();
            panic!("no node {label:?} ({role:?}); have: {}", all.join(" | "));
        })
}

fn has_label(h: &Headless, label: &str, role: Option<Role>) -> bool {
    h.ctx
        .access_nodes()
        .iter()
        .any(|n| n.label == label && role.is_none_or(|r| n.role == r))
}

fn center(h: &Headless, label: &str, role: Option<Role>) -> Vec2 {
    find(h, label, role).rect.center()
}

fn park(h: &mut Headless, app: &mut Mecta) {
    h.step(app, 1.0 / 60.0, &[Event::PointerMoved(vec2(12.0, 360.0))]);
    h.settle(app, 2.0);
}

fn click(h: &mut Headless, app: &mut Mecta, pos: Vec2) {
    h.step(app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(app, 1.0 / 60.0, &[Event::PointerUp]);
    h.settle(app, 2.0);
}

fn click_label(h: &mut Headless, app: &mut Mecta, label: &str, role: Option<Role>) {
    let pos = center(h, label, role);
    click(h, app, pos);
}

fn press_escape(h: &mut Headless, app: &mut Mecta) {
    h.step(app, 1.0 / 60.0, &[Event::Key(Key::Escape)]);
    h.settle(app, 2.0);
}

fn start(state: &Persisted) -> (Mecta, Headless, PathBuf) {
    let dir = use_config(state);
    let mut app = Mecta::new();
    let mut h = Headless::new(W, H, 1.0).expect("GPU for headless rendering");
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    h.settle(&mut app, 2.0);
    park(&mut h, &mut app);
    (app, h, dir)
}

fn open_settings(h: &mut Headless, app: &mut Mecta) {
    click_label(h, app, "Настройки", Some(Role::Tab));
    park(h, app);
}

fn open_home(h: &mut Headless, app: &mut Mecta) {
    click_label(h, app, "Главная", Some(Role::Tab));
    park(h, app);
}

/// Drags the pointer across the picker and returns the chosen color.
fn pick_color(h: &mut Headless, app: &mut Mecta, well_label: &str) {
    click_label(h, app, well_label, Some(Role::ColorWell));
    h.settle(app, 1.0);

    let pad = find(h, "Насыщенность и яркость", Some(Role::Slider)).rect;
    click(
        h,
        app,
        vec2(pad.min.x + pad.width() * 0.82, pad.min.y + pad.height() * 0.24),
    );

    let bar = find(h, "Оттенок", Some(Role::Slider)).rect;
    click(
        h,
        app,
        vec2(bar.min.x + 8.0 + (bar.width() - 16.0) * 0.72, bar.center().y),
    );
    h.settle(app, 1.0);
}

fn photo_fixture() -> PathBuf {
    let dir = PathBuf::from("/tmp/opencode/mecta-test-photos");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sunset.png");
    // A small synthetic horizon: warm top fading into cool water.
    let img = image::RgbaImage::from_fn(480, 270, |x, y| {
        let fx = x as f32 / 479.0;
        let fy = y as f32 / 269.0;
        let sun = (-((fx - 0.62).powi(2) * 60.0 + (fy - 0.38).powi(2) * 90.0)).exp();
        let horizon = 0.55;
        let (mut r, mut g, mut b) = if fy < horizon {
            (255.0 * (0.96 - 0.25 * fy) + 40.0 * sun, 150.0 - 55.0 * fy + 90.0 * sun, 95.0 + 90.0 * fy)
        } else {
            (36.0 + 60.0 * (fy - horizon), 80.0 + 85.0 * (fy - horizon), 140.0 + 70.0 * (fy - horizon))
        };
        r = r.clamp(0.0, 255.0);
        g = g.clamp(0.0, 255.0);
        b = b.clamp(0.0, 255.0);
        image::Rgba([r as u8, g as u8, b as u8, 255])
    });
    img.save(&path).unwrap();
    path
}

#[test]
#[ignore = "renders with a GPU"]
fn tour() {
    let (mut app, mut h, _dir) = start(&sample());
    shot("01-home.png", &h);

    open_settings(&mut h, &mut app);
    shot("02-settings.png", &h);

    // Pick a ready-made gradient.
    click_label(&mut h, &mut app, "Фон", Some(Role::Tab));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Закат", Some(Role::RadioButton));
    park(&mut h, &mut app);
    shot("03-settings-gradient.png", &h);

    // Custom gradient colors through the color picker popup.
    pick_color(&mut h, &mut app, "Начальный цвет градиента");
    shot("04-color-picker.png", &h);
    press_escape(&mut h, &mut app);
    shot("05-settings-custom-gradient.png", &h);

    // Solid background, including a light one that flips header ink.
    click_label(&mut h, &mut app, "Однотонный", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("06-settings-solid.png", &h);
    click_label(&mut h, &mut app, "Океан", Some(Role::RadioButton));
    park(&mut h, &mut app);
    shot("07-settings-solid-ocean.png", &h);
    open_home(&mut h, &mut app);
    shot("08-home-solid.png", &h);

    // A photo dropped onto the window.
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Фото", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("09-settings-photo-empty.png", &h);
    let photo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/zashboard/assets/earth-day-O5DYyPrv.webp");
    app.file_dropped(&mut h.ctx, &photo);
    park(&mut h, &mut app);
    shot("10-settings-photo.png", &h);
    open_home(&mut h, &mut app);
    shot("11-home-photo.png", &h);

    // Light appearance with the same photo and a calm motion setting.
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Оформление", Some(Role::Tab));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Светлая", Some(Role::RadioButton));
    park(&mut h, &mut app);
    open_home(&mut h, &mut app);
    shot("12-home-photo-light.png", &h);
}

#[test]
#[ignore = "renders with a GPU"]
fn compact_window() {
    let dir = use_config(&Persisted {
        prefs: UiPrefs {
            background: BackgroundMode::Solid,
            solid_color: 0xDDE3EE,
            ..UiPrefs::default()
        },
        ..sample()
    });
    let _ = dir;
    let mut app = Mecta::new();
    let mut h = Headless::new(640, 520, 1.0).expect("GPU for headless rendering");
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    h.settle(&mut app, 2.0);
    park(&mut h, &mut app);
    shot("13-compact-home.png", &h);

    open_settings(&mut h, &mut app);
    shot("14-compact-settings.png", &h);
    // Scroll down to make sure every section still lays out in 640 points.
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(vec2(320.0, 260.0))]);
    h.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -2000.0))]);
    h.settle(&mut app, 2.0);
    shot("15-compact-settings-bottom.png", &h);
}

#[test]
#[ignore = "renders with a GPU"]
fn subscription_blocks_resize_on_long_press() {
    let (mut app, mut h, dir) = start(&sample());
    shot("21-home-blocks.png", &h);

    // A long press on an inactive block opens its size control without
    // switching traffic to it, and a click on the block leaves the control.
    let pos = center(&h, "Рабочая — Европа", Some(Role::RadioButton));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    for _ in 0..32 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    h.settle(&mut app, 1.0);
    assert_eq!(app.resize_id, Some(2));
    assert_eq!(app.state.active, Some(1), "holding must not activate the block");
    assert_eq!(app.state.subscriptions[1].size, TileSize::Small);
    let rect = find(&h, "Рабочая — Европа", Some(Role::RadioButton)).rect;
    click(&mut h, &mut app, vec2(rect.center().x, rect.max.y - 26.0));
    assert_eq!(app.resize_id, None);
    assert_eq!(app.state.active, Some(1));

    // A short press shows progress but does not open the control.
    let pos = center(&h, "Домашняя сеть", Some(Role::RadioButton));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    for _ in 0..16 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    assert_eq!(app.resize_id, None, "a short hold is still a tap");
    shot("22-block-holding.png", &h);

    // Keep holding: the size control opens and stays open after release.
    for _ in 0..16 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    assert_eq!(app.resize_id, Some(1));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    h.settle(&mut app, 1.0);
    assert_eq!(app.resize_id, Some(1), "releasing keeps the size control open");
    assert_eq!(app.state.active, Some(1), "a long press is not a click");
    shot("23-block-resize.png", &h);

    // Pick a wide block: the size is applied and saved.
    click_label(&mut h, &mut app, "Широкий блок", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.resize_id, None);
    assert_eq!(app.state.subscriptions[0].size, TileSize::Wide);
    assert_eq!(saved(&dir).subscriptions[0].size, TileSize::Wide);
    shot("24-home-wide.png", &h);

    // Escape leaves the size control without changing the block.
    let pos = center(&h, "Домашняя сеть", Some(Role::RadioButton));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    for _ in 0..32 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    h.settle(&mut app, 1.0);
    assert_eq!(app.resize_id, Some(1));
    press_escape(&mut h, &mut app);
    assert_eq!(app.resize_id, None);
    assert_eq!(app.state.subscriptions[0].size, TileSize::Wide);

    // Grow it to the large block with a server list preview.
    let pos = center(&h, "Домашняя сеть", Some(Role::RadioButton));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    for _ in 0..32 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    h.settle(&mut app, 1.0);
    click_label(&mut h, &mut app, "Большой блок", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.subscriptions[0].size, TileSize::Large);
    assert_eq!(saved(&dir).subscriptions[0].size, TileSize::Large);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(vec2(540.0, 400.0))]);
    h.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -400.0))]);
    h.settle(&mut app, 2.0);
    shot("25-home-large.png", &h);
}

#[test]
#[ignore = "renders with a GPU"]
fn about_shows_logo_and_shakes_name() {
    let (mut app, mut h, _dir) = start(&sample());
    assert!(app.brand.logo.is_some(), "logo.png must be uploaded");
    assert!(app.brand.svg.is_some(), "about.svg banner must be rendered");
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "О приложении", Some(Role::Tab));
    park(&mut h, &mut app);

    // Clicking the app name starts the shake; catch it mid-flight.
    let name = center(&h, "Mecta", Some(Role::Button));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(name)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    for _ in 0..5 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    shot("26-about-shake.png", &h);
    h.settle(&mut app, 2.0);
    assert!(has_label(&h, "Mecta", Some(Role::Button)));

    // The config path button still works from the About card.
    click_label(&mut h, &mut app, "Копировать путь", Some(Role::Button));
    park(&mut h, &mut app);
}

#[test]
#[ignore = "renders with a GPU"]
fn background_modes_persist() {
    let (mut app, mut h, dir) = start(&sample());
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Фон", Some(Role::Tab));
    park(&mut h, &mut app);

    // Solid mode and a ready-made solid color.
    click_label(&mut h, &mut app, "Однотонный", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Solid);
    assert_eq!(saved(&dir).prefs.background, BackgroundMode::Solid);

    click_label(&mut h, &mut app, "Бордо", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.solid_color, 0x3B0712);
    assert_eq!(saved(&dir).prefs.solid_color, 0x3B0712);

    // A custom solid color from the picker popup.
    pick_color(&mut h, &mut app, "Цвет фона");
    assert!(has_label(&h, "Насыщенность и яркость", Some(Role::Slider)));
    press_escape(&mut h, &mut app);
    assert!(!has_label(&h, "Насыщенность и яркость", Some(Role::Slider)));
    assert_ne!(app.state.prefs.solid_color, 0x3B0712);
    assert_eq!(saved(&dir).prefs.solid_color, app.state.prefs.solid_color);

    // Gradient presets.
    click_label(&mut h, &mut app, "Градиент", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Gradient);
    click_label(&mut h, &mut app, "Океан", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!((app.state.prefs.gradient_from, app.state.prefs.gradient_to), (0x041C2C, 0x0E7490));
    let disk = saved(&dir);
    assert_eq!((disk.prefs.gradient_from, disk.prefs.gradient_to), (0x041C2C, 0x0E7490));

    // Custom gradient end color and hue.
    let before = app.state.prefs.gradient_to;
    pick_color(&mut h, &mut app, "Конечный цвет градиента");
    press_escape(&mut h, &mut app);
    assert_ne!(app.state.prefs.gradient_to, before);
    assert_eq!(saved(&dir).prefs.gradient_to, app.state.prefs.gradient_to);

    // A full reload reads back exactly what is on screen.
    let reloaded = Persisted::load();
    assert_eq!(reloaded.prefs, app.state.prefs);
}

#[test]
#[ignore = "renders with a GPU"]
fn photo_background_drop_reload_and_remove() {
    let (mut app, mut h, dir) = start(&sample());
    let good = photo_fixture();
    let bad = dir.join("not-a-photo.txt");
    fs::write(&bad, "definitely not an image").unwrap();

    // An invalid file is refused and leaves the gradient in place.
    app.file_dropped(&mut h.ctx, &bad);
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Gradient);
    assert!(app.state.prefs.background_photo.is_empty());
    assert!(app.photo.is_none());
    assert!(app.photo_error.is_some());

    // A dropped image switches to photo mode and is saved.
    app.file_dropped(&mut h.ctx, &good);
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Photo);
    assert_eq!(app.state.prefs.background_photo, good.to_string_lossy());
    assert!(app.photo.is_some());
    assert!(app.photo_error.is_none());
    let disk = saved(&dir);
    assert_eq!(disk.prefs.background, BackgroundMode::Photo);
    assert_eq!(disk.prefs.background_photo, good.to_string_lossy());
    let photo = app.photo.as_ref().unwrap();
    assert_eq!((photo.width, photo.height), (480, 270));
    assert!(photo.luminance > 0.1 && photo.luminance < 0.9);

    // A fresh process loads the saved photo at startup.
    let mut second = Mecta::new();
    let mut h2 = Headless::new(W, H, 1.0).expect("GPU for headless rendering");
    h2.ctx.set_accessibility(true);
    second.setup(&mut h2.ctx);
    h2.settle(&mut second, 2.0);
    assert_eq!(second.state.prefs.background, BackgroundMode::Photo);
    assert!(second.photo.is_some(), "stored photo must be uploaded on startup");

    // Settings shows the current file and removes it with "Убрать".
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Фон", Some(Role::Tab));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Фото", Some(Role::Tab));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Выбрать фото…", Some(Role::Button)));
    assert!(has_label(&h, "Убрать", Some(Role::Button)));
    click_label(&mut h, &mut app, "Убрать", Some(Role::Button));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Gradient);
    assert!(app.state.prefs.background_photo.is_empty());
    assert!(app.photo.is_none());
    assert_eq!(saved(&dir).prefs.background, BackgroundMode::Gradient);
    assert!(saved(&dir).prefs.background_photo.is_empty());

    // Dropping a broken file once more while in photo mode explains the fallback.
    app.file_dropped(&mut h.ctx, &good);
    park(&mut h, &mut app);
    app.file_dropped(&mut h.ctx, &bad);
    park(&mut h, &mut app);
    // The working photo is kept when a replacement fails.
    assert!(app.photo.is_some());
    assert_eq!(app.state.prefs.background_photo, good.to_string_lossy());
    assert!(app.photo_error.is_none());
}

#[test]
#[ignore = "renders with a GPU"]
fn reset_clears_background_preferences() {
    let prefs = UiPrefs {
        dark: false,
        accent: 2,
        background: BackgroundMode::Solid,
        solid_color: 0x123456,
        gradient_from: 0x111111,
        gradient_to: 0x222222,
        ..UiPrefs::default()
    };
    let mut state = sample();
    state.prefs = prefs;
    let (mut app, mut h, dir) = start(&state);
    open_settings(&mut h, &mut app);

    // Open the reset category and confirm.
    click_label(&mut h, &mut app, "Сброс", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("03-settings-bottom.png", &h);
    click_label(&mut h, &mut app, "Сбросить всё", Some(Role::Button));
    h.settle(&mut app, 1.0);
    assert!(has_label(&h, "Сбросить Mecta?", Some(Role::Heading)) || has_label(&h, "Сбросить Mecta?", None));
    click_label(&mut h, &mut app, "Сбросить", Some(Role::Button));
    park(&mut h, &mut app);

    assert_eq!(app.state.prefs, UiPrefs::default());
    assert!(app.state.subscriptions.is_empty());
    assert!(app.photo.is_none());
    let disk = saved(&dir);
    assert_eq!(disk.prefs, UiPrefs::default());
    assert!(disk.subscriptions.is_empty());
}

/// Steps frames until `done` is true, for at most `max_steps` frames.
fn wait_until(
    h: &mut Headless,
    app: &mut Mecta,
    what: &str,
    max_steps: usize,
    mut done: impl FnMut(&Mecta) -> bool,
) {
    for _ in 0..max_steps {
        if done(app) {
            h.settle(app, 0.3);
            return;
        }
        h.step(app, 1.0 / 60.0, &[]);
        // Engine startup and downloads happen in real time, while headless
        // frames can run much faster than 60 per second.
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for {what}");
}

fn port_open(port: u16) -> bool {
    TcpStream::connect_timeout(
        &format!("127.0.0.1:{port}").parse().unwrap(),
        Duration::from_millis(500),
    )
    .is_ok()
}

/// A local proxy port with a free `port + 1` for Xray's HTTP inbound.
fn free_proxy_port() -> u16 {
    for _ in 0..100 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        if port < 65534 && TcpListener::bind(("127.0.0.1", port + 1)).is_ok() {
            return port;
        }
    }
    panic!("no free proxy port pair");
}

fn proxy_test_server() -> Server {
    Server {
        id: 1,
        name: "Тестовый узел".into(),
        kind: ServerKind::Vless,
        host: "203.0.113.10".into(),
        port: 443,
        uuid: "11111111-2222-3333-4444-555555555555".into(),
        transport: Transport::Ws,
        path: "/ws".into(),
        host_header: "example.com".into(),
        tls: true,
        sni: "example.com".into(),
        ..Default::default()
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn subscriptions_download_from_file_and_show_errors() {
    let fixture_dir = PathBuf::from("/tmp/opencode/mecta-test-subs");
    let _ = fs::remove_dir_all(&fixture_dir);
    fs::create_dir_all(&fixture_dir).unwrap();
    let fixture = fixture_dir.join("sub.txt");
    let first = [
        "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=ws&security=tls&sni=example.com&path=%2Fws#Первый",
        "trojan://demo-password@203.0.113.30:443?security=tls&sni=tr.example.org#Второй",
    ]
    .join("\n");
    fs::write(&fixture, &first).unwrap();

    let mut state = Persisted::default();
    state.subscriptions = vec![Subscription {
        id: 1,
        name: "Файл".into(),
        url: format!("file://{}", fixture.display()),
        servers: Vec::new(),
        selected_server: None,
        size: TileSize::Small,
    }];
    state.active = Some(1);
    state.next_id = 2;
    state.connection = ConnectionPrefs {
        engine: Engine::SingBox,
        mode: ConnectionMode::Proxy,
        port: 17999,
                ..ConnectionPrefs::default()
            };
    let (mut app, mut h, dir) = start(&state);

    // The empty subscription is downloaded once on startup.
    wait_until(&mut h, &mut app, "initial subscription", 600, |app| {
        !app.fetching.contains_key(&1)
    });
    assert_eq!(app.state.subscriptions[0].servers.len(), 2);
    assert_eq!(app.state.subscriptions[0].selected_server, Some(1));
    assert_eq!(saved(&dir).subscriptions[0].servers.len(), 2);
    assert!(has_label(&h, "Серверов: 2", Some(Role::Label)));
    shot("16-subscription-loaded.png", &h);

    // Refresh picks up a server added to the file.
    let second = format!("{first}\nvless://aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee@203.0.113.11:443?security=tls#Третий");
    fs::write(&fixture, &second).unwrap();
    click_label(&mut h, &mut app, "Обновить подписку", Some(Role::Button));
    wait_until(&mut h, &mut app, "refresh", 600, |app| {
        app.state.subscriptions[0].servers.len() == 3
    });
    assert_eq!(saved(&dir).subscriptions[0].servers.len(), 3);

    // A broken answer keeps the working servers and shows the error.
    fs::write(&fixture, "definitely not a subscription").unwrap();
    click_label(&mut h, &mut app, "Обновить подписку", Some(Role::Button));
    wait_until(&mut h, &mut app, "refresh error", 600, |app| {
        app.fetch_errors.contains_key(&1)
    });
    assert_eq!(app.state.subscriptions[0].servers.len(), 3);
    assert_eq!(saved(&dir).subscriptions[0].servers.len(), 3);
    assert!(
        h.ctx
            .access_nodes()
            .iter()
            .any(|n| n.role == Role::Label && n.label.starts_with("Ошибка обновления:"))
    );
    shot("17-subscription-error.png", &h);

    // Fixing the file clears the error on the next refresh.
    fs::write(&fixture, &first).unwrap();
    click_label(&mut h, &mut app, "Обновить подписку", Some(Role::Button));
    wait_until(&mut h, &mut app, "recovered refresh", 600, |app| {
        !app.fetch_errors.contains_key(&1) && app.state.subscriptions[0].servers.len() == 2
    });
}

#[test]
#[ignore = "renders with a GPU"]
fn connection_controls_persist_engine_mode_and_server() {
    let (mut app, mut h, dir) = start(&sample());

    // Mode and engine segmented controls live on Home.
    click_label(&mut h, &mut app, "Только прокси", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.connection.mode, ConnectionMode::Proxy);
    assert_eq!(saved(&dir).connection.mode, ConnectionMode::Proxy);

    click_label(&mut h, &mut app, "Xray", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.connection.engine, Engine::Xray);
    assert_eq!(saved(&dir).connection.engine, Engine::Xray);
    shot("18-home-connection.png", &h);

    // The picker lists every subscription's servers.
    click_label(&mut h, &mut app, "Выбрать сервер", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Франкфурт", Some(Role::RadioButton)));
    assert!(has_label(&h, "Амстердам", Some(Role::RadioButton)));
    assert!(has_label(&h, "Стокгольм", Some(Role::RadioButton)));
    assert!(has_label(&h, "Обновить «Домашняя сеть»", Some(Role::Button)));
    shot("19-server-picker.png", &h);

    click_label(&mut h, &mut app, "Амстердам", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.active, Some(1));
    assert_eq!(app.state.subscriptions[0].selected_server, Some(2));
    assert_eq!(saved(&dir).subscriptions[0].selected_server, Some(2));

    // A server from another subscription also activates that subscription.
    click_label(&mut h, &mut app, "Выбрать сервер", Some(Role::Button));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Стокгольм", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.active, Some(2));
    assert_eq!(app.state.subscriptions[1].selected_server, Some(1));
    assert_eq!(saved(&dir).active, Some(2));

    // Escape closes the sheet without changing anything.
    click_label(&mut h, &mut app, "Выбрать сервер", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Цюрих", Some(Role::RadioButton)));
    press_escape(&mut h, &mut app);
    park(&mut h, &mut app);
    assert!(!has_label(&h, "Цюрих", Some(Role::RadioButton)));

    // TUN and mixed modes are selectable without connecting.
    click_label(&mut h, &mut app, "Только TUN", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(saved(&dir).connection.mode, ConnectionMode::Tun);
    click_label(&mut h, &mut app, "Смешанный", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(saved(&dir).connection.mode, ConnectionMode::Mixed);
    assert!(!app.state.enabled);
}

#[test]
#[ignore = "renders with a GPU"]
fn proxy_connection_starts_switches_engine_and_stops() {
    if runtime::find_engine(Engine::SingBox).is_err() || runtime::find_engine(Engine::Xray).is_err() {
        eprintln!("skipping: sing-box and Xray binaries are required");
        return;
    }
    let port = free_proxy_port();
    let mut state = Persisted::default();
    state.subscriptions = vec![Subscription {
        id: 1,
        name: "Тест".into(),
        url: "https://example.invalid/sub".into(),
        servers: vec![proxy_test_server()],
        selected_server: Some(1),
        size: TileSize::Small,
    }];
    state.active = Some(1);
    state.next_id = 2;
    state.connection = ConnectionPrefs {
        engine: Engine::SingBox,
        mode: ConnectionMode::Proxy,
        port,
                ..ConnectionPrefs::default()
            };
    let (mut app, mut h, dir) = start(&state);

    // Turning the switch on starts the engine and opens the mixed port.
    click_label(&mut h, &mut app, "Подключение", Some(Role::Switch));
    wait_until(&mut h, &mut app, "sing-box proxy", 900, |app| {
        app.runner.is_connected()
    });
    assert!(app.state.enabled);
    assert_eq!(saved(&dir).enabled, true);
    assert!(port_open(port), "sing-box must listen on the mixed port");
    shot("20-proxy-connected.png", &h);

    // Switching the engine restarts the process with Xray, which also opens
    // the HTTP inbound on port + 1.
    click_label(&mut h, &mut app, "Xray", Some(Role::Tab));
    wait_until(&mut h, &mut app, "xray proxy", 900, |app| {
        app.state.connection.engine == Engine::Xray && app.runner.is_connected()
    });
    assert!(port_open(port + 1), "Xray must listen on the HTTP port");
    assert!(app.state.enabled);

    // Turning it off stops the engine and closes both ports.
    click_label(&mut h, &mut app, "Подключение", Some(Role::Switch));
    wait_until(&mut h, &mut app, "disconnect", 600, |app| {
        !app.state.enabled && !app.runner.is_connected()
    });
    assert!(!port_open(port));
    assert!(!port_open(port + 1));
    assert_eq!(saved(&dir).enabled, false);
}

#[test]
#[ignore = "renders with a GPU"]
fn onboarding_and_profiles() {
    let state = Persisted {
        onboarded: false,
        experience: Experience::Simple,
        ..Persisted::default()
    };
    let (mut app, mut h, dir) = start(&state);
    assert!(!app.state.onboarded);
    shot("27-onboarding-hello.png", &h);

    // Enter moves from the multilingual greeting to the mode choice.
    h.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
    h.settle(&mut app, 1.0);
    shot("28-onboarding-mode.png", &h);

    // Pro is chosen and kept, the first profile is created.
    click_label(&mut h, &mut app, "Для профи", Some(Role::RadioButton));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Начать", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(app.state.onboarded);
    assert_eq!(app.state.experience, Experience::Pro);
    assert_eq!(app.state.profiles.len(), 1);
    assert_eq!(saved(&dir).profiles.len(), 1);
    shot("29-home-pro.png", &h);

    // A second person is added through the profile switcher sheet.
    click_label(&mut h, &mut app, "Профиль: Мой профиль", Some(Role::Button));
    park(&mut h, &mut app);
    shot("30-profile-sheet.png", &h);
    click_label(&mut h, &mut app, "Создать", Some(Role::Button));
    park(&mut h, &mut app);
    assert_eq!(app.state.profiles.len(), 2);
    assert_eq!(saved(&dir).profiles.len(), 2);
    assert!(!app.profile_sheet_open);
    assert_eq!(app.state.active_profile, app.state.profiles[1].id);
}

#[test]
#[ignore = "renders with a GPU"]
fn onboarding_compact_and_cjk_greeting() {
    let state = Persisted {
        onboarded: false,
        experience: Experience::Simple,
        ..Persisted::default()
    };
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut h = Headless::new(640, 520, 1.0).expect("GPU for headless rendering");
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);

    // Jump to the Japanese greeting, fully written, in the compact window.
    app.onboarding_hello_at = -(9.0 * 2.4 + 1.3);
    h.step(&mut app, 1.0 / 60.0, &[]);
    shot("33-onboarding-compact-cjk.png", &h);

    // Enter opens the compact mode card; catch the hand-off halfway.
    h.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
    h.step(&mut app, 0.26, &[]);
    shot("34-onboarding-transition.png", &h);
    h.settle(&mut app, 1.0);
    shot("35-onboarding-compact-mode.png", &h);
    assert!(has_label(&h, "Простой", Some(Role::RadioButton)));
    assert!(has_label(&h, "Для профи", Some(Role::RadioButton)));
    assert!(has_label(&h, "Начать", Some(Role::Button)));
    assert!(has_label(&h, "Назад", Some(Role::Button)));
}

#[test]
#[ignore = "renders with a GPU"]
fn simple_quick_add_shows_pay_flash() {
    let state = Persisted {
        onboarded: true,
        experience: Experience::Simple,
        ..Persisted::default()
    };
    let (mut app, mut h, dir) = start(&state);
    shot("31-simple-empty.png", &h);

    app.quick_link = "https://example.invalid/sub".into();
    // Click without settling so the success badge is caught mid-flight.
    let pos = center(&h, "Подключить", Some(Role::Button));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    assert_eq!(app.state.subscriptions.len(), 1);
    assert_eq!(saved(&dir).subscriptions.len(), 1);
    assert!(app.pay_flash.is_some());
    for _ in 0..12 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    shot("32-pay-flash.png", &h);
}

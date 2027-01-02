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
use crate::i18n::Language;
use crate::runtime;
use crate::state::{
    BackgroundMode, ConnectionMode, ConnectionPrefs, DnsMode, Engine, Experience, Persisted,
    Server, ServerKind, Subscription, TileSize, Transport, UiPrefs,
};

const W: u32 = 1080;
const H: u32 = 740;

fn test_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/mecta-tests")
}

fn shots_dir() -> PathBuf {
    let dir = test_root().join("shots");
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
                ]
                .into(),
                favorites: Default::default(),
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
                }]
                .into(),
                favorites: Default::default(),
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
                }]
                .into(),
                favorites: Default::default(),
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
    let dir = test_root().join("mecta-test-config");
    let dir = dir.join(format!(
        "{}-{}",
        std::process::id(),
        getrandom::u64().unwrap()
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.json"),
        serde_json::to_string_pretty(state).unwrap(),
    )
    .unwrap();
    *crate::state::TEST_CONFIG_DIR.lock().unwrap() = Some(dir.clone());
    dir
}

fn saved(app: &Mecta, dir: &Path) -> Persisted {
    app.writer.wait_for_writes();
    read_config(dir)
}

fn read_config(dir: &Path) -> Persisted {
    let text = fs::read_to_string(dir.join("config.json")).expect("config.json was written");
    serde_json::from_str(&text).expect("config.json is valid")
}

fn shot(name: &str, h: &Headless) {
    let (w, hgt) = (
        h.ctx.screen.width().round() as u32,
        h.ctx.screen.height().round() as u32,
    );
    save_png(name, w, hgt, &h.pixels());
}

fn find<'a>(h: &'a Headless, label: &str, role: Option<Role>) -> &'a Node {
    let nodes = h.ctx.access_nodes();
    nodes
        .iter()
        .rev()
        .find(|n| n.label == label && role.is_none_or(|r| n.role == r))
        .unwrap_or_else(|| {
            let all: Vec<String> = nodes
                .iter()
                .map(|n| format!("{:?}:{}", n.role, n.label))
                .collect();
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
        vec2(
            pad.min.x + pad.width() * 0.82,
            pad.min.y + pad.height() * 0.24,
        ),
    );

    let bar = find(h, "Оттенок", Some(Role::Slider)).rect;
    click(
        h,
        app,
        vec2(
            bar.min.x + 8.0 + (bar.width() - 16.0) * 0.72,
            bar.center().y,
        ),
    );
    h.settle(app, 1.0);
}

fn photo_fixture() -> PathBuf {
    let dir = test_root().join("mecta-test-photos");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sunset.png");
    // A small synthetic horizon: warm top fading into cool water.
    let img = image::RgbaImage::from_fn(480, 270, |x, y| {
        let fx = x as f32 / 479.0;
        let fy = y as f32 / 269.0;
        let sun = (-((fx - 0.62).powi(2) * 60.0 + (fy - 0.38).powi(2) * 90.0)).exp();
        let horizon = 0.55;
        let (mut r, mut g, mut b) = if fy < horizon {
            (
                255.0 * (0.96 - 0.25 * fy) + 40.0 * sun,
                150.0 - 55.0 * fy + 90.0 * sun,
                95.0 + 90.0 * fy,
            )
        } else {
            (
                36.0 + 60.0 * (fy - horizon),
                80.0 + 85.0 * (fy - horizon),
                140.0 + 70.0 * (fy - horizon),
            )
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
    click_label(&mut h, &mut app, "Градиент", Some(Role::Tab));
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
    let photo = photo_fixture();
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
    h.step(
        &mut app,
        1.0 / 60.0,
        &[Event::PointerMoved(vec2(320.0, 260.0))],
    );
    h.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -2000.0))]);
    h.settle(&mut app, 2.0);
    shot("15-compact-settings-bottom.png", &h);
}

#[test]
#[ignore = "renders with a GPU"]
fn subscription_blocks_resize_on_long_press() {
    let mut state = sample();
    state.prefs.home.cards = true;
    let (mut app, mut h, dir) = start(&state);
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
    assert_eq!(
        app.state.active,
        Some(1),
        "holding must not activate the block"
    );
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
    assert_eq!(
        app.resize_id,
        Some(1),
        "releasing keeps the size control open"
    );
    assert_eq!(app.state.active, Some(1), "a long press is not a click");
    shot("23-block-resize.png", &h);

    // Pick a wide block: the size is applied and saved.
    click_label(&mut h, &mut app, "Широкий блок", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.resize_id, None);
    assert_eq!(app.state.subscriptions[0].size, TileSize::Wide);
    assert_eq!(saved(&app, &dir).subscriptions[0].size, TileSize::Wide);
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
    assert_eq!(saved(&app, &dir).subscriptions[0].size, TileSize::Large);
    h.step(
        &mut app,
        1.0 / 60.0,
        &[Event::PointerMoved(vec2(540.0, 400.0))],
    );
    h.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -400.0))]);
    h.settle(&mut app, 2.0);
    shot("25-home-large.png", &h);
}

#[test]
#[ignore = "renders with a GPU"]
fn about_shows_logo_and_shakes_name() {
    let (mut app, mut h, _dir) = start(&sample());
    assert!(app.brand.logo.is_some(), "logo.png must be uploaded");
    assert!(
        app.brand.hwid.is_none(),
        "defer installation details until About opens"
    );
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "О приложении", Some(Role::Tab));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Логотип Mecta", Some(Role::Button)));
    assert!(has_label(
        &h,
        &format!("v{}   ·   Fushiguro megumi", crate::state::VERSION),
        Some(Role::Label)
    ));
    assert!(!has_label(&h, "Баннер проекта", None));
    click_label(&mut h, &mut app, "Логотип Mecta", Some(Role::Button));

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
    assert_eq!(saved(&app, &dir).prefs.background, BackgroundMode::Solid);

    click_label(&mut h, &mut app, "Бордо", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.solid_color, 0x3B0712);
    assert_eq!(saved(&app, &dir).prefs.solid_color, 0x3B0712);

    // A custom solid color from the picker popup.
    pick_color(&mut h, &mut app, "Цвет фона");
    assert!(has_label(&h, "Насыщенность и яркость", Some(Role::Slider)));
    press_escape(&mut h, &mut app);
    assert!(!has_label(&h, "Насыщенность и яркость", Some(Role::Slider)));
    assert_ne!(app.state.prefs.solid_color, 0x3B0712);
    assert_eq!(
        saved(&app, &dir).prefs.solid_color,
        app.state.prefs.solid_color
    );

    // Gradient presets.
    click_label(&mut h, &mut app, "Градиент", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Gradient);
    click_label(&mut h, &mut app, "Океан", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(
        (app.state.prefs.gradient_from, app.state.prefs.gradient_to),
        (0x041C2C, 0x0E7490)
    );
    let disk = saved(&app, &dir);
    assert_eq!(
        (disk.prefs.gradient_from, disk.prefs.gradient_to),
        (0x041C2C, 0x0E7490)
    );

    // Custom gradient end color and hue.
    let before = app.state.prefs.gradient_to;
    pick_color(&mut h, &mut app, "Конечный цвет градиента");
    press_escape(&mut h, &mut app);
    assert_ne!(app.state.prefs.gradient_to, before);
    assert_eq!(
        saved(&app, &dir).prefs.gradient_to,
        app.state.prefs.gradient_to
    );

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

    // An invalid file is refused and leaves the original background in place.
    app.file_dropped(&mut h.ctx, &bad);
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.background, BackgroundMode::Solid);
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
    let disk = saved(&app, &dir);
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
    assert!(
        second.photo.is_some(),
        "stored photo must be uploaded on startup"
    );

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
    assert_eq!(app.state.prefs.background, BackgroundMode::Solid);
    assert!(app.state.prefs.background_photo.is_empty());
    assert!(app.photo.is_none());
    assert_eq!(saved(&app, &dir).prefs.background, BackgroundMode::Solid);
    assert!(saved(&app, &dir).prefs.background_photo.is_empty());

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
    assert!(
        has_label(&h, "Сбросить Mecta?", Some(Role::Heading))
            || has_label(&h, "Сбросить Mecta?", None)
    );
    click_label(&mut h, &mut app, "Сбросить", Some(Role::Button));
    park(&mut h, &mut app);

    assert_eq!(app.state.prefs, UiPrefs::default());
    assert!(app.state.subscriptions.is_empty());
    assert!(app.photo.is_none());
    let disk = saved(&app, &dir);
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
    let fixture_dir = test_root().join("mecta-test-subs");
    let fixture_dir = fixture_dir.join(getrandom::u64().unwrap().to_string());
    fs::create_dir_all(&fixture_dir).unwrap();
    let fixture = fixture_dir.join("sub.txt");
    let first = [
        "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=ws&security=tls&sni=example.com&path=%2Fws#Первый",
        "trojan://demo-password@203.0.113.30:443?security=tls&sni=tr.example.org#Второй",
    ]
    .join("\n");
    fs::write(&fixture, &first).unwrap();

    let mut state = Persisted {
        subscriptions: vec![Subscription {
            id: 1,
            name: "Файл".into(),
            url: format!("file://{}", fixture.display()),
            servers: Default::default(),
            favorites: Default::default(),
            selected_server: None,
            size: TileSize::Small,
        }],
        active: Some(1),
        next_id: 2,
        connection: ConnectionPrefs {
            engine: Engine::SingBox,
            mode: ConnectionMode::Proxy,
            port: 17999,
            ..ConnectionPrefs::default()
        },
        ..Default::default()
    };
    state.prefs.home.cards = true;
    let (mut app, mut h, dir) = start(&state);

    // The empty subscription is downloaded once on startup.
    wait_until(&mut h, &mut app, "initial subscription", 600, |app| {
        !app.fetching.contains_key(&1)
    });
    assert_eq!(app.state.subscriptions[0].servers.len(), 2);
    assert_eq!(app.state.subscriptions[0].selected_server, Some(1));
    assert_eq!(saved(&app, &dir).subscriptions[0].servers.len(), 2);
    assert!(has_label(&h, "Серверов: 2", Some(Role::Label)));
    shot("16-subscription-loaded.png", &h);

    // Refresh picks up a server added to the file.
    let second = format!(
        "{first}\nvless://aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee@203.0.113.11:443?security=tls#Третий"
    );
    fs::write(&fixture, &second).unwrap();
    click_label(&mut h, &mut app, "Обновить подписку", Some(Role::Button));
    wait_until(&mut h, &mut app, "refresh", 600, |app| {
        app.state.subscriptions[0].servers.len() == 3
    });
    assert_eq!(saved(&app, &dir).subscriptions[0].servers.len(), 3);

    // A broken answer keeps the working servers and shows the error.
    fs::write(&fixture, "definitely not a subscription").unwrap();
    click_label(&mut h, &mut app, "Обновить подписку", Some(Role::Button));
    wait_until(&mut h, &mut app, "refresh error", 600, |app| {
        app.fetch_errors.contains_key(&1)
    });
    assert_eq!(app.state.subscriptions[0].servers.len(), 3);
    assert_eq!(saved(&app, &dir).subscriptions[0].servers.len(), 3);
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
    assert_eq!(saved(&app, &dir).connection.mode, ConnectionMode::Proxy);

    click_label(&mut h, &mut app, "Xray", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.connection.engine, Engine::Xray);
    assert_eq!(saved(&app, &dir).connection.engine, Engine::Xray);
    shot("18-home-connection.png", &h);

    // The picker lists every subscription's servers.
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Франкфурт", Some(Role::RadioButton)));
    assert!(has_label(&h, "Амстердам", Some(Role::RadioButton)));
    assert!(has_label(&h, "Стокгольм", Some(Role::RadioButton)));
    assert!(has_label(
        &h,
        "Обновить «Домашняя сеть»",
        Some(Role::Button)
    ));
    shot("19-server-picker.png", &h);

    click_label(&mut h, &mut app, "Амстердам", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.active, Some(1));
    assert_eq!(app.state.subscriptions[0].selected_server, Some(2));
    assert_eq!(saved(&app, &dir).subscriptions[0].selected_server, Some(2));

    // A server from another subscription also activates that subscription.
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Стокгольм", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert_eq!(app.state.active, Some(2));
    assert_eq!(app.state.subscriptions[1].selected_server, Some(1));
    assert_eq!(saved(&app, &dir).active, Some(2));

    // Escape closes the sheet without changing anything.
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Цюрих", Some(Role::RadioButton)));
    press_escape(&mut h, &mut app);
    park(&mut h, &mut app);
    assert!(!has_label(&h, "Цюрих", Some(Role::RadioButton)));

    // TUN and mixed modes are selectable without connecting.
    click_label(&mut h, &mut app, "Только TUN", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(saved(&app, &dir).connection.mode, ConnectionMode::Tun);
    click_label(&mut h, &mut app, "Смешанный", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(saved(&app, &dir).connection.mode, ConnectionMode::Mixed);
    assert!(!app.state.enabled);
}

#[test]
#[ignore = "renders with a GPU"]
fn proxy_connection_starts_switches_engine_and_stops() {
    if runtime::find_engine(Engine::SingBox).is_err() || runtime::find_engine(Engine::Xray).is_err()
    {
        eprintln!("skipping: sing-box and Xray binaries are required");
        return;
    }
    let port = free_proxy_port();
    let state = Persisted {
        subscriptions: vec![Subscription {
            id: 1,
            name: "Тест".into(),
            url: "https://example.invalid/sub".into(),
            servers: vec![proxy_test_server()].into(),
            favorites: Default::default(),
            selected_server: Some(1),
            size: TileSize::Small,
        }],
        active: Some(1),
        next_id: 2,
        connection: ConnectionPrefs {
            engine: Engine::SingBox,
            mode: ConnectionMode::Proxy,
            port,
            ..ConnectionPrefs::default()
        },
        ..Default::default()
    };
    let (mut app, mut h, dir) = start(&state);

    // Turning the switch on starts the engine and opens the mixed port.
    click_label(&mut h, &mut app, "Подключение", Some(Role::Switch));
    wait_until(&mut h, &mut app, "sing-box proxy", 900, |app| {
        app.runner.is_connected()
    });
    assert!(app.state.enabled);
    assert!(saved(&app, &dir).enabled);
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
    assert!(!saved(&app, &dir).enabled);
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

    // Pick English on the very first screen; Enter moves on to the profile
    // prompt in the chosen language.
    click_label(&mut h, &mut app, "English", Some(Role::Tab));
    assert_eq!(app.state.prefs.language, Language::English);
    assert_eq!(saved(&app, &dir).prefs.language, Language::English);
    assert!(has_label(&h, "Русский", Some(Role::Tab)));
    h.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
    h.settle(&mut app, 2.0);
    shot("28-onboarding-mode.png", &h);

    assert!(has_label(&h, "For beginners", Some(Role::RadioButton)));
    assert!(has_label(&h, "Pro", Some(Role::RadioButton)));
    assert!(has_label(&h, "Back", Some(Role::Button)));

    // Name the first profile in the text field.
    click_label(&mut h, &mut app, "Profile name", Some(Role::TextInput));
    h.step(&mut app, 0.02, &[Event::Text("Work".into())]);
    park(&mut h, &mut app);
    assert_eq!(app.onboarding_name, "Work");

    // Pro opens the connection setup: engine, mode, DNS and port.
    click_label(&mut h, &mut app, "Pro", Some(Role::RadioButton));
    assert!(has_label(&h, "sing-box", Some(Role::Tab)));
    assert!(has_label(&h, "Xray", Some(Role::Tab)));
    assert!(has_label(&h, "Mixed", Some(Role::Tab)));
    assert!(has_label(&h, "TUN only", Some(Role::Tab)));
    assert!(has_label(&h, "Custom", Some(Role::Tab)));
    assert!(has_label(&h, "Port", Some(Role::TextInput)));
    assert!(has_label(&h, "Continue", Some(Role::Button)));
    assert!(has_label(&h, "Back", Some(Role::Button)));

    click_label(&mut h, &mut app, "Xray", Some(Role::Tab));
    click_label(&mut h, &mut app, "TUN only", Some(Role::Tab));
    click_label(&mut h, &mut app, "Custom", Some(Role::Tab));
    assert_eq!(app.state.connection.dns, DnsMode::Custom);
    click_label(&mut h, &mut app, "DNS address", Some(Role::TextInput));
    h.step(&mut app, 0.02, &[Event::Text("9.9.9.9".into())]);
    park(&mut h, &mut app);
    assert_eq!(app.dns_draft.as_deref(), Some("9.9.9.9"));

    // A bad port keeps the setup step open with an inline error.
    app.port_draft = "80".into();
    click_label(&mut h, &mut app, "Continue", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(!app.state.onboarded);
    assert!(app.port_error.is_some());
    app.port_draft = "10808".into();
    park(&mut h, &mut app);

    // Continue starts the loading transition and then dissolves into the app.
    click_label(&mut h, &mut app, "Continue", Some(Role::Button));
    h.settle(&mut app, 2.5);
    assert!(app.state.onboarded);
    assert_eq!(app.state.experience, Experience::Pro);
    assert_eq!(app.state.profiles.len(), 1);
    assert_eq!(app.state.profiles[0].name, "Work");
    assert_eq!(app.state.prefs.language, Language::English);
    let connection = &app.state.connection;
    assert_eq!(connection.engine, Engine::Xray);
    assert_eq!(connection.mode, ConnectionMode::Tun);
    assert_eq!(connection.port, 10808);
    assert_eq!(connection.dns, DnsMode::Custom);
    assert_eq!(connection.dns_custom, "9.9.9.9");
    let disk = saved(&app, &dir);
    assert_eq!(disk.profiles.len(), 1);
    assert_eq!(disk.profiles[0].name, "Work");
    assert_eq!(disk.profiles[0].connection, *connection);
    assert_eq!(disk.connection, *connection);
    assert_eq!(disk.prefs.language, Language::English);
    shot("29-home-pro.png", &h);

    // A second person is added through the profile switcher sheet.
    click_label(&mut h, &mut app, "Profile: Work", Some(Role::Button));
    park(&mut h, &mut app);
    shot("30-profile-sheet.png", &h);
    click_label(&mut h, &mut app, "Create", Some(Role::Button));
    park(&mut h, &mut app);
    assert_eq!(app.state.profiles.len(), 2);
    assert_eq!(saved(&app, &dir).profiles.len(), 2);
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

    // Japanese is the tenth greeting in the rotation; hold it fully drawn.
    app.onboarding_hello_at = -(9.0 * 3.0 + 2.0);
    h.step(&mut app, 1.0 / 60.0, &[]);
    shot("33-onboarding-compact-cjk.png", &h);

    // Enter opens the compact profile prompt; catch the hand-off halfway.
    h.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
    h.step(&mut app, 0.26, &[]);
    shot("34-onboarding-transition.png", &h);
    h.settle(&mut app, 1.5);
    shot("35-onboarding-compact-mode.png", &h);
    assert!(has_label(&h, "Для новичков", Some(Role::RadioButton)));
    assert!(has_label(&h, "Для профи", Some(Role::RadioButton)));
    assert!(has_label(&h, "Назад", Some(Role::Button)));
    assert!(has_label(&h, "Название профиля", Some(Role::TextInput)));

    // Pro fits the compact setup card with every section reachable.
    click_label(&mut h, &mut app, "Для профи", Some(Role::RadioButton));
    h.settle(&mut app, 1.5);
    shot("36-onboarding-compact-setup.png", &h);
    assert!(has_label(&h, "sing-box", Some(Role::Tab)));
    assert!(has_label(&h, "Xray", Some(Role::Tab)));
    assert!(has_label(&h, "Свой", Some(Role::Tab)));
    assert!(has_label(&h, "Порт", Some(Role::TextInput)));
    assert!(has_label(&h, "Продолжить", Some(Role::Button)));
    assert!(has_label(&h, "Назад", Some(Role::Button)));

    // Going back and choosing the beginner path goes straight to loading.
    click_label(&mut h, &mut app, "Назад", Some(Role::Button));
    h.settle(&mut app, 1.5);
    click_label(&mut h, &mut app, "Для новичков", Some(Role::RadioButton));
    h.settle(&mut app, 2.5);
    assert!(app.state.onboarded);
    assert_eq!(app.state.experience, Experience::Simple);
    assert_eq!(app.state.connection, ConnectionPrefs::default());
}

#[test]
fn onboarding_finish_preserves_prefs_and_connection() {
    let connection = ConnectionPrefs {
        engine: Engine::Xray,
        mode: ConnectionMode::Tun,
        port: 20808,
        dns: DnsMode::Custom,
        dns_custom: "9.9.9.9".into(),
        ..ConnectionPrefs::default()
    };
    let mut state = Persisted {
        onboarded: false,
        experience: Experience::Pro,
        connection: connection.clone(),
        ..Persisted::default()
    };
    state.prefs.language = Language::English;
    let dir = use_config(&state);
    {
        let mut app = Mecta::new();
        app.onboarding_name = "Work".into();
        crate::onboarding::finish(&mut app);
        assert!(app.state.onboarded);
        assert_eq!(app.state.profiles.len(), 1);
        assert_eq!(app.state.profiles[0].name, "Work");
        assert_eq!(app.state.profiles[0].connection, connection);
        assert_eq!(app.state.prefs.language, Language::English);
        assert_eq!(app.onboarding_step, 0);
        assert!(app.onboarding_original.is_none());
        assert!(app.onboarding_transition.is_none());
        assert!(app.onboarding_name.is_empty());
    }
    let disk = read_config(&dir);
    assert!(disk.onboarded);
    assert_eq!(disk.experience, Experience::Pro);
    assert_eq!(disk.connection, connection);
    assert_eq!(disk.profiles.len(), 1);
    assert_eq!(disk.profiles[0].name, "Work");
    assert_eq!(disk.profiles[0].connection, connection);
    assert_eq!(disk.prefs.language, Language::English);
}

#[test]
#[ignore = "renders with a GPU"]
fn simple_quick_add_shows_notice() {
    let state = Persisted {
        onboarded: true,
        experience: Experience::Simple,
        ..Persisted::default()
    };
    let (mut app, mut h, dir) = start(&state);
    shot("31-simple-empty.png", &h);

    app.quick_link = "trojan://demo-password@203.0.113.30:443?security=tls#Test".into();
    // Click without settling so the success badge is caught mid-flight.
    let pos = center(&h, "Добавить", Some(Role::Button));
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(pos)]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    h.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    assert_eq!(app.state.subscriptions.len(), 1);
    assert!(crate::feedback::visible(&mut h.ctx));
    for _ in 0..12 {
        h.step(&mut app, 1.0 / 60.0, &[]);
    }
    shot("32-add-notice.png", &h);
    assert!(has_label(&h, "Только TUN", Some(Role::Tab)));
    assert_eq!(saved(&app, &dir).subscriptions.len(), 1);
}

/// Repeatable CPU-only draw-list measurement, with no network or disk in the frame.
#[test]
#[ignore = "release performance measurement"]
fn frame_cost() {
    let mut state = sample();
    state.subscriptions[0].servers = (1..=5000)
        .map(|i| demo_server(i, &format!("Server {i}"), "203.0.113.1"))
        .collect::<Vec<_>>()
        .into();
    state.subscriptions[0].selected_server = Some(5000);
    use_config(&state);
    let start = std::time::Instant::now();
    let mut app = Mecta::new();
    let mut ctx = Context::new();
    app.setup(&mut ctx);
    eprintln!("load + setup {:?}", start.elapsed());
    let mut time = 0.0;
    for picker in [false, true] {
        app.server_sheet_open = picker;
        let mut times = Vec::new();
        for i in 0..65 {
            time += 1.0 / 60.0;
            let now = std::time::Instant::now();
            ctx.begin_frame(vec2(W as f32, H as f32), 1.0, time, &[]);
            app.update(&mut ctx, &FrameInfo::default());
            ctx.end_frame();
            if i >= 35 {
                times.push(now.elapsed());
            }
        }
        times.sort();
        eprintln!(
            "picker={picker}, 5000 servers, p50 {:?}, p95 {:?}",
            times[15], times[28]
        );
    }
}

#[test]
#[ignore = "renders with a GPU and connects to an isolated loopback listener"]
fn server_latency_and_filter() {
    use crate::latency::Reading;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    // A real loopback VLESS inbound relays to an HTTP fixture. A plain TCP
    // connect, direct GET, or a fresh socket for each GET fails this test.
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("local test port");
    let endpoint = format!("http://{}/generate_204", listener.local_addr().unwrap());
    let mut state = sample();
    state.connection.engine = Engine::SingBox;
    let port = free_proxy_port();
    let mut local = demo_server(1, "", "127.0.0.1");
    local.transport = Transport::Tcp;
    local.tls = false;
    local.port = port;
    for sub in &mut state.subscriptions {
        for server in std::sync::Arc::make_mut(&mut sub.servers) {
            *server = Server {
                id: server.id,
                name: server.name.clone(),
                ..local.clone()
            };
        }
    }
    let bin = runtime::find_engine(Engine::SingBox).unwrap();
    let cfg = serde_json::json!({
        "inbounds":[{"type":"vless","listen":"127.0.0.1","listen_port":port,"users":[{"uuid":local.uuid}]}],
        "outbounds":[{"type":"direct"}],
        "log":{"level":"error"}
    });
    struct Fixture(std::process::Child);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut core = Fixture(
        Command::new(bin)
            .args(["run", "-c", "stdin"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    core.0
        .stdin
        .take()
        .unwrap()
        .write_all(cfg.to_string().as_bytes())
        .unwrap();
    listener.set_nonblocking(true).unwrap();
    let web = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        for _ in 0..15 {
            let socket = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(start.elapsed() < Duration::from_secs(90));
                std::thread::sleep(Duration::from_millis(2));
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(socket);
            for _ in 0..2 {
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    assert!(
                        reader.read_line(&mut request).unwrap() > 0,
                        "socket closed before both GET requests"
                    );
                }
                assert!(request.starts_with("GET /generate_204 HTTP/1.1"));
                assert!(
                    request
                        .to_ascii_lowercase()
                        .contains("connection: keep-alive")
                );
                std::thread::sleep(Duration::from_millis(16));
                reader
                    .get_mut()
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: keep-alive\r\n\r\n")
                    .unwrap();
            }
        }
    });
    let (mut app, mut h, _) = start(&state);
    app.timings.endpoint = Some(endpoint);
    click_label(
        &mut h,
        &mut app,
        "Текущий сервер · Пинг",
        Some(Role::Button),
    );
    wait_until(&mut h, &mut app, "GET on Home", 240, |a| {
        a.timings.progress().is_none()
    });
    assert!(matches!(app.timings.get((1,1)),Some(Reading::Ms(n)) if n>=15));
    assert!(!app.state.enabled);
    park(&mut h, &mut app);
    shot("44-home-ping.png", &h);
    app.timings.forget(None);
    park(&mut h, &mut app);
    for (action, count) in [
        ("Замер · Амстердам · Пинг", 1),
        ("Пинг подписки · Домашняя сеть", 2),
        ("Главная · Пинг всех", 4),
    ] {
        click_label(&mut h, &mut app, action, Some(Role::Button));
        wait_until(&mut h, &mut app, "inline GET", 360, |a| {
            a.timings.progress().is_none()
        });
        for (index, key) in [(1, 2), (1, 1), (2, 1), (3, 1)].into_iter().enumerate() {
            assert_eq!(
                matches!(app.timings.get(key),Some(Reading::Ms(n)) if n>=15),
                index < count
            );
        }
        assert_eq!(app.state.active, Some(1));
        assert_eq!(app.state.subscriptions[0].selected_server, Some(1));
    }
    park(&mut h, &mut app);
    shot("50-home-latency.png", &h);
    app.timings.forget(None);
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    for (action, count) in [
        ("Амстердам · Пинг", 1),
        ("Пинг «Домашняя сеть»", 2),
        ("Пинг всех", 4),
    ] {
        if count == 4 {
            app.state.connection.engine = Engine::Xray;
            park(&mut h, &mut app);
        }
        click_label(&mut h, &mut app, action, Some(Role::Button));
        wait_until(&mut h, &mut app, "GET", 240, |a| {
            a.timings.progress().is_none()
        });
        let keys = [(1, 2), (1, 1), (2, 1), (3, 1)];
        for (index, key) in keys.into_iter().enumerate() {
            let result = app.timings.get(key);
            eprintln!("{action} {key:?} {result:?}");
            if index < count {
                assert!(matches!(result,Some(Reading::Ms(n)) if n>=15));
            } else {
                assert_eq!(result, None);
            }
        }
    }
    web.join().unwrap();
    assert_eq!(app.state.subscriptions[0].selected_server, Some(1));
    assert!(!app.state.enabled && app.server_sheet_open);
    park(&mut h, &mut app);
    shot("36-latency.png", &h);
    drop(core);
    let value = app.timings.get((1, 2)).unwrap().label();
    click_label(
        &mut h,
        &mut app,
        &format!("Амстердам · {value}"),
        Some(Role::Button),
    );
    wait_until(&mut h, &mut app, "unavailable proxy", 1400, |a| {
        a.timings.progress().is_none()
    });
    assert!(matches!(
        app.timings.get((1, 2)),
        Some(Reading::Failed | Reading::Timeout)
    ));
    click_label(&mut h, &mut app, "Поиск серверов", None);
    h.step(&mut app, 0.02, &[Event::Text("амст".into())]);
    park(&mut h, &mut app);
    assert!(has_label(&h, "Амстердам", Some(Role::RadioButton)));
    assert!(!has_label(&h, "Франкфурт", Some(Role::RadioButton)));
    h.step(&mut app, 0.02, &[Event::Text("???".into())]);
    park(&mut h, &mut app);
    assert!(!has_label(&h, "Амстердам", Some(Role::RadioButton)));
    assert_eq!(app.state.active, Some(1));
    app.timings.forget(Some(1));
    assert!(app.timings.get((1, 2)).is_none());
}

#[test]
#[ignore = "renders with a GPU"]
fn effects_and_compact_picker() {
    let dir = use_config(&sample());
    let mut app = Mecta::new();
    let mut h = Headless::new(640, 520, 1.0).unwrap();
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    park(&mut h, &mut app);
    shot("37-compact-picker.png", &h);
    click_label(&mut h, &mut app, "А–Я", Some(Role::Tab));
    park(&mut h, &mut app);
    assert!(
        center(&h, "Амстердам", Some(Role::RadioButton)).y
            < center(&h, "Франкфурт", Some(Role::RadioButton)).y
    );
    assert_eq!(saved(&app, &dir).prefs.effects.server_order, 1);
    press_escape(&mut h, &mut app);
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Эффекты", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("38-effects.png", &h);
    click_label(&mut h, &mut app, "Сирень", Some(Role::RadioButton));
    park(&mut h, &mut app);
    assert!(!saved(&app, &dir).prefs.dark);
    assert_eq!(saved(&app, &dir).prefs.accent, 1);
    click_label(&mut h, &mut app, "Экономия", Some(Role::Tab));
    park(&mut h, &mut app);
    assert_eq!(app.state.prefs.effects.quality, 3);
    assert!(!h.ctx.theme.reduce_motion);
    assert_eq!(saved(&app, &dir).prefs.effects.quality, 3);
    h.step(
        &mut app,
        0.02,
        &[
            Event::PointerMoved(vec2(320.0, 300.0)),
            Event::Scroll(vec2(0.0, -2200.0)),
        ],
    );
    park(&mut h, &mut app);
    shot("39-effects-bottom.png", &h);
    click_label(&mut h, &mut app, "Материалы", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(has_label(&h, "Размытие", None));
    shot("41-optics.png", &h);
}

#[test]
fn effects_transfer_is_private_and_normalized() {
    let old = crate::state::parse_config(br#"{"prefs":{"dark":false}}"#).unwrap();
    assert_eq!(old.prefs.effects, Default::default());
    let mut prefs = old.prefs;
    prefs.background = BackgroundMode::Photo;
    prefs.background_photo = "/private/image.jpg".into();
    prefs.power_photo = "/private/button.jpg".into();
    prefs.effects.speed = 12.0;
    prefs.effects.compact = true;
    prefs.effects.quality = 40;
    let code = crate::appearance::export(&prefs).unwrap();
    assert!(!code.contains("/private"));
    let current = UiPrefs {
        language: crate::i18n::Language::English,
        background_photo: "local.png".into(),
        ..Default::default()
    };
    let result = crate::appearance::import(&code, &current).unwrap();
    assert_eq!(result.language, current.language);
    assert_eq!(result.background_photo, "local.png");
    assert_eq!(result.effects.speed, 1.6);
    assert_eq!(result.effects.quality, 3);
    assert!(result.effects.compact);
    assert!(
        crate::appearance::import(
            "mecta-look-v1:{\"background_photo\":\"/private\"}",
            &current
        )
        .is_none()
    );
    assert!(crate::appearance::import(&"x".repeat(8193), &current).is_none());
}

#[test]
fn config_writer_flushes_latest_snapshot() {
    let dir = test_root().join(format!("writes-{}", getrandom::u64().unwrap()));
    let mut state = sample();
    state.normalize();
    let writer = crate::jobs::Writer::new();
    for port in 15000..15100 {
        state.connection.port = port;
        writer.submit(dir.clone(), &state, None);
    }
    drop(writer);
    let data = read_config(&dir);
    assert_eq!(data.connection.port, 15099);
    assert_eq!(data.active_profile().unwrap().connection.port, 15099);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(dir.join("config.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn stopped_checks_discard_queue_and_keep_other_subscriptions() {
    let state = sample();
    let mut checks = crate::latency::Timings::default();
    for sub in &state.subscriptions {
        for i in 0..sub.servers.len() {
            checks.enqueue(sub, i);
            checks.enqueue(sub, i);
        }
    }
    assert_eq!(checks.progress(), Some((0, 4)));
    checks.forget(Some(1));
    assert!(checks.get((1, 1)).is_none());
    assert!(checks.get((2, 1)).is_some());
    checks.stop();
    assert_eq!(checks.progress(), None);
    assert!(checks.get((2, 1)).is_none());
}

#[test]
#[ignore = "renders with a GPU"]
fn refresh_one_and_all() {
    let mut state = sample();
    let dir = test_root().join(format!("updates-{}", getrandom::u64().unwrap()));
    fs::create_dir_all(&dir).unwrap();
    for sub in &mut state.subscriptions {
        let path = dir.join(format!("{}.txt", sub.id));
        fs::write(
            &path,
            format!(
                "trojan://demo-password@203.0.113.1:443?security=tls#New{}",
                sub.id
            ),
        )
        .unwrap();
        sub.url = format!("file://{}", path.display());
    }
    let (mut app, mut h, config) = start(&state);
    click_label(
        &mut h,
        &mut app,
        "Обновить подписку · Домашняя сеть",
        Some(Role::Button),
    );
    wait_until(&mut h, &mut app, "inline refresh", 120, |a| {
        a.fetching.is_empty()
    });
    assert_eq!(app.state.subscriptions[0].servers[0].name, "New1");
    assert_eq!(app.state.subscriptions[1].servers[0].name, "Стокгольм");
    click_label(&mut h, &mut app, "Текущий сервер", Some(Role::Button));
    click_label(
        &mut h,
        &mut app,
        "Обновить «Домашняя сеть»",
        Some(Role::Button),
    );
    wait_until(&mut h, &mut app, "one subscription", 90, |a| {
        a.fetching.is_empty()
    });
    assert_eq!(app.state.subscriptions[0].servers[0].name, "New1");
    assert_eq!(app.state.subscriptions[1].servers[0].name, "Стокгольм");
    fs::write(dir.join("3.txt"), "invalid").unwrap();
    click_label(&mut h, &mut app, "Обновить все", Some(Role::Button));
    wait_until(&mut h, &mut app, "all subscriptions", 90, |a| {
        a.fetching.is_empty()
    });
    park(&mut h, &mut app);
    assert_eq!(
        saved(&app, &config).subscriptions[1].servers[0].name,
        "New2"
    );
    assert!(app.fetch_errors.contains_key(&3));
    assert_eq!(app.state.subscriptions[2].servers[0].name, "Цюрих");
    assert!(app.server_sheet_open);
    press_escape(&mut h, &mut app);
    park(&mut h, &mut app);
    fs::write(
        dir.join("3.txt"),
        "trojan://demo-password@203.0.113.1:443?security=tls#Restored",
    )
    .unwrap();
    click_label(
        &mut h,
        &mut app,
        "Главная · Обновить все",
        Some(Role::Button),
    );
    wait_until(&mut h, &mut app, "inline refresh all", 120, |a| {
        a.fetching.is_empty()
    });
    assert_eq!(app.state.subscriptions[2].servers[0].name, "Restored");
    assert!(app.fetch_errors.is_empty());
}

#[test]
#[ignore = "renders with a GPU"]
fn render_metrics() {
    let mut state = sample();
    state.prefs.reduce_motion = true;
    state.prefs.dark = false;
    state.prefs.increase_contrast = true;
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut h = Headless::new(1280, 1040, 2.0).unwrap();
    app.setup(&mut h.ctx);
    park(&mut h, &mut app);
    save_png("40-hidpi.png", 1280, 1040, &h.pixels());
    eprintln!(
        "{} idle repaint={} deadline={:?}",
        h.describe(),
        h.ctx.wants_repaint(),
        h.ctx.repaint_deadline()
    );
    assert!(!h.ctx.wants_repaint());
    assert_eq!(h.ctx.screen.size(), vec2(640.0, 520.0));
    h.set_full_redraw(true);
    for quality in [1, 3] {
        app.state.prefs.effects.quality = quality;
        let mut gpu = vec![];
        let mut ui = vec![];
        let start = std::time::Instant::now();
        for i in 0..20 {
            h.step(&mut app, 0.016, &[]);
            if i >= 5 {
                if let Some(n) = h.info.last.gpu_ms {
                    gpu.push(n);
                }
                ui.push(h.info.last.ui_ms);
            }
        }
        let _ = h.pixels();
        gpu.sort_by(f32::total_cmp);
        ui.sort_by(f32::total_cmp);
        eprintln!(
            "quality={quality} 20 full frames plus readback {:?}, UI median {:.3}ms, GPU median {:?}ms",
            start.elapsed(),
            ui[7],
            gpu.get(gpu.len() / 2)
        );
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn dns_draft_and_profile_confirmation() {
    use crate::state::DnsMode;
    let (mut app, mut h, dir) = start(&sample());
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Соединение", Some(Role::Tab));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Свой", Some(Role::Tab));
    app.dns_draft = Some("broken".into());
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Применить DNS", Some(Role::Button));
    assert!(app.dns_error.is_some());
    assert_ne!(saved(&app, &dir).connection.dns, DnsMode::Custom);
    app.dns_draft = Some("1.1.1.1".into());
    click_label(&mut h, &mut app, "Применить DNS", Some(Role::Button));
    park(&mut h, &mut app);
    assert_eq!(saved(&app, &dir).connection.dns, DnsMode::Custom);
    assert!(app.dns_error.is_none());
    shot("42-connection-settings.png", &h);
    app.add_profile(&mut h.ctx, "Test");
    park(&mut h, &mut app);
    for button in ["Отмена", "Удалить"] {
        app.profile_sheet_open = true;
        park(&mut h, &mut app);
        click_label(
            &mut h,
            &mut app,
            "Удалить профиль «Мой профиль»",
            Some(Role::Button),
        );
        park(&mut h, &mut app);
        assert!(app.profile_delete.is_some());
        shot("43-confirm.png", &h);
        click_label(&mut h, &mut app, button, Some(Role::Button));
        park(&mut h, &mut app);
        assert_eq!(
            saved(&app, &dir).profiles.len(),
            if button == "Отмена" { 2 } else { 1 }
        );
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn home_workspace() {
    let (mut app, mut h, dir) = start(&sample());
    shot("45-workspace.png", &h);
    let power = find(&h, "Подключение", Some(Role::Switch)).rect;
    let engine = find(&h, "Xray", Some(Role::Tab)).rect;
    let row = find(&h, "Сервер · Амстердам", Some(Role::RadioButton)).rect;
    assert!(power.max.x < engine.min.x && engine.max.x < row.min.x);
    assert!(power.width() >= 140.);
    click_label(
        &mut h,
        &mut app,
        "Избранное · Амстердам",
        Some(Role::Button),
    );
    park(&mut h, &mut app);
    assert!(saved(&app, &dir).subscriptions[0].favorites.contains(&2));
    assert_eq!(app.state.subscriptions[0].selected_server, Some(1));
    assert!(center(&h, "Сервер · Амстердам", None).y < center(&h, "Сервер · Франкфурт", None).y);
    click_label(
        &mut h,
        &mut app,
        "Подписка · Домашняя сеть",
        Some(Role::Button),
    );
    park(&mut h, &mut app);
    assert!(!has_label(&h, "Сервер · Амстердам", None));
    click_label(
        &mut h,
        &mut app,
        "Сервер · Стокгольм",
        Some(Role::RadioButton),
    );
    park(&mut h, &mut app);
    assert_eq!(saved(&app, &dir).active, Some(2));
    click_label(&mut h, &mut app, "Настроить главную", Some(Role::Button));
    park(&mut h, &mut app);
    shot("46-customize.png", &h);
    click_label(&mut h, &mut app, "Без фона", Some(Role::RadioButton));
    click_label(&mut h, &mut app, "Прозрачная кнопка", None);
    click_label(&mut h, &mut app, "Готово", Some(Role::Button));
    park(&mut h, &mut app);
    let prefs = saved(&app, &dir).prefs;
    assert_eq!(prefs.home.style, 4);
    assert!(prefs.home.clear_lens);
    shot("47-clear.png", &h);
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Главный экран", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("48-home-settings.png", &h);
    click_label(&mut h, &mut app, "Горы", Some(Role::RadioButton));
    assert_eq!(saved(&app, &dir).prefs.home.style, 2);
    click_label(&mut h, &mut app, "Интерфейс", Some(Role::Tab));
    park(&mut h, &mut app);
    shot("49-interface.png", &h);
}

#[test]
fn favorite_remapping() {
    let mut sub = sample().subscriptions.remove(0);
    sub.favorites.insert(2);
    let mut incoming = sub.servers.as_ref().clone();
    incoming.reverse();
    incoming[0].id = 1;
    incoming[1].id = 2;
    sub.remap_favorites(&incoming);
    assert_eq!(sub.favorites.into_iter().collect::<Vec<_>>(), vec![1]);
}

#[test]
#[ignore = "renders with a GPU"]
fn separate_power_photo() {
    let mut state = sample();
    state.prefs.home.style = 3;
    state.prefs.home.power_right = true;
    state.prefs.home.sidebar_right = true;
    state.prefs.home.fold_groups = true;
    state.prefs.power_photo = photo_fixture().to_string_lossy().into_owned();
    let (mut app, mut h, dir) = start(&state);
    wait_until(&mut h, &mut app, "button artwork", 120, |a| {
        a.power_photo.image.is_some()
    });
    park(&mut h, &mut app);
    assert!(app.photo.is_none());
    assert!(has_label(&h, "Сервер · Франкфурт", None));
    assert!(!has_label(&h, "Сервер · Цюрих", None));
    assert!(
        center(&h, "Подключение", Some(Role::Switch)).x > center(&h, "Xray", Some(Role::Tab)).x
    );
    shot("51-button-photo.png", &h);
    click_label(&mut h, &mut app, "Настроить главную", Some(Role::Button));
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Убрать фото", Some(Role::Button));
    park(&mut h, &mut app);
    let prefs = saved(&app, &dir).prefs;
    assert_eq!(prefs.home.style, 4);
    assert!(prefs.power_photo.is_empty());
    assert!(app.power_photo.image.is_none());
    assert_eq!(prefs.background, BackgroundMode::Solid);
}

#[test]
#[ignore = "renders with a GPU"]
fn home_desktop_and_search() {
    let mut state = sample();
    for (sub, codes) in state
        .subscriptions
        .iter_mut()
        .zip([&["DE", "NL"][..], &["SE"], &["CH"]])
    {
        for (s, code) in std::sync::Arc::make_mut(&mut sub.servers)
            .iter_mut()
            .zip(codes)
        {
            s.name = format!("{code} {}", s.name);
        }
    }
    state.prefs.home.style = 0;
    state.subscriptions[0].favorites.insert(1);
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut h = Headless::new(1240, 780, 1.).unwrap();
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    park(&mut h, &mut app);
    wait_until(&mut h, &mut app, "aurora", 180, |a| a.aurora.is_some());
    park(&mut h, &mut app);
    shot("52-desktop.png", &h);
    click_label(
        &mut h,
        &mut app,
        "Подписка · Домашняя сеть",
        Some(Role::Button),
    );
    park(&mut h, &mut app);
    assert!(!has_label(&h, "Сервер · Амстердам", None));
    click_label(&mut h, &mut app, "Найти сервер", None);
    h.step(&mut app, 0.02, &[Event::Text("амст".into())]);
    park(&mut h, &mut app);
    assert!(has_label(&h, "Сервер · Амстердам", None));
    assert!(!has_label(&h, "Сервер · Франкфурт", None));
    click_label(&mut h, &mut app, "DNS и порт", Some(Role::Button));
    park(&mut h, &mut app);
    assert_eq!((app.tab, app.settings_section), (1, 3));
    open_home(&mut h, &mut app);
    assert!(has_label(&h, "Сервер · Амстердам", None));
}

#[test]
#[ignore = "renders with a GPU and optionally imports from a loopback listener"]
fn incy_subscription_editor() {
    use crate::links::{Scheme, encode};
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};

    let (mut app, mut h, dir) = start(&sample());
    let before = app.state.subscriptions.clone();
    click_label(&mut h, &mut app, "Добавить подписку", Some(Role::Button));
    assert!(app.sheet_open);

    // Preview the interoperability fixture only. Never submit it or change the clipboard.
    app.editor.url = "incy://crypt1/AAECAwQFBgcICQoLNyIQL3rDwRZqnyoD8pGKSLXP6o8NdSXQVSSALNbbUyIr__tWGFUexdIfKvvmDnuDGbmBvuppfNef6aKNZUwOm4c-Sg".into();
    park(&mut h, &mut app);
    for button in ["Скопировать Mecta", "Скопировать Incy"] {
        assert!(has_label(&h, button, Some(Role::Button)), "{button}");
    }
    shot("53-incy.png", &h);

    app.editor.url = "incy://crypt1/broken".into();
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Добавить", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(app.sheet_open);
    assert_eq!(app.state.subscriptions, before);
    assert!(app.fetching.is_empty());
    click_label(&mut h, &mut app, "Отмена", Some(Role::Button));
    park(&mut h, &mut app);
    assert!(!app.sheet_open);
    assert_eq!(app.state.subscriptions, before);
    assert_eq!(saved(&app, &dir).subscriptions, before);

    // Windows may use a registry proxy even without environment variables.
    if cfg!(windows) || ureq::Proxy::try_from_env().is_some() {
        return;
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/sub", listener.local_addr().unwrap());
    click_label(&mut h, &mut app, "Добавить подписку", Some(Role::Button));
    app.editor.url = encode(&url, "Loopback", Scheme::Incy).unwrap();
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Добавить", Some(Role::Button));
    assert!(!app.sheet_open);
    assert_eq!(app.state.subscriptions.len(), before.len() + 1);

    // Poll accept while advancing the GUI so the background download can start.
    let mut connection = None;
    wait_until(
        &mut h,
        &mut app,
        "local Incy request",
        300,
        |_| match listener.accept() {
            Ok((socket, _)) => {
                connection = Some(socket);
                true
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => false,
            Err(err) => panic!("loopback accept failed: {err}"),
        },
    );
    let mut socket = connection.unwrap();
    socket.set_nonblocking(false).unwrap();
    let timeout = Some(Duration::from_secs(2));
    socket.set_read_timeout(timeout).unwrap();
    socket.set_write_timeout(timeout).unwrap();
    let mut reader = BufReader::new((&socket).take(8192));
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut request).unwrap() > 0);
    }
    assert!(request.starts_with("GET /sub HTTP/"));
    let body = "trojan://demo-password@127.0.0.1:443?security=tls#LocalFixture";
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    drop(socket);
    wait_until(&mut h, &mut app, "local Incy import", 300, |a| {
        a.fetching.is_empty()
    });
    let added = app.state.subscriptions.last().unwrap();
    assert_eq!(added.servers.len(), 1);
    assert_eq!(added.servers[0].name, "LocalFixture");
    assert_eq!(saved(&app, &dir).subscriptions.last(), Some(added));
}

/// Static reference frames use the real renderer and no live configuration.
#[test]
#[ignore = "renders with a GPU"]
fn design_gallery() {
    let mut state = sample();
    state.prefs.reduce_motion = true;
    for (sub, codes) in state
        .subscriptions
        .iter_mut()
        .zip([&["DE", "NL"][..], &["SE"], &["CH"]])
    {
        for (s, code) in std::sync::Arc::make_mut(&mut sub.servers)
            .iter_mut()
            .zip(codes)
        {
            s.name = format!("{code} {}", s.name);
        }
    }
    state.subscriptions[0].favorites.insert(1);
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut h = Headless::new(1240, 780, 1.).unwrap();
    eprintln!("Renderer: {}", h.describe());
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    let mut capture = |app: &mut Mecta, name: &str| {
        for _ in 0..4 {
            h.step(app, 1. / 30., &[]);
        }
        shot(&format!("gallery-{name}.png"), &h);
    };
    capture(&mut app, "home");
    app.tab = 2;
    capture(&mut app, "support");
    app.tab = 1;
    for (index, name) in [
        (0, "settings"),
        (7, "effects"),
        (8, "customize"),
        (4, "about"),
    ] {
        app.settings_section = index;
        capture(&mut app, name);
    }
    app.tab = 0;
    app.state.subscriptions.clear();
    app.state.active = None;
    app.state.experience = Experience::Simple;
    app.pro_mode_toggle = false;
    capture(&mut app, "empty");
    app.state.onboarded = false;
    capture(&mut app, "hello");
    app.onboarding_step = 1;
    capture(&mut app, "profile");
    app.onboarding_step = 2;
    capture(&mut app, "pro");
}

/// Records UI and renderer costs for the same writing interval and viewport.
#[test]
#[ignore = "release performance measurement, renders with a GPU"]
fn greeting_frame_cost() {
    let _dir = use_config(&Persisted {
        onboarded: false,
        experience: Experience::Simple,
        ..Default::default()
    });
    let mut app = Mecta::new();
    let mut h = Headless::new(960, 640, 1.0).unwrap();
    app.setup(&mut h.ctx);
    let mut ui = Vec::new();
    let mut render = Vec::new();
    let mut gpu = Vec::new();
    for frame in 0..76 {
        let start = std::time::Instant::now();
        h.step(&mut app, 1. / 60., &[]);
        if frame >= 6 {
            render.push(start.elapsed());
            ui.push(h.info.last.ui_ms);
            if let Some(ms) = h.info.last.gpu_ms {
                gpu.push(ms);
            }
        }
    }
    ui.sort_by(f32::total_cmp);
    render.sort();
    gpu.sort_by(f32::total_cmp);
    eprintln!(
        "{} greeting: UI p50 {:.3}ms, p95 {:.3}ms, frame p50 {:?}, GPU p50 {:?}ms",
        h.describe(),
        ui[35],
        ui[66],
        render[35],
        gpu.get(gpu.len() / 2)
    );
}

#[test]
#[ignore = "renders with a GPU"]
fn procedural_glass_cache_and_diagnostics() {
    struct PaintTest {
        time: f32,
        src: &'static str,
    }
    impl App for PaintTest {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            ctx.inspect = true;
            ctx.quality = Quality::Full;
            let screen = ctx.screen;
            let mut p = ctx.background();
            p.procedural(
                screen,
                0.,
                ProceduralImage {
                    slot: 1,
                    source: self.src,
                    size: [80, 80],
                    time: self.time,
                    detail: 1.,
                    colors: [Color::BLACK, Color::WHITE],
                    motion: [0.; 4],
                },
                1.,
            );
            p.glass(&Glass::new(screen.shrink(32.), 24., Material::REGULAR));
        }
    }
    let mut scene = PaintTest {
        time: 0.1,
        src: "fn paint(uv:vec2f) -> vec3f { return vec3f(uv,U.canvas.z); }",
    };
    let mut h = Headless::new(192, 192, 1.).unwrap();
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.ctx.shader_error, None);
    assert_eq!(h.info.gpu.field_updates, 1);
    assert!(h.info.gpu.buffers >= 4 && h.info.gpu.textures >= 3);
    assert!(h.info.gpu.draw_calls > 0 && h.info.gpu.render_passes > 0);
    let initial = h.pixels();
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.info.gpu.field_updates, 0);
    assert_eq!(h.info.gpu.dirty, None);
    assert_eq!(initial, h.pixels());
    scene.time = 0.93;
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.info.gpu.field_updates, 1);
    let changed = h.pixels();
    // A changed field must also update the part visible through the glass.
    let center = (96 * 192 + 96) * 4 + 2;
    assert!(changed[center] > initial[center] + 24);
    scene.src = "fn paint(uv:vec2f) -> vec3f { return missing; }";
    h.step(&mut scene, 0.02, &[]);
    assert!(h.ctx.shader_error.is_some());
    assert_eq!(h.info.gpu.field_updates, 0);
    scene.src = "fn paint(uv:vec2f) -> vec3f { return vec3f(uv,U.canvas.z); }";
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.pixels(), changed);
}

#[test]
fn tray_cache_invalidates_for_same_length_and_in_place_renames() {
    let mut app = Mecta::with_state(sample());
    let remember = |app: &mut Mecta| {
        app.tray_lists = app
            .state
            .subscriptions
            .iter()
            .map(|s| std::sync::Arc::downgrade(&s.servers))
            .collect();
        assert!(app.tray_lists_current());
    };
    remember(&mut app);
    let list = &mut app.state.subscriptions[0].servers;
    *list = std::sync::Arc::new((**list).clone());
    assert!(!app.tray_lists_current());
    remember(&mut app);
    std::sync::Arc::make_mut(&mut app.state.subscriptions[0].servers)[0]
        .name
        .push('!');
    assert!(!app.tray_lists_current());
}

#[test]
fn first_run_and_default_scene_defer_illustrations() {
    let mut app = Mecta::with_state(Persisted::default());
    let mut ctx = Context::new();
    app.pump_art(&mut ctx);
    assert_eq!(app.art_requested, 0);
    app.state.onboarded = false;
    app.state.prefs.home.style = 2;
    app.pump_art(&mut ctx);
    assert!(app.art_rx.is_none());
}

#[test]
#[ignore = "renders with a GPU"]
fn all_wallpapers_and_preview_cache() {
    struct Collection(crate::state::UiPrefs);
    impl App for Collection {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            ctx.inspect = true;
            let screen = ctx.screen;
            region(ctx, "gallery", screen, |ui| {
                for i in 0..crate::wallpaper::COUNT {
                    self.0.wallpaper.index = i;
                    let tile = rect(240. * (i % 5) as f32, 140. * (i / 5) as f32, 240., 140.);
                    let mut field = crate::wallpaper::background(ui.ctx, &self.0);
                    field.size = [240, 140];
                    ui.painter().procedural(tile, 0., field, 1.);
                }
            });
        }
    }
    let mut scene = Collection(crate::state::UiPrefs {
        reduce_motion: true,
        ..Default::default()
    });
    let mut h = Headless::new(1200, 840, 1.).unwrap();
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.ctx.shader_error, None);
    assert_eq!(h.info.gpu.field_updates, 30);
    let initial = h.pixels();
    shot("infinity-collection.png", &h);
    h.step(&mut scene, 0.02, &[]);
    assert_eq!(h.info.gpu.field_updates, 0);
    assert_eq!(initial, h.pixels());
    let mut signatures = std::collections::HashSet::new();
    for i in 0..30 {
        let start = 140 * (i / 5) * 1200 + 240 * (i % 5);
        let sample: Vec<_> = (0..140)
            .step_by(7)
            .flat_map(|y| (0..240).step_by(8).map(move |x| 4 * (start + y * 1200 + x)))
            .map(|k| initial[k..k + 3].to_vec())
            .collect();
        assert!(signatures.insert(sample), "duplicate field {i}");
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn live_gallery_layout() {
    let mut state = sample();
    state.prefs.reduce_motion = true;
    state.prefs.background = BackgroundMode::Live;
    state.prefs.wallpaper.index = 6;
    let _dir = use_config(&state);
    for (w, h, dark) in [(1240, 780, true), (640, 520, false)] {
        let mut app = Mecta::new();
        app.state.prefs.dark = dark;
        app.tab = 1;
        app.settings_section = 1;
        let mut host = Headless::new(w, h, 1.).unwrap();
        host.ctx.set_accessibility(true);
        app.setup(&mut host.ctx);
        for _ in 0..6 {
            host.step(&mut app, 1. / 60., &[]);
        }
        assert_eq!(host.ctx.shader_error, None);
        shot(&format!("infinity-live-{w}.png"), &host);
        click_label(&mut host, &mut app, "Дюны", Some(Role::RadioButton));
        assert_eq!(app.state.prefs.wallpaper.index, 7);
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn all_scene_previews_are_isolated_and_dismissible() {
    let mut state = sample();
    state.prefs.reduce_motion = true;
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut host = Headless::new(640, 520, 1.).unwrap();
    host.ctx.set_accessibility(true);
    app.setup(&mut host.ctx);
    host.step(&mut app, 1. / 60., &[]);
    let progress = app.state.secrets;
    let mut frames = std::collections::HashSet::new();
    for i in 0..crate::surprises::COUNT {
        app.secrets.preview(&mut host.ctx, i);
        host.step(&mut app, 1. / 60., &[]);
        host.step(
            &mut app,
            1. / 60.,
            &[Event::PointerMoved(vec2(322., 248.)), Event::PointerDown],
        );
        host.step(&mut app, 1. / 60., &[Event::PointerUp]);
        assert!(has_label(&host, "Закрыть", Some(Role::Button)));
        assert!(host.ctx.shader_error.is_none());
        let pixels = host.pixels();
        match crate::surprises::label(i) {
            "Путь света" | "Light path" => shot("light-path.png", &host),
            "Ночной полёт" | "Night flight" => shot("night-flight.png", &host),
            "Капсула времени" | "Time capsule" => shot("time-capsule.png", &host),
            _ => {}
        }
        assert!(
            frames.insert(
                pixels[620 * 4 * 130..620 * 4 * 330]
                    .iter()
                    .step_by(17)
                    .copied()
                    .collect::<Vec<_>>()
            ),
            "repeated scene {i}"
        );
        host.step(&mut app, 1. / 60., &[Event::Key(Key::Escape)]);
        assert!(!app.secrets.is_open());
        assert_eq!(app.state.secrets, progress);
    }
    app.tab = 1;
    app.settings_section = 4;
    for _ in 0..3 {
        host.step(&mut app, 1. / 60., &[]);
    }
    let pos = center(&host, "Логотип Mecta", Some(Role::Button));
    host.step(
        &mut app,
        0.02,
        &[Event::PointerMoved(pos), Event::SecondaryDown],
    );
    assert_ne!(app.state.secrets, progress);
    host.step(&mut app, 0.02, &[Event::PointerDown]);
    host.step(&mut app, 1., &[Event::PointerUp]);
    host.step(&mut app, 0.02, &[]);
    assert!(app.secrets.is_open());
    click_label(&mut host, &mut app, "Закрыть", Some(Role::Button));
    assert!(!app.secrets.is_open());
}

#[test]
#[ignore = "renders with a GPU"]
fn startup_variants_and_reduced_motion() {
    let mut h = Headless::new(960, 640, 1.).unwrap();
    let _dir = use_config(&sample());
    let mut app = Mecta::new();
    app.setup(&mut h.ctx);
    let mut frames = Vec::new();
    for style in 0..3 {
        app.state.prefs.effects.launch_style = style;
        app.launch_at = Some(h.ctx.motion.time);
        for _ in 0..8 {
            h.step(&mut app, 1. / 60., &[]);
        }
        shot(&format!("infinity-launch-{style}.png"), &h);
        let pixels = h.pixels();
        assert!(!frames.contains(&pixels));
        frames.push(pixels);
        h.step(&mut app, 1. / 60., &[Event::Key(Key::Escape)]);
        assert!(app.launch_at.is_none());
    }
    app.state.prefs.reduce_motion = true;
    app.launch_at = Some(h.ctx.motion.time);
    h.step(&mut app, 1. / 60., &[]);
    assert!(app.launch_at.is_none());
}

#[test]
#[ignore = "renders with a GPU"]
fn navigation_drag_styles() {
    for (index, (dock, style, slim)) in [
        (false, 0, true),
        (false, 0, false),
        (false, 1, true),
        (false, 2, true),
        (true, 0, true),
        (true, 1, true),
        (true, 2, true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut state = sample();
        state.prefs.effects.tab_style = style;
        state.prefs.effects.mini_sidebar = slim;
        state.prefs.effects.launch = false;
        if dock {
            state.prefs.nav_layout = crate::state::NavLayout::Dock;
        }
        let _dir = use_config(&state);
        let mut app = Mecta::new();
        let mut h = Headless::new(1080, 740, 1.).unwrap();
        app.setup(&mut h.ctx);
        h.ctx.set_accessibility(true);
        for _ in 0..4 {
            h.step(&mut app, 1. / 60., &[]);
        }
        let from = center(&h, "Главная", Some(Role::Tab));
        let to = center(&h, "Настройки", Some(Role::Tab));
        h.step(
            &mut app,
            1. / 60.,
            &[Event::PointerMoved(from), Event::PointerDown],
        );
        for j in 1..=12 {
            h.step(
                &mut app,
                1. / 60.,
                &[Event::PointerMoved(from.lerp(to, j as f32 / 12.))],
            );
        }
        assert_eq!(app.tab, 0);
        shot(&format!("infinity-nav-{index}.png"), &h);
        h.step(&mut app, 1. / 60., &[Event::PointerUp]);
        assert_eq!(app.tab, 1);
        assert_eq!(h.ctx.shader_error, None);
    }
}

#[test]
#[ignore = "renders with a GPU"]
fn display_type_tracks_lens_and_accessibility() {
    struct Lettering(bool);
    impl App for Lettering {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            let style = crate::widgets::display_style(42.);
            let label = ctx.text.layout("Mecta", &style);
            let normal = ctx.text.layout("Mecta", &style.tracking(0.));
            assert!(label.size.x < normal.size.x);
            let screen = ctx.screen;
            let mut p = ctx.background();
            p.fill(screen, 0., Color::hex(0x102944));
            for x in (0..160).step_by(9) {
                p.fill(rect(x as f32, 0., 3., 72.), 0., Color::hex(0x227eac));
            }
            if self.0 {
                p.glass_text(vec2(12., 6.), &label, Color::WHITE);
            } else {
                p.text(vec2(12., 6.), &label, Color::WHITE);
            }
        }
    }
    let mut h = Headless::new(320, 144, 2.).unwrap();
    crate::widgets::load_fonts(&mut h.ctx);
    let mut render = |glass: bool, quality: Quality, reduced: bool, contrast: bool, bend: f32| {
        h.ctx.quality = quality;
        h.ctx.theme.reduce_transparency = reduced;
        h.ctx.theme.increase_contrast = contrast;
        h.ctx.theme.lens.refraction = bend;
        h.step(&mut Lettering(glass), 1. / 60., &[]);
        assert_eq!(h.ctx.shader_error, None);
        h.pixels()
    };
    let normal = render(false, Quality::Full, false, false, 20.);
    let glass = render(true, Quality::Full, false, false, 20.);
    let flat = render(true, Quality::Full, false, false, 0.);
    assert!(
        flat.as_chunks::<4>()
            .0
            .iter()
            .zip(glass.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count()
            > 100
    );
    assert_eq!(normal, render(true, Quality::Full, true, false, 20.));
    assert_eq!(normal, render(true, Quality::Full, false, true, 20.));
    assert_eq!(normal, render(true, Quality::Low, false, false, 20.));
}

#[test]
#[ignore = "renders with a GPU"]
fn liquid_labels_cover_small_wrapped_scaled_and_mono_text() {
    struct Sample;
    impl App for Sample {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            let screen = ctx.screen;
            let caption = ctx.text.layout("Подпись · 12 pt", &TextStyle::new(12.));
            let button = ctx
                .text
                .layout("Подключить", &TextStyle::new(15.).weight(Weight::Semibold));
            let paragraph = ctx.text.layout(
                "Перенос длинного текста сохраняет оптику и во второй строке",
                &TextStyle::new(14.).wrap(248.),
            );
            let mono = ctx
                .text
                .layout("192.0.2.1:8080", &TextStyle::new(13.).mono());
            let mut p = ctx.background();
            p.gradient(
                screen,
                0.,
                Color::hex(0x051428),
                Color::hex(0x275782),
                vec2(0.7, 0.3),
            );
            p.text(vec2(12., 5.), &caption, Color::WHITE);
            p.text_centered(rect(6., 28., 134., 25.), &button, Color::WHITE, 1.07);
            p.text(vec2(12., 57.), &paragraph, Color::WHITE);
            p.text(vec2(12., 112.), &mono, Color::hex(0x77edcd));
        }
    }
    let mut h = Headless::new(540, 280, 2.).unwrap();
    crate::widgets::load_fonts(&mut h.ctx);
    h.ctx.theme.glass_labels = true;
    h.ctx.theme.glass_text = false;
    h.step(&mut Sample, 0.02, &[]);
    let plain = h.pixels();
    h.ctx.theme.glass_text = true;
    h.step(&mut Sample, 0.02, &[Event::PointerMoved(vec2(51., 40.))]);
    let still = h.pixels();
    for (top, bottom) in [(5, 24), (28, 53), (57, 75), (76, 97), (112, 134)] {
        let rows = top * 2 * 540 * 4..bottom * 2 * 540 * 4;
        assert!(still[rows.clone()] != plain[rows], "unchanged row at {top}");
    }
    h.step(&mut Sample, 0.025, &[Event::PointerMoved(vec2(72., 40.))]);
    let glint = h.pixels();
    assert!(glint != still);
    h.settle(&mut Sample, 1.);
    assert!(h.pixels() == still);
    assert!(!h.ctx.wants_repaint());
    h.ctx.theme.reduce_motion = true;
    h.step(&mut Sample, 0.02, &[Event::PointerMoved(vec2(60., 40.))]);
    assert!(h.pixels() == still);
    h.ctx.theme.increase_contrast = true;
    h.step(&mut Sample, 0.02, &[]);
    assert!(h.pixels() == plain);
}

#[test]
#[ignore = "renders with a GPU"]
fn glass_text_switch_round_trip() {
    let legacy: crate::state::Effects = serde_json::from_str("{}").unwrap();
    assert!(legacy.glass_text);
    let mut state = sample();
    state.prefs.reduce_motion = true;
    let (mut app, mut h, dir) = start(&state);
    open_settings(&mut h, &mut app);
    click_label(&mut h, &mut app, "Интерфейс", None);
    shot("infinity-type-on.png", &h);
    click_label(&mut h, &mut app, "Стеклянный текст", None);
    assert!(!h.ctx.theme.glass_text);
    assert!(!saved(&app, &dir).prefs.effects.glass_text);
    shot("infinity-type-off.png", &h);
    let mut restored = Mecta::new();
    restored.setup(&mut h.ctx);
    assert!(!h.ctx.theme.glass_text);
    restored.tab = 1;
    restored.settings_section = 9;
    park(&mut h, &mut restored);
    click_label(&mut h, &mut restored, "Стеклянный текст", None);
    assert!(h.ctx.theme.glass_text);
    assert!(saved(&restored, &dir).prefs.effects.glass_text);
}

#[test]
#[ignore = "renders with a GPU"]
fn inline_art_routes_are_reachable_and_local() {
    use crate::surprises::Spot;
    use rust_glass::input::Modifiers;
    let mut state = sample();
    state.prefs.reduce_motion = true;
    state.prefs.effects.launch = false;
    let (mut app, mut h, dir) = start(&state);
    let initial = app.state.connection.clone();
    for (tab, section, spot) in [
        (0, 0, Spot::Masthead),
        (0, 0, Spot::Counter),
        (1, 0, Spot::Controls),
        (1, 0, Spot::Caption),
        (1, 4, Spot::Wordmark),
        (2, 4, Spot::Dedication),
    ] {
        app.tab = tab;
        app.settings_section = section;
        park(&mut h, &mut app);
        let (frame, bounds) = h
            .ctx
            .try_get::<(u64, Rect)>(Id::new(("art-test", spot as u8)))
            .unwrap_or_else(|| panic!("missing {spot:?}"));
        assert_eq!(frame, h.ctx.frame);
        let at = bounds.center();
        let before = app.state.secrets;
        let mut step = |time, events: &[Event]| h.step(&mut app, time, events);
        step(0.02, &[Event::PointerMoved(at)]);
        match spot {
            Spot::Controls | Spot::Dedication => step(0.02, &[Event::SecondaryDown]),
            Spot::Wordmark => {
                step(
                    0.02,
                    &[
                        Event::Modifiers(Modifiers {
                            shift: true,
                            ..Default::default()
                        }),
                        Event::PointerDown,
                    ],
                );
                step(0.02, &[Event::PointerUp]);
                step(0.02, &[Event::Modifiers(Modifiers::default())]);
            }
            Spot::Caption => {
                step(0.02, &[Event::PointerDown]);
                step(1., &[Event::PointerUp]);
            }
            _ => {
                for _ in 0..if spot == Spot::Counter { 2 } else { 3 } {
                    step(0.04, &[Event::PointerDown]);
                    step(0.04, &[Event::PointerUp]);
                }
            }
        }
        step(0.02, &[]);
        assert_ne!(before, app.state.secrets, "{spot:?}");
        assert_eq!(app.state.connection, initial);
        assert!(h.ctx.shader_error.is_none());
        assert!(!app.secrets.is_open());
        assert_eq!(saved(&app, &dir).secrets, app.state.secrets);
        press_escape(&mut h, &mut app);
    }
}

#[test]
#[ignore = "renders spring typing with a GPU"]
fn spring_search_gallery() {
    let mut state = sample();
    state.prefs.home.style = 0;
    state.prefs.reduce_motion = false;
    let _dir = use_config(&state);
    let mut app = Mecta::new();
    let mut h = Headless::new(2400, 1440, 2.).unwrap();
    h.ctx.set_accessibility(true);
    app.setup(&mut h.ctx);
    park(&mut h, &mut app);
    click_label(&mut h, &mut app, "Найти сервер", None);
    park(&mut h, &mut app);
    let field = find(&h, "Найти сервер", None).rect;
    let x = (field.min.x * 2.) as usize - 24;
    let y = (field.min.y * 2.) as usize - 24;
    let width = ((field.width() * 2.) as usize + 48).min(800);
    let height = (field.height() * 2.) as usize + 48;
    let capture = std::env::var_os("MECTA_CAPTURE_TYPING").is_some();
    let mut chars = "Амстердам".chars();
    let mut frames = Vec::new();
    for frame in 0..96 {
        let ev = if frame % 8 == 6 {
            chars.next().map(|c| Event::Text(c.to_string()))
        } else {
            None
        };
        h.step(&mut app, 1. / 60., ev.as_slice());
        if !capture && frame != 6 && frame != 10 {
            continue;
        }
        let pixels = h.pixels();
        let rows = pixels.as_chunks::<{ 2400 * 4 }>().0;
        if frame == 6 || frame == 10 {
            // Compare only the first glyph, excluding the caret and clear button.
            frames.push(
                rows[y + 36..y + 84]
                    .iter()
                    .flat_map(|row| row[(x + 96) * 4..(x + 112) * 4].iter().copied())
                    .collect::<Vec<_>>(),
            );
        }
        if capture {
            let crop: Vec<u8> = rows
                .iter()
                .skip(y)
                .take(height)
                .flat_map(|row| row[x * 4..(x + width) * 4].iter().copied())
                .collect();
            save_png(
                &format!("typing-{frame:03}.png"),
                width as u32,
                height as u32,
                &crop,
            );
        }
    }
    assert!(frames[0] != frames[1]);
    assert!(has_label(&h, "Сервер · Амстердам", None));
    assert!(!has_label(&h, "Сервер · Франкфурт", None));
    assert!(h.ctx.shader_error.is_none());
}

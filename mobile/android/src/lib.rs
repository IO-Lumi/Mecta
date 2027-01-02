//! Mobile Mecta uses the same WGSL, font atlas and springs as desktop.
mod latency;
pub mod model;
mod profiles;
mod routes;
mod settings;
mod sheet;
mod view;
use mecta_shared::{
    i18n::tr,
    motion,
    surprises::{self, Spot},
};
fn tabs() -> [&'static str; 3] {
    [
        tr("Главная", "Home"),
        tr("Серверы", "Servers"),
        tr("Настройки", "Settings"),
    ]
}
fn dock_tabs() -> [(Icon, &'static str); 3] {
    [
        (Icon::Home, tr("Главная", "Home")),
        (Icon::Layers, tr("Серверы", "Servers")),
        (Icon::Gear, tr("Настройки", "Settings")),
    ]
}
#[cfg(target_os = "android")]
mod platform;
#[path = "../../../src/updates.rs"]
mod updates;

use model::Phone;
use rust_glass::prelude::*;
use serde_json::json;

fn centered(ui: &mut Ui, label: &str, size: f32, color: Color) {
    let st = TextStyle::new(size).weight(Weight::Semibold);
    let l = ui.layout_text(label, &st);
    let r = ui.allocate(vec2(ui.available_width(), l.size.y));
    ui.painter()
        .text_centered(r, &l, color, (r.width() / l.size.x.max(1.)).min(1.));
}
impl Phone {
    fn about(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        if ui
            .add(Button::new(tr("Приветствие", "Welcome")).width(w))
            .clicked()
        {
            self.started = None;
            self.replay = true;
        }
        let release = self.release.clone();
        let busy = self.busy;
        let mut open_release = None;
        let mut check = false;
        let mut licenses = false;
        let k = motion::reveal(ui.ctx, "about-version");
        motion::with_fade(ui, k, |ui| {
            ui.translated(motion::rise(k), |ui| {
                let v = ui.strong(concat!(
                    "Mecta  ",
                    env!("CARGO_PKG_VERSION"),
                    "  ·  Fushiguro megumi"
                ));
                surprises::observe(ui, Spot::Version, v.rect);
                ui.caption("Android ARM64   ·   Rust Glass   ·   Xray");
            });
        });
        let k = motion::reveal(ui.ctx, "about-update");
        motion::with_fade(ui, k, |ui| {
            ui.translated(motion::rise(k), |ui| {
                if let Some(r) = &release {
                    if ui
                        .add(
                            Button::new(&format!("Скачать {}", r.version))
                                .prominent()
                                .width(w),
                        )
                        .clicked()
                    {
                        open_release = Some(r.url.clone());
                    }
                    ui.label("Установите APK поверх Mecta, сохранив приложение и его данные.");
                } else {
                    let clicked = ui
                        .add_enabled(!busy, |ui| {
                            ui.add(
                                Button::new(tr("Проверить обновления", "Check for updates"))
                                    .width(w),
                            )
                        })
                        .clicked();
                    if clicked {
                        check = true;
                    }
                }
            });
        });
        let k = motion::reveal(ui.ctx, "about-licenses");
        motion::with_fade(ui, k, |ui| {
            ui.translated(motion::rise(k), |ui| {
                if ui.button(tr("Лицензии", "Licenses")).clicked() {
                    licenses = true;
                }
            });
        });
        if let Some(url) = open_release {
            self.action = Some(json!({"cmd":"download","url":url}));
        }
        if check {
            self.notice.clear();
            self.busy = true;
            self.action = Some(json!({"cmd":"check","url":updates::FEED}));
        }
        if licenses {
            self.action = Some(json!({"cmd":"licenses"}));
        }
    }
}

impl App for Phone {
    fn setup(&mut self, ctx: &mut Context) {
        ctx.text
            .add_font(include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec());
        ctx.text
            .add_font(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf").to_vec());
        ctx.text.sans = "Inter".into();
        ctx.text.mono = "Inter".into();
        self.welcome_logo = image::load_from_memory(include_bytes!("../../../logo.png"))
            .ok()
            .map(|img| ctx.add_image(img.width(), img.height(), img.into_rgba8().into_raw()));
        self.photos = [None; 2];
        self.reload = true;
        ctx.theme.dark = true;
        ctx.theme.control_height = 46.;
        ctx.theme.body_size = 15.;
        ctx.theme.glass_labels = true;
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        self.view(ctx, info);
        self.dispatch_probe(ctx);
        if let Some(cmd) = &mut self.action
            && matches!(
                cmd["cmd"].as_str(),
                Some("subscription" | "import" | "importResult" | "edit" | "delete" | "reset")
            )
        {
            cmd["dark"] = json!(self.data.prefs.dark);
            cmd["accent"] = json!(ctx.theme.accent.to_hex());
            cmd["reduced"] = json!(self.data.prefs.reduce_motion);
            cmd["english"] = json!(mecta_shared::i18n::is_english());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::{headless::Headless, input::Event};
    use std::{fs, path::PathBuf};
    #[test]
    fn subscription_envelopes_use_desktop_decoder() {
        use mecta_shared::links::{self, Scheme};
        let mut phone = Phone::open(PathBuf::from("nonexistent-mecta-link-test"));
        for scheme in [Scheme::Mecta, Scheme::Incy] {
            let link =
                links::encode("https://example.org/subscription", "Provider", scheme).unwrap();
            phone.message(21, &link);
            let cmd = phone.action.take().unwrap();
            assert_eq!(cmd["cmd"], "subscription");
            assert_eq!(cmd["url"], "https://example.org/subscription");
            assert_eq!(cmd["name"], "Provider");
        }
        phone.message(21, "mecta://crypt1/broken");
        assert!(phone.action.unwrap()["error"].is_string());
    }
    fn sample() -> String {
        json!({"name":"Европа","url":"https://example.org/demo","body":"trojan://not-a-real-password@demo.example.org:443#Amsterdam\ntrojan://sample@paris.example.org:443#Paris"}).to_string()
    }
    #[test]
    fn profile_switch_waits_for_stop_and_survives_reload() {
        let dir = std::env::temp_dir().join(format!(
            "mecta-switch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let mut phone = Phone::open(dir.clone());
        phone.message(4, &sample());
        phone.data.connection.port = 17015;
        phone.status = 2;
        phone.message(24, "Work");
        assert_eq!(phone.action.take().unwrap()["cmd"], "stop");
        assert!(phone.data.current().is_some());
        phone.message(0, "");
        assert!(phone.data.current().is_none());
        let mut phone = Phone::open(dir.clone());
        assert_eq!(phone.data.profile_name, "Work");
        assert_ne!(phone.data.connection.port, 17015);
        phone.switch_profile(0);
        assert_eq!(phone.data.connection.port, 17015);
        assert_eq!(phone.data.profiles[0].name, "Европа");
        phone.message(26, "0");
        assert!(Phone::open(dir.clone()).data.inactive.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn probes_use_temporary_http_routes_and_ignore_stale_answers() {
        let mut phone = Phone::open(PathBuf::from("nonexistent-mecta-probe-test"));
        phone.data.import(&sample()).unwrap();
        let mut ctx = Context::new();
        phone.probes.one(1);
        phone.probes.one(1);
        phone.dispatch_probe(&mut ctx);
        let command = phone.action.take().unwrap();
        assert_eq!(command["cmd"], "ping");
        let input = command["config"]["inbounds"].as_array().unwrap();
        assert_eq!(input.len(), 1);
        assert_eq!(input[0]["protocol"], "http");
        assert_eq!(input[0]["listen"], "127.0.0.1");
        assert_eq!(
            command["config"]["outbounds"][0]["settings"]["address"],
            "paris.example.org"
        );
        assert_eq!(phone.probes.remaining(), 1);
        assert_eq!(phone.status, 0);
        assert_eq!(phone.data.profiles[0].selected, 0);
        phone.probes.reset();
        phone.message(22, &json!({"key":command["key"],"ms":81}).to_string());
        assert!(phone.probes.samples.is_empty());
        phone.status = 2;
        phone.probes.one(0);
        phone.dispatch_probe(&mut ctx);
        let command = phone.action.take().unwrap();
        assert_eq!(command["port"], phone.data.connection.port + 1);
        assert!(command.get("config").is_none());
        phone.message(22, &json!({"key":command["key"],"ms":31}).to_string());
        assert_eq!(phone.probes.samples[&0], Some(31));
        assert_eq!(phone.probes.remaining(), 0);
    }

    #[test]
    fn probe_batch_is_bounded_and_stoppable() {
        let mut phone = Phone::open(PathBuf::from("nonexistent-mecta-probe-test"));
        phone.data.import(&sample()).unwrap();
        let first = phone.data.current().unwrap().clone();
        phone.data.profiles[0].servers.push(first);
        let mut ctx = Context::new();
        phone.probes.all(3);
        for _ in 0..2 {
            phone.dispatch_probe(&mut ctx);
            assert_eq!(phone.action.take().unwrap()["cmd"], "ping");
        }
        phone.dispatch_probe(&mut ctx);
        assert!(phone.action.is_none());
        phone.probes.cancel();
        phone.dispatch_probe(&mut ctx);
        assert!(phone.action.is_none());
        assert_eq!(phone.probes.remaining(), 0);
    }
    #[test]
    fn upgrade_refresh_and_unreadable_data() {
        let dir = std::env::temp_dir().join(format!(
            "mecta-upgrade-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("profiles.json");
        fs::write(
            &file,
            br#"{"schema":0,"top_tabs":true,"prefs":{"nav_layout":"sidebar","dark":false},"profiles":[],"glass":false,"retained":7}"#,
        )
        .unwrap();
        let mut phone = Phone::open(dir.clone());
        assert_eq!(
            phone.data.prefs.nav_layout,
            mecta_shared::state::NavLayout::Dock
        );
        assert!(!phone.data.top_tabs);
        phone.message(4, &sample());
        assert_eq!(phone.data.profiles[0].servers.len(), 2);
        phone.data.profiles[0].selected = 1;
        phone.save();
        let mut restored = Phone::open(dir.clone());
        assert_eq!(restored.data.current().unwrap().name, "Paris");
        assert!(!restored.data.prefs.effects.glass_text);
        let mut refresh: serde_json::Value = serde_json::from_str(&sample()).unwrap();
        refresh["replace"] = 0.into();
        refresh["body"] = "trojan://sample@paris.example.org:443#Paris".into();
        restored.message(4, &refresh.to_string());
        assert_eq!(restored.data.profiles.len(), 1);
        assert_eq!(restored.data.current().unwrap().name, "Paris");
        let cfg = restored.data.tunnel().unwrap();
        assert_eq!(cfg["inbounds"][0]["protocol"], "tun");
        assert!(
            cfg["inbounds"][0]["settings"]
                .get("autoSystemRoutingTable")
                .is_none()
        );
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["retained"], 7);
        for input in ["{", "{\"schema\":9}"] {
            fs::write(&file, input).unwrap();
            let mut failed = Phone::open(dir.clone());
            assert!(failed.locked);
            failed.message(4, &sample());
            failed.save();
            assert_eq!(fs::read_to_string(&file).unwrap(), input);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn schema_three_preserves_explicit_navigation() {
        let dir = std::env::temp_dir().join(format!(
            "mecta-schema3-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("profiles.json");
        fs::write(
            &file,
            br#"{"schema":3,"top_tabs":true,"prefs":{"nav_layout":"sidebar"},"profiles":[]}"#,
        )
        .unwrap();
        let phone = Phone::open(dir.clone());
        assert_eq!(
            phone.data.prefs.nav_layout,
            mecta_shared::state::NavLayout::Sidebar
        );
        assert!(phone.data.top_tabs);
        assert_eq!(phone.data.schema, 3);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn import_reports_detailed_errors_and_clears_busy() {
        let mut store = model::Store::default();
        for (body, expected) in [
            ("<!doctype html><html>login</html>", "HTML"),
            ("{\"outbounds\":[", "Некорректный JSON"),
            ("{\"foo\":1}", "outbounds"),
            ("hello world", "не найдено поддерживаемых серверов"),
            ("", "Пустой ответ подписки"),
        ] {
            let payload = json!({"name": "Test", "url": "", "body": body}).to_string();
            let err = store.import(&payload).unwrap_err();
            assert!(err.contains(expected), "expected {expected:?} in {err:?}");
        }
        assert!(store.profiles.is_empty());
        let dir = std::env::temp_dir().join(format!(
            "mecta-notice-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut phone = Phone::open(dir);
        phone.busy = true;
        phone.notice.clear();
        phone.message(20, "  Сервер вернул ошибку HTTP 404.  ");
        assert!(!phone.busy);
        assert_eq!(phone.notice, "Сервер вернул ошибку HTTP 404.");
    }
    #[test]
    #[ignore = "requires Vulkan"]
    fn phone_gallery() {
        let mut app = Phone::open(PathBuf::from("nonexistent-mecta-test-dir"));
        let mut h = Headless::new(780, 1688, 2.).unwrap();
        h.ctx.set_accessibility(true);
        app.setup(&mut h.ctx);
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/phone-shots");
        fs::create_dir_all(&folder).unwrap();
        for (i, name) in [
            "first",
            "home",
            "servers",
            "settings",
            "appearance",
            "wallpaper",
            "glass",
            "layout",
            "connection",
            "quality",
            "dev",
            "about",
        ]
        .iter()
        .enumerate()
        {
            if i == 1 {
                app.data.import(&sample()).unwrap();
                app.data.profiles[0].servers[0].name = "NL Amsterdam".into();
                app.data.profiles[0].servers[1].name = "FR Paris".into();
            }
            app.tab = i.saturating_sub(1).min(2);
            app.section = i.saturating_sub(3);
            for _ in 0..if i == 0 { 32 } else { 20 } {
                h.step(&mut app, if i == 0 { 1. / 24. } else { 1. / 60. }, &[]);
            }
            assert!(h.ctx.shader_error.is_none());
            let mut png = png::Encoder::new(
                fs::File::create(folder.join(format!("{name}.png"))).unwrap(),
                780,
                1688,
            );
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(&h.pixels())
                .unwrap();
        }
        app.tab = 0;
        app.section = 0;
        for _ in 0..16 {
            h.step(&mut app, 1. / 60., &[]);
        }
        let power = h
            .ctx
            .access_nodes()
            .iter()
            .find(|node| node.label == "Подключить")
            .unwrap()
            .rect
            .center();
        h.step(
            &mut app,
            1. / 60.,
            &[Event::PointerMoved(power), Event::PointerDown],
        );
        h.step(&mut app, 1. / 60., &[Event::PointerCancel]);
        assert!(app.action.is_none());
        h.step(
            &mut app,
            1. / 60.,
            &[Event::PointerMoved(power), Event::PointerDown],
        );
        h.step(&mut app, 1. / 60., &[Event::PointerUp]);
        assert_eq!(app.action.take().unwrap()["cmd"], "start");
        app.status = 2;
        for _ in 0..4 {
            h.step(&mut app, 1. / 60., &[]);
        }
        h.step(
            &mut app,
            1. / 60.,
            &[Event::PointerMoved(power), Event::PointerDown],
        );
        h.step(&mut app, 1. / 60., &[Event::PointerUp]);
        assert_eq!(app.action.take().unwrap()["cmd"], "stop");
        app.message(0, "");
        app.data.prefs.system_theme = false;
        app.data.prefs.dark = false;
        app.data.prefs.reduce_motion = true;
        app.data.profiles[0].servers[0].name = "NL Amsterdam · West · 001 · Premium".into();
        let mut compact = Headless::new(640, 1280, 2.).unwrap();
        compact.ctx.set_accessibility(true);
        app.setup(&mut compact.ctx);
        for (tab, name) in [(0, "compact"), (1, "compact-servers")] {
            app.tab = tab;
            for _ in 0..8 {
                compact.step(&mut app, 1. / 60., &[]);
            }
            assert!(compact.ctx.shader_error.is_none());
            let hit = compact
                .ctx
                .access_nodes()
                .iter()
                .find(|node| node.label == "Пинг")
                .unwrap()
                .rect;
            assert!(hit.width() >= 44. && hit.height() >= 44. && hit.max.x <= 320.);
            let mut png = png::Encoder::new(
                fs::File::create(folder.join(format!("{name}.png"))).unwrap(),
                640,
                1280,
            );
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(&compact.pixels())
                .unwrap();
            compact.step(
                &mut app,
                1. / 60.,
                &[Event::PointerMoved(hit.center()), Event::PointerDown],
            );
            compact.step(&mut app, 1. / 60., &[Event::PointerUp]);
            let action = app.action.take().unwrap();
            assert_eq!(action["cmd"], "ping");
            app.message(22, &json!({"key":action["key"],"ms":45}).to_string());
        }
    }
}

use mecta_shared::{
    appearance,
    state::{BackgroundMode, DnsMode, NavLayout, UiPrefs},
    surprises::{EasterEggEngine, Progress},
};
use mecta_shared::{
    config,
    state::{ConnectionMode, ConnectionPrefs, Engine, Server, ServerKind},
    subscription::parse_subscription_body,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub url: String,
    pub servers: Vec<Server>,
    #[serde(default)]
    pub favorites: std::collections::BTreeSet<usize>,
    #[serde(default)]
    pub selected: usize,
}

// Preserve the existing active subscription fields for upgrades. Only inactive
// desktop-style profiles need their own snapshot.
#[derive(Serialize, Deserialize)]
pub struct SavedProfile {
    pub name: String,
    pub subscriptions: Vec<Profile>,
    pub active: usize,
    pub connection: ConnectionPrefs,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub profile_name: String,
    pub inactive: Vec<SavedProfile>,
    pub greeted: bool,
    pub schema: u32,
    pub profiles: Vec<Profile>,
    pub active: usize,
    pub prefs: UiPrefs,
    pub connection: ConnectionPrefs,
    pub secrets: Progress,
    pub top_tabs: bool,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            schema: 3,
            profile_name: "Мой профиль".into(),
            inactive: vec![],
            greeted: false,
            profiles: vec![],
            active: 0,
            prefs: UiPrefs {
                background: BackgroundMode::Live,
                nav_layout: NavLayout::Dock,
                ..Default::default()
            },
            top_tabs: false,
            connection: ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Tun,
                ..Default::default()
            },
            secrets: Progress::default(),
            extra: Default::default(),
        }
    }
}

impl Store {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let file = dir.join("profiles.json");
        let bytes = match fs::read(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            other => other?,
        };
        let mut data: Self = serde_json::from_slice(&bytes)?;
        if data.schema > 3 || data.profiles.iter().any(|p| p.servers.is_empty()) {
            return Err(io::Error::other("unsupported data"));
        }
        if let Some(v) = data.extra.remove("glass").and_then(|v| v.as_bool()) {
            data.prefs.effects.glass_text = v;
        }
        if let Some(v) = data.extra.remove("reduced").and_then(|v| v.as_bool()) {
            data.prefs.reduce_motion = v;
        }
        if data.schema < 3 {
            // Older mobile builds deserialized the shared desktop defaults,
            // which put navigation in a sidebar or top tabs. Move them to the
            // bottom dock once; choices made afterwards are preserved.
            data.prefs.nav_layout = NavLayout::Dock;
            data.top_tabs = false;
        }
        data.schema = 3;
        if !data.profiles.is_empty() {
            data.greeted = true;
        }
        for saved in &mut data.inactive {
            saved.connection.engine = Engine::Xray;
            saved.active = saved
                .active
                .min(saved.subscriptions.len().saturating_sub(1));
            for sub in &mut saved.subscriptions {
                if sub.servers.is_empty() {
                    return Err(io::Error::other("empty subscription"));
                }
                sub.selected = sub.selected.min(sub.servers.len() - 1);
            }
        }
        data.prefs.wallpaper.normalize();
        data.prefs.effects.normalize();
        data.prefs.home.normalize();
        data.connection.engine = Engine::Xray;
        data.active = data.active.min(data.profiles.len().saturating_sub(1));
        for p in &mut data.profiles {
            p.selected = p.selected.min(p.servers.len() - 1);
        }
        Ok(data)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let file = dir.join("profiles.json");
        let tmp = dir.join("profiles.new");
        let mut writer = io::BufWriter::new(fs::File::create(&tmp)?);
        serde_json::to_writer(&mut writer, self)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        fs::rename(tmp, file)?;
        fs::File::open(dir)?.sync_all()
    }

    pub fn current(&self) -> Option<&Server> {
        let p = self.profiles.get(self.active)?;
        p.servers.get(p.selected)
    }

    fn activate(&mut self, i: usize) {
        let Some(next) = self.inactive.get_mut(i) else {
            return;
        };
        std::mem::swap(&mut self.profile_name, &mut next.name);
        std::mem::swap(&mut self.profiles, &mut next.subscriptions);
        std::mem::swap(&mut self.active, &mut next.active);
        std::mem::swap(&mut self.connection, &mut next.connection);
    }

    pub fn import(&mut self, payload: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Input {
            name: String,
            url: String,
            body: String,
            replace: Option<usize>,
        }
        let Input {
            name,
            url,
            body,
            replace,
        } = serde_json::from_str(payload).map_err(|_| "Ошибка импорта")?;
        let trimmed = body.trim_start_matches('\u{feff}').trim();
        let head: String = trimmed.chars().take(64).collect();
        let lower = head.to_ascii_lowercase();
        if lower.starts_with("<!doctype html")
            || lower.starts_with("<html")
            || lower.starts_with("<?xml")
        {
            return Err(
                "Сервер вернул HTML-страницу вместо подписки. Проверьте ссылку и при необходимости войдите в аккаунт провайдера."
                    .into(),
            );
        }
        let mut servers = parse_subscription_body(&body).map_err(|err| {
            if err.trim().is_empty() {
                "Формат подписки не распознан".to_owned()
            } else {
                err
            }
        })?;
        servers.retain(|s| s.is_valid() && s.kind != ServerKind::Hysteria2);
        if servers.is_empty() {
            return Err("Нет совместимых с Xray серверов".into());
        }
        let mut p = Profile {
            name,
            url,
            servers,
            selected: 0,
            favorites: Default::default(),
        };
        if let Some(i) = replace {
            let old = self
                .profiles
                .get_mut(i)
                .filter(|old| old.url == p.url)
                .ok_or("Профиль изменён")?;
            p.selected = p
                .servers
                .iter()
                .position(|s| s.same_target(&old.servers[old.selected]))
                .unwrap_or(0);
            for i in &old.favorites {
                if let Some(s) = old.servers.get(*i)
                    && let Some(j) = p.servers.iter().position(|v| v.same_target(s))
                {
                    p.favorites.insert(j);
                }
            }
            *old = p;
        } else {
            self.active = self.profiles.len();
            self.profiles.push(p);
        }
        Ok(())
    }

    pub fn tunnel(&self) -> Result<serde_json::Value, String> {
        let mut prefs = self.connection.clone();
        prefs.split = Default::default();
        if prefs.mode == ConnectionMode::Tun {
            prefs.mode = ConnectionMode::Mixed;
        }
        let mut cfg = config::generate_config(self.current().ok_or("Выберите сервер")?, &prefs)?;
        // Android's VpnService owns addresses, routes and the lifetime of the fd.
        if prefs.mode.uses_tun() {
            cfg["inbounds"][0]["settings"] =
                serde_json::json!({"name":"mecta0","mtu":config::TUN_MTU});
        }
        cfg["log"] = serde_json::json!({"loglevel":"none"});
        Ok(cfg)
    }
}

pub struct Phone {
    pub data: Store,
    pub dir: PathBuf,
    pub locked: bool,
    pub tab: usize,
    pub last_tab: usize,
    pub last_section: usize,
    pub status: i32,
    pub notice: String,
    pub action: Option<serde_json::Value>,
    pub release: Option<crate::updates::Release>,
    pub busy: bool,
    pub section: usize,
    pub dev: bool,
    pub preview: usize,
    pub dirty: bool,
    pub system_dark: bool,
    pub started: Option<f64>,
    pub connected: Option<f64>,
    pub eggs: EasterEggEngine,
    pub photos: [Option<(rust_glass::ImageId, f32)>; 2],
    pub reload: bool,
    pub wire: bool,
    pub greeting: Option<mecta_shared::hello_paths::Lettering>,
    pub gesture_scene: bool,
    pub order: Vec<usize>,
    pub ordering: Option<(usize, usize, usize, bool)>,
    pub probes: crate::latency::Probes,
    pub profile_menu: bool,
    pub sheet: crate::sheet::Sheet,
    pub picker: bool,
    pub replay: bool,
    pub switch_after_stop: Option<usize>,
    pub welcome_logo: Option<rust_glass::ImageId>,
    pub word_index: usize,
}
impl Phone {
    pub fn open(dir: PathBuf) -> Self {
        let data = Store::load(&dir);
        let locked = data.is_err();
        let data = data.unwrap_or_default();
        let tab = data.prefs.home.start_tab;
        let section = data.prefs.home.start_section;
        Self {
            probes: Default::default(),
            profile_menu: false,
            picker: false,
            replay: false,
            switch_after_stop: None,
            welcome_logo: None,
            word_index: usize::MAX,
            sheet: Default::default(),
            data,
            dir,
            locked,
            tab,
            last_tab: tab,
            last_section: section,
            status: 0,
            notice: String::new(),
            action: None,
            release: None,
            busy: false,
            section,
            dev: false,
            preview: 0,
            dirty: false,
            system_dark: true,
            started: None,
            connected: None,
            eggs: Default::default(),
            photos: [None; 2],
            reload: true,
            wire: false,
            greeting: None,
            gesture_scene: false,
            order: vec![],
            ordering: None,
        }
    }
    pub fn save(&mut self) {
        if !self.locked && self.data.save(&self.dir).is_err() {
            self.notice = "Не удалось сохранить изменения".into();
        }
    }
    fn import_error(&mut self, error: String) {
        self.action = Some(serde_json::json!({"cmd":"importResult","error":error}));
        self.notice = error;
    }
    pub fn switch_profile(&mut self, i: usize) {
        if self.busy || self.locked || i >= self.data.inactive.len() {
            return;
        }
        self.picker = false;
        if matches!(self.status, 1 | 2) {
            self.switch_after_stop = Some(i);
            self.action = Some(serde_json::json!({"cmd":"stop"}));
            return;
        }
        self.data.activate(i);
        self.ordering = None;
        self.profile_menu = false;
        self.tab = 0;
        self.probes.reset();
        self.notice.clear();
        self.save();
    }
    pub fn message(&mut self, code: i32, text: &str) {
        match code {
            24 | 25 if !self.locked && !self.busy => {
                let name: String = text.trim().chars().take(64).collect();
                if name.is_empty() {
                    return;
                }
                if code == 24 {
                    let index = self.data.inactive.len();
                    self.data.inactive.push(SavedProfile {
                        name,
                        subscriptions: vec![],
                        active: 0,
                        connection: Store::default().connection,
                    });
                    self.save();
                    self.switch_profile(index);
                } else {
                    self.data.profile_name = name;
                    self.save();
                }
            }
            26 if !self.locked && !self.busy => {
                if let Ok(i) = text.parse::<usize>()
                    && i < self.data.inactive.len()
                    && self.switch_after_stop.is_none()
                {
                    self.data.inactive.remove(i);
                    self.save();
                }
            }
            23 => self.sheet.layout(text),
            22 => self.probes.answer(text),
            21 => {
                if self.locked || self.busy || matches!(self.status, 1 | 2) {
                    self.notice = mecta_shared::i18n::tr(
                        "Завершите текущее действие перед импортом",
                        "Finish the current operation before importing",
                    )
                    .into();
                    return;
                }
                self.action = Some(match mecta_shared::links::decode(text) {
                    Ok(Some(link)) => {
                        serde_json::json!({"cmd":"subscription","url":link.url,"name":link.name})
                    }
                    result => {
                        let error = result.err().unwrap_or("Неподдерживаемая ссылка");
                        serde_json::json!({"cmd":"importResult","error":error,"link":true})
                    }
                });
            }
            10 => self.system_dark = text == "dark",
            11 if !self.locked => {
                self.data.prefs.background = BackgroundMode::Photo;
                self.reload = true;
                self.save();
            }
            12 if !self.locked => {
                self.data.prefs.power_photo = "power.png".into();
                self.reload = true;
                self.save();
            }
            13 if !self.locked => {
                if let Some(prefs) = appearance::import(text, &self.data.prefs) {
                    self.data.prefs = prefs;
                    self.reload = true;
                    self.save();
                } else {
                    self.notice = "Неверный код оформления".into();
                }
            }
            14 if !self.locked => {
                if text.parse::<std::net::IpAddr>().is_ok() {
                    self.data.connection.dns_custom = text.into();
                    self.data.connection.dns = DnsMode::Custom;
                    self.save();
                } else {
                    self.notice = "Некорректный IP".into();
                }
            }
            15 if !self.locked => {
                if let Ok(port) = text.parse::<u16>()
                    && (1024..65535).contains(&port)
                {
                    self.data.connection.port = port;
                    self.save();
                } else {
                    self.notice = "Допустимые порты 1024–65534".into();
                }
            }
            16 if !self.locked => {
                if !text.is_empty()
                    && text != "io.lumi.mecta"
                    && text
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
                    && self.data.connection.split.add(text)
                {
                    self.save();
                } else {
                    self.notice = "Проверьте имя пакета".into();
                }
            }
            17 if !self.locked => {
                if let Some(p) = self.data.profiles.get_mut(self.data.active)
                    && !text.trim().is_empty()
                {
                    p.name = text.trim().to_owned();
                    self.save();
                }
            }
            18 if !self.locked => {
                self.data.prefs = Store::default().prefs;
                self.data.top_tabs = false;
                self.reload = true;
                self.save();
            }
            19 => self.notice = "Действие недоступно".into(),
            0..=3 => {
                if code == 3 {
                    self.switch_after_stop = None;
                }
                if code != 2 {
                    self.connected = None;
                }
                self.status = code;
                if code == 0
                    && let Some(i) = self.switch_after_stop.take()
                {
                    self.switch_profile(i);
                }
                self.notice = if code == 3 {
                    let detail = text.trim();
                    if detail.is_empty() {
                        "Не удалось запустить VPN".into()
                    } else {
                        format!("Не удалось запустить VPN: {detail}")
                    }
                } else {
                    String::new()
                };
            }
            4 if !self.locked => {
                self.busy = false;
                match self.data.import(text) {
                    Ok(()) => {
                        self.data.greeted = true;
                        self.ordering = None;
                        self.probes.reset();
                        self.profile_menu = false;
                        self.notice.clear();
                        self.action = Some(serde_json::json!({"cmd":"importResult"}));
                        self.save();
                        self.tab = 1;
                    }
                    Err(e) => self.import_error(e),
                }
            }
            5 => {
                self.busy = false;
                self.notice = "Не удалось загрузить данные".into();
            }
            20 => {
                self.busy = false;
                let text = text.trim();
                self.import_error(if text.is_empty() {
                    "Не удалось загрузить подписку".into()
                } else {
                    text.to_owned()
                });
            }
            6 => {
                self.busy = false;
                match crate::updates::latest(
                    text,
                    env!("CARGO_PKG_VERSION"),
                    "Mecta-Android-arm64.apk",
                ) {
                    Ok(r) => {
                        self.release = r;
                        if self.release.is_none() {
                            self.notice = "Новых сборок нет".into();
                        }
                    }
                    Err(_) => self.notice = "Ошибка проверки версии".into(),
                }
            }
            7 => self.busy = false,
            8 => {
                self.busy = true;
                self.notice.clear();
            }
            9 if !self.locked && self.status != 1 && self.status != 2 => {
                if let Ok(i) = text.parse::<usize>()
                    && i < self.data.profiles.len()
                {
                    self.ordering = None;
                    self.probes.reset();
                    self.profile_menu = false;
                    self.data.profiles.remove(i);
                    self.data.active = self
                        .data
                        .active
                        .saturating_sub(usize::from(i < self.data.active))
                        .min(self.data.profiles.len().saturating_sub(1));
                    self.save();
                }
            }
            _ => {}
        }
    }
}

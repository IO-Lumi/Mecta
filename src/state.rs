//! Persistent app state: subscriptions, the active profile and UI preferences.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::appearance::ACCENTS;
use crate::i18n::{self, Language, tr};

/// Application name shown in the title bar and settings.
pub const APP_NAME: &str = "Mecta";
/// Crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How many colors the user's own palette can hold.
pub const MAX_PALETTE: usize = 8;
/// Default local proxy port.
pub const DEFAULT_PORT: u16 = 7890;

/// Proxy protocol spoken by a server.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ServerKind {
    /// VLESS.
    #[default]
    Vless,
    /// VMess.
    Vmess,
    /// Trojan.
    Trojan,
    /// Shadowsocks.
    Shadowsocks,
    /// Hysteria2.
    Hysteria2,
}

impl ServerKind {
    /// Short uppercase name shown in lists.
    pub fn label(self) -> &'static str {
        match self {
            ServerKind::Vless => "VLESS",
            ServerKind::Vmess => "VMess",
            ServerKind::Trojan => "Trojan",
            ServerKind::Shadowsocks => "Shadowsocks",
            ServerKind::Hysteria2 => "Hysteria2",
        }
    }
}

/// Transport used between the client and a server.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// Plain TCP.
    #[default]
    Tcp,
    /// WebSocket.
    Ws,
    /// gRPC.
    Grpc,
    /// HTTP/2.
    Http,
    /// HTTPUpgrade.
    HttpUpgrade,
    /// XHTTP (formerly SplitHTTP), the transport that replaced HTTP/2 in Xray.
    Xhttp,
}

/// One proxy server parsed from a subscription.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Server {
    /// Identifier unique inside its subscription.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Proxy protocol.
    pub kind: ServerKind,
    /// Host name or IP address.
    pub host: String,
    /// Port.
    pub port: u16,
    /// VLESS/VMess user id.
    pub uuid: String,
    /// Trojan, Shadowsocks or Hysteria2 password.
    pub password: String,
    /// Shadowsocks cipher.
    pub method: String,
    /// VMess alter id.
    pub alter_id: u16,
    /// VMess cipher.
    pub security: String,
    /// VLESS flow, such as `xtls-rprx-vision`.
    pub flow: String,
    /// Transport.
    pub transport: Transport,
    /// WebSocket / HTTP path.
    pub path: String,
    /// Host header for WebSocket / HTTP transports.
    pub host_header: String,
    /// gRPC service name.
    pub service_name: String,
    /// TLS enabled.
    pub tls: bool,
    /// SNI / server name for TLS.
    pub sni: String,
    /// ALPN list separated by commas.
    pub alpn: String,
    /// uTLS fingerprint, such as `chrome` or `firefox`.
    pub fingerprint: String,
    /// Skip TLS certificate verification.
    pub insecure: bool,
    /// VLESS Reality enabled.
    pub reality: bool,
    /// Reality public key.
    pub public_key: String,
    /// Reality short id.
    pub short_id: String,
    /// Hysteria2 obfuscation type, such as `salamander`.
    pub obfs: String,
    /// Hysteria2 obfuscation password.
    pub obfs_password: String,
    /// XHTTP mode (`auto`, `packet-up`, `stream-up` or `stream-one`).
    pub xhttp_mode: String,
    /// Raw XHTTP `extra` JSON taken from the share link.
    pub xhttp_extra: String,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            kind: ServerKind::Vless,
            host: String::new(),
            port: 0,
            uuid: String::new(),
            password: String::new(),
            method: String::new(),
            alter_id: 0,
            security: String::new(),
            flow: String::new(),
            transport: Transport::Tcp,
            path: String::new(),
            host_header: String::new(),
            service_name: String::new(),
            tls: false,
            sni: String::new(),
            alpn: String::new(),
            fingerprint: String::new(),
            insecure: false,
            reality: false,
            public_key: String::new(),
            short_id: String::new(),
            obfs: String::new(),
            obfs_password: String::new(),
            xhttp_mode: String::new(),
            xhttp_extra: String::new(),
        }
    }
}

impl Server {
    /// `host:port` shown in the server list.
    pub fn address(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// Keep the selection across refreshes without copying names or hosts.
    pub fn same_target(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.port == other.port
            && self.host.eq_ignore_ascii_case(&other.host)
            && self.name == other.name
    }

    /// Template entries used by providers when a plan has no real servers
    /// yet: `0.0.0.0:1` and/or an all-zero UUID.
    pub fn is_placeholder(&self) -> bool {
        let host = self
            .host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();
        let bad_host = matches!(
            host.as_str(),
            "0.0.0.0" | "::" | "0:0:0:0:0:0:0:0" | "0000:0000:0000:0000:0000:0000:0000:0000"
        );
        let bad_uuid = matches!(self.kind, ServerKind::Vless | ServerKind::Vmess)
            && !self.uuid.trim().is_empty()
            && self.uuid.chars().all(|c| c == '0' || c == '-');
        bad_host || bad_uuid
    }

    /// Checks that the fields required to connect are present.
    pub fn is_valid(&self) -> bool {
        if self.host.trim().is_empty() || self.port == 0 || self.is_placeholder() {
            return false;
        }
        match self.kind {
            ServerKind::Vless | ServerKind::Vmess => !self.uuid.trim().is_empty(),
            ServerKind::Trojan => !self.password.is_empty(),
            ServerKind::Shadowsocks => !self.method.trim().is_empty() && !self.password.is_empty(),
            ServerKind::Hysteria2 => !self.password.trim().is_empty(),
        }
    }
}

/// Proxy core that carries traffic to the selected server.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    /// sing-box.
    #[default]
    SingBox,
    /// Xray.
    Xray,
}

impl Engine {
    /// Engines in the order they appear in the segmented control.
    pub const ALL: [Engine; 2] = [Engine::SingBox, Engine::Xray];
    /// Labels for [`Engine::ALL`].
    pub const LABELS: [&'static str; 2] = ["sing-box", "Xray"];

    /// Index of this engine in [`Engine::ALL`].
    pub fn index(self) -> usize {
        match self {
            Engine::SingBox => 0,
            Engine::Xray => 1,
        }
    }

    /// Engine at `index`, falling back to sing-box.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    /// Name shown in the interface and status line.
    pub fn label(self) -> &'static str {
        match self {
            Engine::SingBox => "sing-box",
            Engine::Xray => "Xray",
        }
    }

    /// Executable name searched in `PATH` and the config folder.
    pub fn binary_name(self) -> &'static str {
        match self {
            Engine::SingBox => "sing-box",
            Engine::Xray => "xray",
        }
    }
}

/// How traffic is captured and proxied while connected.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    /// TUN interface and a local mixed proxy at the same time.
    #[default]
    Mixed,
    /// Only the TUN interface, no local proxy port.
    Tun,
    /// Only the local mixed proxy, no TUN interface.
    Proxy,
}

impl ConnectionMode {
    /// Modes in the order they appear in the segmented control.
    pub const ALL: [ConnectionMode; 3] = [
        ConnectionMode::Mixed,
        ConnectionMode::Tun,
        ConnectionMode::Proxy,
    ];

    /// Index of this mode in [`ConnectionMode::ALL`].
    pub fn index(self) -> usize {
        match self {
            ConnectionMode::Mixed => 0,
            ConnectionMode::Tun => 1,
            ConnectionMode::Proxy => 2,
        }
    }

    /// Mode at `index`, falling back to mixed.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    /// Labels for [`ConnectionMode::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 3] {
        [
            tr("Смешанный", "Mixed"),
            tr("Только TUN", "TUN only"),
            tr("Только прокси", "Proxy only"),
        ]
    }

    /// Short name shown in the interface and status line.
    pub fn label(self) -> &'static str {
        match self {
            ConnectionMode::Mixed => tr("Смешанный", "Mixed"),
            ConnectionMode::Tun => tr("Только TUN", "TUN only"),
            ConnectionMode::Proxy => tr("Только прокси", "Proxy only"),
        }
    }

    /// Whether the mode creates a TUN interface.
    pub fn uses_tun(self) -> bool {
        matches!(self, ConnectionMode::Mixed | ConnectionMode::Tun)
    }

    /// Whether the mode opens the local proxy port.
    pub fn has_proxy(self) -> bool {
        matches!(self, ConnectionMode::Mixed | ConnectionMode::Proxy)
    }
}

/// How selected applications are routed by split tunneling.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitMode {
    /// Selected applications bypass the VPN and connect directly.
    #[default]
    Bypass,
    /// Only selected applications use the VPN; everything else goes directly.
    Only,
}

impl SplitMode {
    /// Modes in the order they appear in the segmented control.
    pub const ALL: [SplitMode; 2] = [SplitMode::Bypass, SplitMode::Only];

    /// Labels for [`SplitMode::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 2] {
        [
            tr("Выбранные — напрямую", "Selected — direct"),
            tr("Только выбранные — VPN", "Only selected — VPN"),
        ]
    }

    /// Index of this mode in [`SplitMode::ALL`].
    pub fn index(self) -> usize {
        match self {
            SplitMode::Bypass => 0,
            SplitMode::Only => 1,
        }
    }

    /// Mode at `index`, falling back to bypassing the VPN for listed apps.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// One application handled by split tunneling.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SplitApp {
    /// Stable identifier for UI lists.
    pub id: u64,
    /// Executable name (`firefox`, `Telegram.exe`) or absolute path.
    pub target: String,
}

/// Per-app split tunneling preferences stored in `config.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SplitTunnel {
    /// Whether the per-app rules are applied.
    pub enabled: bool,
    /// Whether listed applications bypass the VPN or are the only ones in it.
    pub mode: SplitMode,
    /// Applications matched by process name or executable path.
    pub apps: Vec<SplitApp>,
}

impl SplitTunnel {
    /// Maximum number of applications kept in the list.
    pub const MAX_APPS: usize = 128;
    /// Maximum length of one executable name or path.
    pub const MAX_TARGET: usize = 512;

    /// Whether there is at least one usable application rule.
    pub fn is_active(&self) -> bool {
        self.enabled
            && self
                .apps
                .iter()
                .any(|app| !clean_split_target(&app.target).is_empty())
    }

    /// Adds an application target. Returns false for empty duplicates.
    pub fn add(&mut self, target: &str) -> bool {
        let target = clean_split_target(target);
        if target.is_empty()
            || target.chars().count() > Self::MAX_TARGET
            || self.apps.len() >= Self::MAX_APPS
            || self
                .apps
                .iter()
                .any(|app| app.target.eq_ignore_ascii_case(&target))
        {
            return false;
        }
        let id = self.apps.iter().map(|app| app.id).max().unwrap_or(0) + 1;
        self.apps.push(SplitApp { id, target });
        true
    }

    /// Removes the application with `id`.
    pub fn remove(&mut self, id: u64) {
        self.apps.retain(|app| app.id != id);
    }

    /// Trims entries, drops empty or duplicate rows and repairs ids.
    fn normalize(&mut self) {
        let mut apps: Vec<SplitApp> = Vec::new();
        let mut next_id = 1u64;
        for mut app in self.apps.drain(..) {
            let target = clean_split_target(&app.target);
            if target.is_empty()
                || target.chars().count() > Self::MAX_TARGET
                || apps
                    .iter()
                    .any(|old| old.target.eq_ignore_ascii_case(&target))
                || apps.len() >= Self::MAX_APPS
            {
                continue;
            }
            if app.id == 0 || apps.iter().any(|old| old.id == app.id) {
                while apps.iter().any(|old| old.id == next_id) {
                    next_id += 1;
                }
                app.id = next_id;
                next_id += 1;
            }
            app.target = target;
            apps.push(app);
        }
        self.apps = apps;
    }
}

fn clean_split_target(target: &str) -> String {
    target
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

/// How much of the app the user wants to see. Chosen during onboarding and
/// changeable later in Settings. The choice is global, while every profile
/// keeps its own subscriptions, connection and DNS preferences.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Experience {
    /// Just paste a link and connect.
    #[default]
    Simple,
    /// Full control over engine, mode, port and DNS.
    Pro,
}

impl Experience {
    /// Modes in the order they are offered during onboarding.
    pub const ALL: [Experience; 2] = [Experience::Simple, Experience::Pro];

    /// Labels for [`Experience::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 2] {
        [tr("Для новичков", "For beginners"), tr("Для профи", "Pro")]
    }
    /// One-line descriptions in the active language.
    pub fn localized_details() -> [&'static str; 2] {
        [
            tr(
                "Вставьте ссылку и подключитесь — остальное Mecta настроит сама.",
                "Paste a link and connect — Mecta sets up the rest.",
            ),
            tr(
                "Движок, режим подключения, DNS, порт и раздельный туннель.",
                "Engine, connection mode, DNS, port and split tunneling.",
            ),
        ]
    }

    /// Index of this mode in [`Experience::ALL`].
    pub fn index(self) -> usize {
        match self {
            Experience::Simple => 0,
            Experience::Pro => 1,
        }
    }

    /// Whether the advanced connection controls are shown.
    pub fn is_pro(self) -> bool {
        self == Experience::Pro
    }
}

/// Where DNS queries go while the tunnel is up.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DnsMode {
    /// Resolve through the proxy with Cloudflare DNS.
    #[default]
    Proxy,
    /// Cloudflare `1.1.1.1` through the proxy.
    Cloudflare,
    /// Google `8.8.8.8` through the proxy.
    Google,
    /// Quad9 `9.9.9.9` through the proxy.
    Quad9,
    /// A server typed by the user.
    Custom,
}

impl DnsMode {
    /// DNS choices in the order they appear in the segmented control.
    pub const ALL: [DnsMode; 5] = [
        DnsMode::Proxy,
        DnsMode::Cloudflare,
        DnsMode::Google,
        DnsMode::Quad9,
        DnsMode::Custom,
    ];

    /// Labels for [`DnsMode::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 5] {
        [
            tr("Прокси", "Proxy"),
            "Cloudflare",
            "Google",
            "Quad9",
            tr("Свой", "Custom"),
        ]
    }

    /// Index of this mode in [`DnsMode::ALL`].
    pub fn index(self) -> usize {
        match self {
            DnsMode::Proxy => 0,
            DnsMode::Cloudflare => 1,
            DnsMode::Google => 2,
            DnsMode::Quad9 => 3,
            DnsMode::Custom => 4,
        }
    }

    /// Mode at `index`, falling back to the proxied default.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    /// Built-in DNS server address, if this mode has one.
    pub fn address(self) -> Option<&'static str> {
        match self {
            DnsMode::Proxy | DnsMode::Cloudflare => Some("1.1.1.1"),
            DnsMode::Google => Some("8.8.8.8"),
            DnsMode::Quad9 => Some("9.9.9.9"),
            DnsMode::Custom => None,
        }
    }
}

/// Connection preferences stored in `config.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ConnectionPrefs {
    /// Proxy core.
    pub engine: Engine,
    /// TUN / proxy / mixed mode.
    pub mode: ConnectionMode,
    /// Local proxy port; Xray puts HTTP on `port + 1`.
    pub port: u16,
    /// DNS resolver used while the tunnel is up.
    pub dns: DnsMode,
    /// Host name or address for [`DnsMode::Custom`].
    pub dns_custom: String,
    /// Per-application split tunneling rules.
    pub split: SplitTunnel,
}

impl Default for ConnectionPrefs {
    fn default() -> Self {
        Self {
            engine: Engine::SingBox,
            mode: ConnectionMode::Proxy,
            port: DEFAULT_PORT,
            dns: DnsMode::Proxy,
            dns_custom: String::new(),
            split: SplitTunnel::default(),
        }
    }
}

impl ConnectionPrefs {
    /// DNS server address that will be written into the engine config.
    pub fn dns_server(&self) -> String {
        if let Some(address) = self.dns.address() {
            return address.to_string();
        }
        let custom = self.dns_custom.trim();
        if custom.is_empty() {
            "1.1.1.1".to_string()
        } else {
            custom.to_string()
        }
    }
}

/// Size of a subscription block in the home grid.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TileSize {
    /// One column, standard height.
    #[default]
    Small,
    /// Both columns in one row.
    Wide,
    /// Both columns, tall with a server list preview.
    Large,
}

impl TileSize {
    /// Sizes in the order they appear in the size control.
    pub const ALL: [TileSize; 3] = [TileSize::Small, TileSize::Wide, TileSize::Large];
    /// Compact labels for the size control.
    pub const LABELS: [&'static str; 3] = ["1×1", "2×1", "2×2"];

    /// Spoken names of the sizes in the active language.
    pub fn localized_names() -> [&'static str; 3] {
        [
            tr("Обычный блок", "Standard block"),
            tr("Широкий блок", "Wide block"),
            tr("Большой блок", "Large block"),
        ]
    }

    /// Index of this size in [`TileSize::ALL`].
    pub fn index(self) -> usize {
        match self {
            TileSize::Small => 0,
            TileSize::Wide => 1,
            TileSize::Large => 2,
        }
    }
}

/// A subscription profile: a display name and a URL (or configuration text).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Subscription {
    /// Stable identifier, never reused.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Link to a subscription or configuration.
    pub url: String,
    /// Servers parsed from the last successful download.
    #[serde(default)]
    pub servers: std::sync::Arc<Vec<Server>>,
    /// UI-only metadata. Changing it must never restart the running engine.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub favorites: std::collections::BTreeSet<u64>,
    /// Selected server id inside [`Subscription::servers`].
    #[serde(default)]
    pub selected_server: Option<u64>,
    /// Size of the block in the home grid. Unknown values fall back to the
    /// standard block instead of discarding the whole configuration.
    #[serde(default, deserialize_with = "deserialize_tile_size")]
    pub size: TileSize,
}

/// Reads a tile size, treating anything unfamiliar as [`TileSize::Small`].
fn deserialize_tile_size<'de, D>(deserializer: D) -> Result<TileSize, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("wide") => TileSize::Wide,
        Some("large") => TileSize::Large,
        _ => TileSize::Small,
    })
}

impl Subscription {
    pub fn remap_favorites(&mut self, incoming: &[Server]) {
        if self.favorites.is_empty() {
            return;
        }
        let key = |s: &Server| {
            (
                s.kind.label(),
                s.host.to_ascii_lowercase(),
                s.port,
                s.name.clone(),
            )
        };
        let keys: HashSet<_> = self
            .servers
            .iter()
            .filter(|s| self.favorites.contains(&s.id))
            .map(key)
            .collect();
        self.favorites = incoming
            .iter()
            .filter(|s| keys.contains(&key(s)))
            .map(|s| s.id)
            .collect();
    }

    pub fn selected_index(&self) -> Option<usize> {
        let id = self.selected_server?;
        let i = id.wrapping_sub(1) as usize;
        if self.servers.get(i).is_some_and(|s| s.id == id) {
            return Some(i);
        }
        self.servers
            .iter()
            .position(|s| s.id == id)
            .or_else(|| (!self.servers.is_empty()).then_some(0))
    }

    /// Returns the selected server, falling back to the first on a stale id.
    pub fn selected_server(&self) -> Option<&Server> {
        self.servers.get(self.selected_index()?)
    }
}

/// What fills the window behind the glass.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundMode {
    /// A smooth two-color gradient.
    Gradient,
    /// One solid color.
    #[default]
    Solid,
    /// A user-picked photo.
    Photo,
    /// A built-in animation generated by a GPU program.
    Live,
}

impl BackgroundMode {
    /// Modes in the order they appear in the segmented control.
    pub const ALL: [BackgroundMode; 4] = [
        BackgroundMode::Gradient,
        BackgroundMode::Solid,
        BackgroundMode::Photo,
        BackgroundMode::Live,
    ];

    /// Labels for [`BackgroundMode::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 4] {
        [
            tr("Градиент", "Gradient"),
            tr("Однотонный", "Solid"),
            tr("Фото", "Photo"),
            tr("Живые", "Live"),
        ]
    }

    /// Index of this mode in [`BackgroundMode::ALL`].
    pub fn index(self) -> usize {
        match self {
            BackgroundMode::Gradient => 0,
            BackgroundMode::Solid => 1,
            BackgroundMode::Photo => 2,
            BackgroundMode::Live => 3,
        }
    }

    /// Mode at `index`, falling back to the default solid color.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// Where the main navigation lives: a vertical sidebar or a bottom dock.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NavLayout {
    /// Floating vertical tabs on the left.
    #[default]
    Sidebar,
    /// Compact dock along the bottom edge.
    Dock,
}

/// Glass material preset used for the interface surfaces.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MaterialPreset {
    /// Regular controls with thicker panels.
    #[default]
    Regular,
    /// Thicker, softer glass everywhere.
    Thick,
    /// Clear glass with minimal blur.
    Clear,
    /// Lens material: sharp refraction with a dark edge and no blur.
    Lens,
}

impl MaterialPreset {
    /// Presets in the order they appear in Settings.
    pub const ALL: [MaterialPreset; 4] = [
        MaterialPreset::Regular,
        MaterialPreset::Thick,
        MaterialPreset::Clear,
        MaterialPreset::Lens,
    ];

    /// Labels for [`MaterialPreset::ALL`] in the active language.
    pub fn localized_labels() -> [&'static str; 4] {
        [
            tr("Стандарт", "Regular"),
            tr("Плотный", "Thick"),
            tr("Прозрачный", "Clear"),
            tr("Линза", "Lens"),
        ]
    }

    /// Index of this preset in [`MaterialPreset::ALL`].
    pub fn index(self) -> usize {
        match self {
            MaterialPreset::Regular => 0,
            MaterialPreset::Thick => 1,
            MaterialPreset::Clear => 2,
            MaterialPreset::Lens => 3,
        }
    }

    /// Preset at `index`, falling back to the regular one.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ambience {
    Still,
    #[default]
    Reactive,
    Continuous,
}

/// Renderer and interaction preferences kept separate from network profiles.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Effects {
    pub quality: usize,
    /// Zero follows the display.
    pub frame_limit: u16,
    pub mass: f32,
    pub launch_style: usize,
    pub tab_style: usize,
    pub glass_text: bool,
    /// Surface glass preset for buttons and panels.
    pub material: MaterialPreset,
    pub blur: f32,
    pub refraction: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub liquidity: f32,
    pub speed: f32,
    /// Relative delay between neighbouring surfaces in an entrance wave.
    pub stagger: f32,
    /// Whether background artwork rests, reacts to input or drifts continuously.
    pub ambience: Ambience,
    pub glow: f32,
    pub parallax: bool,
    pub terminal_tone: usize,
    pub radius: f32,
    pub text_size: f32,
    pub compact: bool,
    pub mini_sidebar: bool,
    pub quick_ping: bool,
    pub morph: bool,
    pub server_order: usize,
    pub launch: bool,
    pub show_details: bool,
    pub landscape: bool,
    pub atmosphere: bool,
    /// Android: use Vulkan instead of the default OpenGL ES. Disabled
    /// automatically if Vulkan fails to initialize.
    pub vulkan: bool,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            quality: 0,
            frame_limit: 0,
            mass: 1.,
            launch_style: 0,
            tab_style: 0,
            glass_text: true,
            material: MaterialPreset::Regular,
            blur: 1.0,
            refraction: 1.0,
            highlights: 0.92,
            shadows: 0.84,
            liquidity: 0.55,
            speed: 1.0,
            stagger: 1.0,
            ambience: Ambience::Reactive,
            glow: 0.85,
            parallax: true,
            terminal_tone: 0,
            radius: 24.0,
            text_size: 14.0,
            compact: true,
            mini_sidebar: true,
            quick_ping: true,
            morph: true,
            server_order: 0,
            launch: true,
            show_details: true,
            landscape: true,
            atmosphere: true,
            vulkan: false,
        }
    }
}
impl Effects {
    pub fn server_height(&self) -> f32 {
        if self.compact { 54.0 } else { 64.0 }
    }
    pub fn normalize(&mut self) {
        self.quality = self.quality.min(3);
        if !Self::LIMITS.contains(&self.frame_limit) {
            self.frame_limit = 0;
        }
        self.mass = self.mass.clamp(0.65, 1.65);
        self.launch_style = self.launch_style.min(2);
        self.tab_style = self.tab_style.min(2);
        self.server_order = self.server_order.min(2);
        for v in [
            &mut self.blur,
            &mut self.refraction,
            &mut self.shadows,
            &mut self.highlights,
        ] {
            *v = v.clamp(0.0, 1.5);
        }
        self.speed = self.speed.clamp(0.5, 1.6);
        self.stagger = self.stagger.clamp(0.0, 1.5);
        self.glow = self.glow.clamp(0.0, 1.5);
        self.terminal_tone = self.terminal_tone.min(3);
        self.liquidity = self.liquidity.clamp(0.0, 1.0);
        self.radius = self.radius.clamp(10.0, 32.0);
        self.text_size = self.text_size.clamp(13.0, 17.0);
    }
    pub const LIMITS: [u16; 8] = [0, 30, 60, 90, 120, 144, 165, 240];
    pub fn physics(&self) -> rust_glass::animation::Physics {
        use rust_glass::animation::{Physics, Tuning};
        let base = Tuning::new(0.43 / self.speed, 1.0 - self.liquidity * 0.45);
        Physics {
            mass: self.mass,
            ..Physics::from_tuning(base, 1.)
        }
    }
    pub fn spring(&self) -> rust_glass::animation::Tuning {
        self.physics().tuning()
    }
}

/// Appearance preferences stored alongside subscriptions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct UiPrefs {
    pub home: crate::customize::HomePrefs,
    pub effects: Effects,
    pub system_theme: bool,
    /// Dark appearance.
    pub dark: bool,
    /// Index into [`ACCENTS`].
    pub accent: usize,
    /// Fill buttons and controls with the accent color. When false, colored
    /// fills become neutral glass while the accent stays for text, outlines
    /// and focus rings.
    pub color_fills: bool,
    /// Glass tint, 0 is clearest, 1 is fully tinted.
    pub glass_tint: f32,
    /// Make glass nearly opaque.
    pub reduce_transparency: bool,
    /// Turn off spring motion and use immediate state changes.
    pub reduce_motion: bool,
    /// Strengthen outlines and edges.
    pub increase_contrast: bool,
    /// Which kind of background is shown.
    pub background: BackgroundMode,
    pub wallpaper: crate::wallpaper::Wallpaper,
    /// First color of the gradient, `0xRRGGBB`.
    pub gradient_from: u32,
    /// Second color of the gradient, `0xRRGGBB`.
    pub gradient_to: u32,
    /// Color of the solid background, `0xRRGGBB`.
    pub solid_color: u32,
    /// Black in the dark theme and white in the light one, ignoring `solid_color`.
    pub solid_auto: bool,
    /// Zero for configs saved before the black / white default.
    #[serde(default)]
    pub bg_rev: u8,
    /// Path to the background photo, empty when none was chosen.
    pub background_photo: String,
    pub power_photo: String,
    /// Colors the user added to their own palette, `0xRRGGBB`.
    pub palette: Vec<u32>,
    /// Palette color used as the accent, overrides `accent` while set.
    pub accent_custom: Option<u32>,
    /// Interface language.
    pub language: Language,
    /// Navigation placement: vertical tabs or a bottom dock.
    pub nav_layout: NavLayout,
}

impl UiPrefs {
    /// Color actually painted by the solid background.
    pub fn solid(&self) -> u32 {
        match (self.solid_auto, self.dark) {
            (true, true) => 0x000000,
            (true, false) => 0xFFFFFF,
            (false, _) => self.solid_color,
        }
    }
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            home: Default::default(),
            effects: Effects::default(),
            system_theme: false,
            dark: true,
            accent: 0,
            color_fills: true,
            glass_tint: 0.35,
            reduce_transparency: false,
            reduce_motion: false,
            increase_contrast: false,
            background: BackgroundMode::Solid,
            wallpaper: Default::default(),
            gradient_from: 0x0A1233,
            gradient_to: 0x5B21B6,
            solid_color: 0x0B1020,
            solid_auto: true,
            bg_rev: 1,
            background_photo: String::new(),
            power_photo: String::new(),
            palette: Vec::new(),
            accent_custom: None,
            language: Language::Russian,
            nav_layout: NavLayout::Sidebar,
        }
    }
}

/// One person's workspace: own subscriptions, active VPN, connection and DNS
/// preferences. The active profile is mirrored in the top-level [`Persisted`]
/// fields so the rest of the app keeps working with one flat state.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Profile {
    /// Stable profile identifier, never reused.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Subscriptions that belong to this profile.
    pub subscriptions: Vec<Subscription>,
    /// Currently selected subscription.
    pub active: Option<u64>,
    /// Whether the connection was switched on in this profile.
    pub enabled: bool,
    /// Next free subscription id.
    pub next_id: u64,
    /// Proxy core, mode, port and DNS preferences.
    pub connection: ConnectionPrefs,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Мой профиль".into(),
            subscriptions: Vec::new(),
            active: None,
            enabled: false,
            next_id: 1,
            connection: ConnectionPrefs::default(),
        }
    }
}

/// Everything written to `config.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Persisted {
    pub secrets: crate::surprises::Progress,
    /// Every profile on this computer. The active one is mirrored below.
    pub profiles: Vec<Profile>,
    /// Id of the profile mirrored in the top-level fields.
    pub active_profile: u64,
    /// Simple or Pro mode chosen during onboarding.
    pub experience: Experience,
    /// Whether the first-launch tour has been completed.
    pub onboarded: bool,
    /// Subscription profiles of the active profile.
    pub subscriptions: Vec<Subscription>,
    /// Currently selected subscription.
    pub active: Option<u64>,
    /// Whether the connection is switched on.
    pub enabled: bool,
    /// Next free subscription id.
    pub next_id: u64,
    /// Appearance preferences.
    pub prefs: UiPrefs,
    /// Proxy core and mode preferences.
    pub connection: ConnectionPrefs,
}

impl Default for Persisted {
    fn default() -> Self {
        // Existing configs and tests written before profiles existed keep
        // working without onboarding and with the full Pro surface.
        Self {
            profiles: Vec::new(),
            secrets: Default::default(),
            active_profile: 0,
            experience: Experience::Pro,
            onboarded: true,
            subscriptions: Vec::new(),
            active: None,
            enabled: false,
            next_id: 1,
            prefs: UiPrefs::default(),
            connection: ConnectionPrefs::default(),
        }
    }
}

impl Persisted {
    /// State for a computer where Mecta has never been opened.
    fn fresh() -> Self {
        Self {
            experience: Experience::Simple,
            onboarded: false,
            ..Self::default()
        }
    }

    /// A missing file is a first launch. A corrupt or inaccessible one must
    /// never be overwritten by default settings.
    pub fn load_checked() -> Result<Self, String> {
        match fs::read(config_path()) {
            Ok(bytes) => parse_config(&bytes).map_err(|_| {
                tr(
                    "Не удалось прочитать config.json. Проверьте формат файла.",
                    "Cannot read config.json. Check the file format.",
                )
                .to_owned()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::fresh()),
            Err(_) => Err(tr(
                "Нет доступа к config.json. Проверьте права на файл.",
                "Cannot access config.json. Check file permissions.",
            )
            .into()),
        }
    }

    #[cfg(test)]
    pub fn load() -> Self {
        Self::load_checked().unwrap()
    }

    /// Copies the flat top-level fields into the active profile entry.
    pub fn sync_active_profile(&mut self) {
        if let Some(profile) = self
            .profiles
            .iter_mut()
            .find(|p| p.id == self.active_profile)
        {
            profile.subscriptions = self.subscriptions.clone();
            profile.active = self.active;
            profile.enabled = self.enabled;
            profile.next_id = self.next_id;
            profile.connection = self.connection.clone();
        }
    }

    /// Replaces the flat top-level fields with the contents of `profile`.
    pub fn adopt_profile(&mut self, profile: &Profile) {
        self.active_profile = profile.id;
        self.subscriptions = profile.subscriptions.clone();
        self.active = profile.active;
        self.enabled = profile.enabled;
        self.next_id = profile.next_id;
        self.connection = profile.connection.clone();
    }

    /// The profile mirrored in the top-level fields.
    pub fn active_profile(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active_profile)
    }

    /// Next free profile id, at least `max + 1`.
    pub fn next_profile_id(&self) -> u64 {
        self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1
    }

    /// Fixes fields that could be out of range or point at missing profiles.
    pub fn normalize(&mut self) {
        // A state written before profiles existed becomes one profile that
        // keeps everything it had at the top level.
        if self.profiles.is_empty() {
            let id = if self.active_profile == 0 {
                1
            } else {
                self.active_profile
            };
            self.profiles.push(Profile {
                id,
                name: "Мой профиль".into(),
                subscriptions: self.subscriptions.clone(),
                active: self.active,
                enabled: self.enabled,
                next_id: self.next_id,
                connection: self.connection.clone(),
            });
            self.active_profile = id;
        }

        // Profile ids are unique and non-zero.
        let mut seen = HashSet::new();
        let mut next_pid = 1u64;
        for profile in &mut self.profiles {
            if profile.id == 0 || !seen.insert(profile.id) {
                while seen.contains(&next_pid) {
                    next_pid += 1;
                }
                profile.id = next_pid;
                seen.insert(profile.id);
            }
            if profile.name.trim().is_empty() {
                profile.name = if i18n::is_english() {
                    format!("Profile {}", profile.id)
                } else {
                    format!("Профиль {}", profile.id)
                };
            } else {
                profile.name = profile.name.trim().to_string();
            }
        }

        // An unknown active profile falls back to the first one; in that case
        // its stored data becomes the top-level workspace.
        if !seen.contains(&self.active_profile) {
            let first = self.profiles[0].clone();
            self.adopt_profile(&first);
        }

        normalize_connection(&mut self.connection);
        normalize_workspace(
            &mut self.subscriptions,
            &mut self.active,
            &mut self.enabled,
            &mut self.next_id,
        );
        self.normalize_prefs();

        // The top-level fields are canonical for the active profile.
        // Every other profile gets repaired from its own stored fields.
        for profile in &mut self.profiles {
            if profile.id == self.active_profile {
                continue;
            }
            normalize_connection(&mut profile.connection);
            normalize_workspace(
                &mut profile.subscriptions,
                &mut profile.active,
                &mut profile.enabled,
                &mut profile.next_id,
            );
        }
        // The workspace the user is looking at already has `enabled`
        // validated against its active server.
        self.sync_active_profile();
    }

    /// Clamps visual preferences into their valid ranges.
    pub(crate) fn normalize_prefs(&mut self) {
        self.prefs.effects.normalize();
        self.prefs.wallpaper.normalize();
        self.prefs.home.normalize();
        if !self.prefs.glass_tint.is_finite() {
            self.prefs.glass_tint = UiPrefs::default().glass_tint;
        }
        self.prefs.glass_tint = self.prefs.glass_tint.clamp(0.0, 1.0);
        self.prefs.accent = self.prefs.accent.min(ACCENTS.len() - 1);
        self.prefs.gradient_from &= 0x00FF_FFFF;
        self.prefs.gradient_to &= 0x00FF_FFFF;
        self.prefs.solid_color &= 0x00FF_FFFF;
        if self.prefs.bg_rev == 0 {
            // Move people off the old violet default, keep what they chose.
            let old_default = self.prefs.background == BackgroundMode::Gradient
                && (self.prefs.gradient_from, self.prefs.gradient_to) == (0x0A1233, 0x5B21B6);
            if old_default {
                self.prefs.background = BackgroundMode::Solid;
            }
            self.prefs.solid_auto = self.prefs.solid_color == 0x0B1020;
            self.prefs.bg_rev = 1;
        }
        self.prefs.background_photo = self.prefs.background_photo.trim().to_string();
        // Mask palette colors, drop duplicates and keep the order the user
        // added them in, up to the palette capacity.
        let mut palette: Vec<u32> = Vec::new();
        for color in self.prefs.palette.drain(..) {
            let color = color & 0x00FF_FFFF;
            if !palette.contains(&color) && palette.len() < MAX_PALETTE {
                palette.push(color);
            }
        }
        let custom = self.prefs.accent_custom.map(|c| c & 0x00FF_FFFF);
        if let Some(color) = custom {
            if palette.contains(&color) {
                self.prefs.accent_custom = Some(color);
            } else if palette.len() < MAX_PALETTE {
                palette.push(color);
                self.prefs.accent_custom = Some(color);
            } else {
                self.prefs.accent_custom = None;
            }
        }
        self.prefs.palette = palette;
    }

    /// Returns the selected subscription, if any.
    pub fn active_subscription(&self) -> Option<&Subscription> {
        let id = self.active?;
        self.subscriptions.iter().find(|s| s.id == id)
    }
}

/// Validates proxy port and DNS preferences.
fn normalize_connection(connection: &mut ConnectionPrefs) {
    let port = connection.port;
    if !(1024..=65534).contains(&port) {
        connection.port = DEFAULT_PORT;
    }
    connection.dns_custom = connection.dns_custom.trim().to_string();
    if connection.dns_custom.chars().count() > 253 {
        connection.dns_custom = connection.dns_custom.chars().take(253).collect();
    }
    connection.split.normalize();
}

/// Repairs a profile's subscriptions, active selection and enabled flag.
fn normalize_workspace(
    subscriptions: &mut [Subscription],
    active: &mut Option<u64>,
    enabled: &mut bool,
    next_id: &mut u64,
) {
    // Deduplicate subscription ids and server ids, and make sure the
    // selected server exists.
    let mut seen_subs = HashSet::new();
    let mut next_sub = 1u64;
    for sub in subscriptions.iter_mut() {
        if sub.id == 0 || !seen_subs.insert(sub.id) {
            while seen_subs.contains(&next_sub) {
                next_sub += 1;
            }
            sub.id = next_sub;
            seen_subs.insert(sub.id);
        }
        let mut seen = HashSet::new();
        let mut next_server = 1u64;
        for server in std::sync::Arc::make_mut(&mut sub.servers) {
            if server.id == 0 || !seen.insert(server.id) {
                while seen.contains(&next_server) {
                    next_server += 1;
                }
                server.id = next_server;
                seen.insert(server.id);
            }
        }
        sub.favorites.retain(|id| seen.contains(id));
        let valid = sub.selected_server.is_some_and(|id| seen.contains(&id));
        if !valid {
            sub.selected_server = sub.servers.first().map(|s| s.id);
        }
        sub.url = sub.url.trim().to_string();
    }
    if subscriptions.is_empty() {
        *active = None;
        *enabled = false;
    } else {
        let max_id = subscriptions.iter().map(|s| s.id).max().unwrap_or(0);
        if *next_id <= max_id {
            *next_id = max_id + 1;
        }
        if *next_id == 0 {
            *next_id = 1;
        }
        let active_ok = active.is_some_and(|id| subscriptions.iter().any(|s| s.id == id));
        if !active_ok {
            *active = Some(subscriptions[0].id);
        }
    }
    if *next_id == 0 {
        *next_id = 1;
    }
    // Without a server on the active subscription there is nothing to connect.
    let can_connect = active
        .and_then(|id| subscriptions.iter().find(|s| s.id == id))
        .and_then(|s| s.selected_server())
        .is_some();
    if !can_connect {
        *enabled = false;
    }
}

/// Writes `state` over `dir/config.json` through a temporary file.
pub fn save_to_dir(dir: &std::path::Path, state: &Persisted) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("config.json");
    use std::io::Write;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| std::io::Error::other(e.to_string()))?;
    let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!("config.json.tmp-{suffix}"));
    let data = serde_json::to_vec_pretty(state).map_err(std::io::Error::other)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let result = (|| {
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    Ok(())
}

/// Parses `config.json` from raw bytes. A UTF-8 byte order mark, which
/// Windows editors like Notepad add, is ignored.
pub fn parse_config(bytes: &[u8]) -> Result<Persisted, String> {
    let text = std::str::from_utf8(bytes).map_err(|err| err.to_string())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut state: Persisted = serde_json::from_str(text).map_err(|err| err.to_string())?;
    state.normalize();
    Ok(state)
}

#[cfg(test)]
pub static TEST_CONFIG_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Folder where `config.json` lives.
///
/// `MECTA_CONFIG_DIR` overrides the platform default, which is useful for
/// portable installs and tests. On Windows this is `%APPDATA%\Mecta`, on macOS
/// `~/Library/Application Support/Mecta`, and elsewhere
/// `$XDG_CONFIG_HOME/mecta` or `~/.config/mecta`.
pub fn config_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_CONFIG_DIR.lock().unwrap().clone() {
        return dir;
    }
    if let Ok(dir) = env::var("MECTA_CONFIG_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(target_os = "windows")]
    {
        return windows_config_dir(&|key| env::var(key).ok());
    }
    #[cfg(not(target_os = "windows"))]
    {
        non_windows_config_dir()
    }
}

#[cfg(not(target_os = "windows"))]
fn non_windows_config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = env::var("HOME") {
            let home = home.trim();
            if !home.is_empty() {
                return PathBuf::from(home).join("Library/Application Support/Mecta");
            }
        }
    }
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        let xdg = xdg.trim();
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("mecta");
        }
    }
    if let Ok(home) = env::var("HOME") {
        let home = home.trim();
        if !home.is_empty() {
            return PathBuf::from(home).join(".config/mecta");
        }
    }
    PathBuf::from(".mecta")
}

/// Where Windows keeps Mecta's configuration. `APPDATA` is the roaming
/// profile folder; `USERPROFILE` and `LOCALAPPDATA` are fallbacks for shells
/// that do not pass `APPDATA` through.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_config_dir(env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let var = |key: &str| {
        env(key)
            .map(|value| value.trim().trim_matches('"').to_string())
            .filter(|value| !value.is_empty())
    };
    if let Some(appdata) = var("APPDATA") {
        return PathBuf::from(appdata).join("Mecta");
    }
    if let Some(profile) = var("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("Mecta");
    }
    if let Some(local) = var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Mecta");
    }
    PathBuf::from(".mecta")
}

/// Full path to `config.json`.
pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// Derives a readable name for a subscription whose name was left empty.
pub fn derive_name(url: &str, index: u64) -> String {
    let rest = if let Some((scheme, rest)) = url.split_once("://") {
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            rest
        } else {
            return if i18n::is_english() {
                format!("Subscription {index}")
            } else {
                format!("Подписка {index}")
            };
        }
    } else {
        return if i18n::is_english() {
            format!("Subscription {index}")
        } else {
            format!("Подписка {index}")
        };
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .trim();
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.is_empty() {
        return if i18n::is_english() {
            format!("Subscription {index}")
        } else {
            format!("Подписка {index}")
        };
    }
    if host.chars().count() > 32 {
        let short: String = host.chars().take(31).collect();
        format!("{short}…")
    } else {
        host.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_sizes_round_trip_and_fall_back() {
        let mut state = Persisted::default();
        state.subscriptions.push(Subscription {
            id: 1,
            name: "A".into(),
            url: "https://a".into(),
            servers: Default::default(),
            favorites: Default::default(),
            selected_server: None,
            size: TileSize::Wide,
        });
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("\"size\":\"wide\""));
        assert_eq!(
            parse_config(json.as_bytes()).unwrap().subscriptions[0].size,
            TileSize::Wide
        );

        // Older files without a size get the standard block.
        let missing = json.replace(",\"size\":\"wide\"", "");
        assert!(!missing.contains("\"size\""));
        assert_eq!(
            parse_config(missing.as_bytes()).unwrap().subscriptions[0].size,
            TileSize::Small
        );

        // An unknown size in a newer file does not discard the configuration.
        let unknown = json.replace("\"wide\"", "\"huge\"");
        let parsed = parse_config(unknown.as_bytes()).unwrap();
        assert_eq!(parsed.subscriptions.len(), 1);
        assert_eq!(parsed.subscriptions[0].size, TileSize::Small);
    }

    #[test]
    fn derives_names_from_links() {
        assert_eq!(
            derive_name("https://sub.example.com/api/v1/subscribe?token=1", 4),
            "sub.example.com"
        );
        assert_eq!(derive_name("https://www.example.org/", 2), "example.org");
        assert_eq!(derive_name("ss://very-secret-config", 7), "Подписка 7");
        assert_eq!(derive_name("  some raw config  ", 3), "Подписка 3");
    }

    #[test]
    fn normalize_repairs_state() {
        let mut state = Persisted {
            subscriptions: vec![Subscription {
                id: 5,
                name: "A".into(),
                url: "https://a".into(),
                servers: Default::default(),
                favorites: Default::default(),
                selected_server: None,
                size: TileSize::Small,
            }],
            active: Some(99),
            enabled: true,
            next_id: 0,
            prefs: UiPrefs {
                accent: 100,
                glass_tint: 4.0,
                ..UiPrefs::default()
            },
            connection: ConnectionPrefs::default(),
            ..Persisted::default()
        };
        state.normalize();
        assert_eq!(state.active, Some(5));
        assert_eq!(state.next_id, 6);
        assert_eq!(state.prefs.accent, ACCENTS.len() - 1);
        assert_eq!(state.prefs.glass_tint, 1.0);
        // Server ids are unique per subscription, not across subscriptions.
        let mut multi = Persisted {
            enabled: true,
            subscriptions: vec![
                Subscription {
                    id: 1,
                    name: "One".into(),
                    url: "https://one".into(),
                    servers: vec![
                        Server {
                            id: 1,
                            name: "a".into(),
                            host: "203.0.113.1".into(),
                            port: 443,
                            uuid: "u".into(),
                            ..Default::default()
                        },
                        Server {
                            id: 1,
                            name: "b".into(),
                            host: "203.0.113.2".into(),
                            port: 443,
                            uuid: "u".into(),
                            ..Default::default()
                        },
                    ]
                    .into(),
                    favorites: Default::default(),
                    selected_server: Some(1),
                    size: TileSize::Small,
                },
                Subscription {
                    id: 2,
                    name: "Two".into(),
                    url: "https://two".into(),
                    servers: vec![Server {
                        id: 1,
                        name: "c".into(),
                        host: "203.0.113.3".into(),
                        port: 443,
                        uuid: "u".into(),
                        ..Default::default()
                    }]
                    .into(),
                    favorites: Default::default(),
                    selected_server: Some(1),
                    size: TileSize::Small,
                },
            ],
            ..Default::default()
        };
        multi.normalize();
        let first = &multi.subscriptions[0];
        assert_ne!(first.servers[0].id, first.servers[1].id);
        assert!(
            first
                .servers
                .iter()
                .any(|s| Some(s.id) == first.selected_server)
        );
        let second = &multi.subscriptions[1];
        assert_eq!(second.servers[0].id, 1);
        assert_eq!(second.selected_server, Some(1));
        assert!(multi.enabled, "a server is available so enabled stays set");

        let mut empty = Persisted {
            enabled: true,
            active: Some(1),
            ..Persisted::default()
        };
        empty.normalize();
        assert!(!empty.enabled);
        assert_eq!(empty.active, None);

        // Connection settings fall back to safe defaults.
        let mut bad_port = Persisted::default();
        bad_port.connection.port = 80;
        bad_port.connection.mode = ConnectionMode::Tun;
        bad_port.normalize();
        assert_eq!(bad_port.connection.port, DEFAULT_PORT);
        assert_eq!(bad_port.connection.mode, ConnectionMode::Tun);

        let mut bg = Persisted::default();
        bg.prefs.gradient_from = 0xAB12_3456;
        bg.prefs.solid_color = 0xFF12_3456;
        bg.prefs.background_photo = "  /tmp/a.png ".into();
        bg.normalize();
        assert_eq!(bg.prefs.gradient_from, 0x0012_3456);
        assert_eq!(bg.prefs.solid_color, 0x0012_3456);
        assert_eq!(bg.prefs.background_photo, "/tmp/a.png");
        assert_eq!(BackgroundMode::from_index(2), BackgroundMode::Photo);
        assert_eq!(BackgroundMode::from_index(9), BackgroundMode::Solid);
    }

    #[test]
    fn split_tunnel_state_normalizes_and_round_trips() {
        assert_eq!(SplitMode::from_index(0), SplitMode::Bypass);
        assert_eq!(SplitMode::from_index(1), SplitMode::Only);
        assert_eq!(SplitMode::from_index(9), SplitMode::Bypass);
        assert_eq!(SplitMode::Only.index(), 1);

        let mut split = SplitTunnel {
            enabled: true,
            mode: SplitMode::Only,
            apps: vec![
                SplitApp {
                    id: 0,
                    target: "  \"firefox\" ".into(),
                },
                SplitApp {
                    id: 1,
                    target: "FIREFOX".into(),
                },
                SplitApp {
                    id: 1,
                    target: "   ".into(),
                },
                SplitApp {
                    id: 4,
                    target: "C:\\Apps\\game.exe".into(),
                },
            ],
        };
        split.normalize();
        assert_eq!(split.apps.len(), 2);
        assert_eq!(split.apps[0].target, "firefox");
        assert_ne!(split.apps[0].id, 0);
        assert_ne!(split.apps[0].id, split.apps[1].id);
        assert_eq!(split.apps[1].target, "C:\\Apps\\game.exe");
        assert!(split.is_active());
        split.enabled = false;
        assert!(!split.is_active());
        split.enabled = true;

        assert!(split.add("Telegram.exe"));
        assert!(!split.add("telegram.exe"));
        assert!(!split.add("  "));
        let id = split.apps.last().unwrap().id;
        split.remove(id);
        assert!(!split.apps.iter().any(|app| app.id == id));

        let mut full = SplitTunnel {
            enabled: true,
            ..SplitTunnel::default()
        };
        for i in 0..SplitTunnel::MAX_APPS {
            assert!(full.add(&format!("app{i}")));
        }
        assert!(!full.add("overflow"));

        let state = Persisted {
            connection: ConnectionPrefs {
                mode: ConnectionMode::Mixed,
                split: SplitTunnel {
                    enabled: true,
                    mode: SplitMode::Only,
                    apps: vec![SplitApp {
                        id: 3,
                        target: "firefox".into(),
                    }],
                },
                ..ConnectionPrefs::default()
            },
            ..Persisted::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("\"mode\":\"only\""));
        let back: Persisted = serde_json::from_str(&json).unwrap();
        assert_eq!(back.connection.split, state.connection.split);
        let old: Persisted = serde_json::from_str(r#"{"connection":{"mode":"tun"}}"#).unwrap();
        assert_eq!(old.connection.split, SplitTunnel::default());
        assert_eq!(old.connection.mode, ConnectionMode::Tun);
    }

    #[test]
    fn connection_prefs_round_trip_and_old_configs_load() {
        let state = Persisted {
            connection: ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Proxy,
                port: 12345,
                ..ConnectionPrefs::default()
            },
            ..Default::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: Persisted = serde_json::from_str(&json).unwrap();
        assert_eq!(back.connection, state.connection);
        // Configs written before the connection fields existed still load.
        let old: Persisted =
            serde_json::from_str(r#"{"subscriptions":[],"enabled":true}"#).unwrap();
        assert_eq!(old.connection, ConnectionPrefs::default());
        assert_eq!(Engine::from_index(1), Engine::Xray);
        assert_eq!(Engine::from_index(9), Engine::SingBox);
        assert_eq!(ConnectionMode::from_index(1), ConnectionMode::Tun);
        assert_eq!(ConnectionMode::from_index(9), ConnectionMode::Mixed);
    }

    #[test]
    fn language_preference_round_trips_and_defaults_to_russian() {
        let mut prefs = UiPrefs::default();
        assert_eq!(prefs.language, Language::Russian);
        prefs.language = Language::English;
        let json = serde_json::to_string(&prefs).unwrap();
        assert!(json.contains("\"language\":\"english\""));
        let back: UiPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back.language, Language::English);
        let old: UiPrefs = serde_json::from_str(r#"{"dark":false,"accent":2}"#).unwrap();
        assert_eq!(old.language, Language::Russian);
        assert_eq!(Language::from_index(1), Language::English);
        assert_eq!(Language::from_index(9), Language::Russian);
    }

    #[test]
    fn nav_layout_round_trips_and_defaults_to_vertical_tabs() {
        let mut prefs = UiPrefs::default();
        assert_eq!(prefs.nav_layout, NavLayout::Sidebar);
        prefs.nav_layout = NavLayout::Dock;
        let json = serde_json::to_string(&prefs).unwrap();
        assert!(json.contains("\"nav_layout\":\"dock\""));
        let back: UiPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back.nav_layout, NavLayout::Dock);
        let old: UiPrefs = serde_json::from_str(r#"{"dark":false,"accent":2}"#).unwrap();
        assert_eq!(old.nav_layout, NavLayout::Sidebar);
    }

    #[test]
    fn color_fills_and_material_default_for_old_configs() {
        let old: UiPrefs = serde_json::from_str(r#"{"dark":false,"accent":2}"#).unwrap();
        assert!(old.color_fills);
        assert_eq!(old.effects.material, MaterialPreset::Regular);

        let mut prefs = UiPrefs {
            color_fills: false,
            ..Default::default()
        };
        prefs.effects.material = MaterialPreset::Lens;
        let json = serde_json::to_string(&prefs).unwrap();
        let back: UiPrefs = serde_json::from_str(&json).unwrap();
        assert!(!back.color_fills);
        assert_eq!(back.effects.material, MaterialPreset::Lens);
        assert_eq!(MaterialPreset::from_index(3), MaterialPreset::Lens);
        assert_eq!(MaterialPreset::from_index(9), MaterialPreset::Regular);
    }

    #[test]
    fn background_prefs_round_trip_and_default() {
        let prefs = UiPrefs {
            background: BackgroundMode::Solid,
            solid_color: 0x123456,
            ..Default::default()
        };
        let json = serde_json::to_string(&prefs).unwrap();
        let back: UiPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, prefs);
        // Older configs without background fields still load.
        let old: UiPrefs = serde_json::from_str(r#"{"dark":false,"accent":2}"#).unwrap();
        assert_eq!(old.background, BackgroundMode::Solid);
        assert_eq!(old.solid_color, UiPrefs::default().solid_color);
    }
}

#[cfg(test)]
mod background_migration_tests {
    use super::*;

    #[test]
    fn old_violet_default_becomes_black_or_white() {
        let old = r#"{"prefs":{"background":"gradient","gradient_from":660019,"gradient_to":5972406,"solid_color":725024}}"#;
        let mut state: Persisted = serde_json::from_str(old).unwrap();
        state.normalize();
        assert_eq!(state.prefs.background, BackgroundMode::Solid);
        assert_eq!(state.prefs.solid(), 0x000000);
        state.prefs.dark = false;
        assert_eq!(state.prefs.solid(), 0xFFFFFF);
    }
}

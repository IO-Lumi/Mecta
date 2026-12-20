//! Persistent app state: subscriptions, the active profile and UI preferences.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::appearance::ACCENTS;

/// Application name shown in the title bar and settings.
pub const APP_NAME: &str = "Mecta";
/// Crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How many colors the user's own palette can hold.
pub const MAX_PALETTE: usize = 8;
/// Color the "new palette color" well starts with.
pub const DEFAULT_PALETTE_DRAFT: u32 = 0xAF52DE;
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

    /// Key used to keep the selected server across subscription refreshes.
    pub fn match_key(&self) -> (ServerKind, String, u16, String) {
        (self.kind, self.host.to_ascii_lowercase(), self.port, self.name.clone())
    }

    /// Checks that the fields required to connect are present.
    pub fn is_valid(&self) -> bool {
        if self.host.trim().is_empty() || self.port == 0 {
            return false;
        }
        match self.kind {
            ServerKind::Vless | ServerKind::Vmess => !self.uuid.trim().is_empty(),
            ServerKind::Trojan => !self.password.is_empty(),
            ServerKind::Shadowsocks => !self.method.trim().is_empty() && !self.password.is_empty(),
            ServerKind::Hysteria2 => true,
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
    /// Labels for [`ConnectionMode::ALL`].
    pub const LABELS: [&'static str; 3] = ["Смешанный", "Только TUN", "Только прокси"];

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

    /// Short name shown in the interface and status line.
    pub fn label(self) -> &'static str {
        match self {
            ConnectionMode::Mixed => "Смешанный",
            ConnectionMode::Tun => "Только TUN",
            ConnectionMode::Proxy => "Только прокси",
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
}

impl Default for ConnectionPrefs {
    fn default() -> Self {
        Self {
            engine: Engine::SingBox,
            mode: ConnectionMode::Mixed,
            port: DEFAULT_PORT,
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
    /// Spoken names of the sizes.
    pub const NAMES: [&'static str; 3] = ["Обычный блок", "Широкий блок", "Большой блок"];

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
    pub servers: Vec<Server>,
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
    /// Returns the selected server, falling back to the first one.
    pub fn selected_server(&self) -> Option<&Server> {
        let id = self.selected_server?;
        self.servers
            .iter()
            .find(|s| s.id == id)
            .or_else(|| self.servers.first())
    }

    /// Name of the selected server, if any.
    pub fn selected_server_name(&self) -> Option<&str> {
        self.selected_server().map(|s| s.name.as_str())
    }
}

/// What fills the window behind the glass.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundMode {
    /// A smooth two-color gradient.
    #[default]
    Gradient,
    /// One solid color.
    Solid,
    /// A user-picked photo.
    Photo,
}

impl BackgroundMode {
    /// Modes in the order they appear in the segmented control.
    pub const ALL: [BackgroundMode; 3] = [BackgroundMode::Gradient, BackgroundMode::Solid, BackgroundMode::Photo];
    /// Labels for [`BackgroundMode::ALL`].
    pub const LABELS: [&'static str; 3] = ["Градиент", "Однотонный", "Фото"];

    /// Index of this mode in [`BackgroundMode::ALL`].
    pub fn index(self) -> usize {
        match self {
            BackgroundMode::Gradient => 0,
            BackgroundMode::Solid => 1,
            BackgroundMode::Photo => 2,
        }
    }

    /// Mode at `index`, falling back to the default gradient.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// Appearance preferences stored alongside subscriptions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct UiPrefs {
    /// Dark appearance.
    pub dark: bool,
    /// Index into [`ACCENTS`].
    pub accent: usize,
    /// Glass tint, 0 is clearest, 1 is fully tinted.
    pub glass_tint: f32,
    /// Make glass nearly opaque.
    pub reduce_transparency: bool,
    /// Use calm springs without overshoot.
    pub reduce_motion: bool,
    /// Strengthen outlines and edges.
    pub increase_contrast: bool,
    /// Which kind of background is shown.
    pub background: BackgroundMode,
    /// First color of the gradient, `0xRRGGBB`.
    pub gradient_from: u32,
    /// Second color of the gradient, `0xRRGGBB`.
    pub gradient_to: u32,
    /// Color of the solid background, `0xRRGGBB`.
    pub solid_color: u32,
    /// Path to the background photo, empty when none was chosen.
    pub background_photo: String,
    /// Colors the user added to their own palette, `0xRRGGBB`.
    pub palette: Vec<u32>,
    /// Palette color used as the accent, overrides `accent` while set.
    pub accent_custom: Option<u32>,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark: true,
            accent: 0,
            glass_tint: 0.35,
            reduce_transparency: false,
            reduce_motion: false,
            increase_contrast: false,
            background: BackgroundMode::Gradient,
            gradient_from: 0x0A1233,
            gradient_to: 0x5B21B6,
            solid_color: 0x0B1020,
            background_photo: String::new(),
            palette: Vec::new(),
            accent_custom: None,
        }
    }
}

/// Everything written to `config.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Persisted {
    /// Subscription profiles.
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
        Self {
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
    /// Loads the state from the config file, falling back to defaults.
    pub fn load() -> Self {
        let path = config_path();
        let Ok(bytes) = fs::read(&path) else {
            return Self::default();
        };
        match parse_config(&bytes) {
            Ok(state) => state,
            Err(err) => {
                eprintln!("mecta: ignoring broken config {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Fixes fields that could be out of range or point at missing profiles.
    pub fn normalize(&mut self) {
        // Deduplicate server ids inside each subscription and make sure the
        // selected server exists.
        for sub in &mut self.subscriptions {
            let mut seen = HashSet::new();
            let mut next_server = 1u64;
            for server in &mut sub.servers {
                if server.id == 0 || !seen.insert(server.id) {
                    while seen.contains(&next_server) {
                        next_server += 1;
                    }
                    server.id = next_server;
                    seen.insert(server.id);
                }
            }
            let valid = sub
                .selected_server
                .is_some_and(|id| sub.servers.iter().any(|s| s.id == id));
            if !valid {
                sub.selected_server = sub.servers.first().map(|s| s.id);
            }
            sub.url = sub.url.trim().to_string();
        }
        if self.subscriptions.is_empty() {
            self.active = None;
            self.enabled = false;
        } else {
            let max_id = self.subscriptions.iter().map(|s| s.id).max().unwrap_or(0);
            if self.next_id <= max_id {
                self.next_id = max_id + 1;
            }
            if self.next_id == 0 {
                self.next_id = 1;
            }
            let active_ok = self
                .active
                .is_some_and(|id| self.subscriptions.iter().any(|s| s.id == id));
            if !active_ok {
                self.active = Some(self.subscriptions[0].id);
            }
        }
        if self.next_id == 0 {
            self.next_id = 1;
        }
        // Without a server on the active profile there is nothing to connect.
        let can_connect = self
            .active_subscription()
            .and_then(|s| s.selected_server())
            .is_some();
        if !can_connect {
            self.enabled = false;
        }
        let port = self.connection.port;
        if !(1024..=65534).contains(&port) {
            self.connection.port = DEFAULT_PORT;
        }
        if !self.prefs.glass_tint.is_finite() {
            self.prefs.glass_tint = UiPrefs::default().glass_tint;
        }
        self.prefs.glass_tint = self.prefs.glass_tint.clamp(0.0, 1.0);
        self.prefs.accent = self.prefs.accent.min(ACCENTS.len() - 1);
        self.prefs.gradient_from &= 0x00FF_FFFF;
        self.prefs.gradient_to &= 0x00FF_FFFF;
        self.prefs.solid_color &= 0x00FF_FFFF;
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

    /// Saves the state to `config.json` atomically.
    pub fn save(&self) {
        save_config(&self);
    }
}

/// Writes `state` over `dir/config.json` through a temporary file.
pub fn save_to_dir(dir: &std::path::Path, state: &Persisted) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("config.json");
    let tmp = dir.join(format!("config.json.tmp-{}", std::process::id()));
    let data = serde_json::to_string_pretty(state).map_err(std::io::Error::other)?;
    fs::write(&tmp, &data)?;
    if let Err(err) = fs::rename(&tmp, &path) {
        // Windows refuses to replace a file another program holds open, so
        // write in place when the atomic swap cannot happen.
        let _ = fs::remove_file(&tmp);
        fs::write(&path, &data).map_err(|_| err)?;
    }
    Ok(())
}

fn save_config(state: &Persisted) {
    let dir = config_dir();
    if let Err(err) = save_to_dir(&dir, state) {
        eprintln!("mecta: could not save configuration in {}: {err}", dir.display());
    }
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

/// Folder where `config.json` lives.
///
/// `MECTA_CONFIG_DIR` overrides the platform default, which is useful for
/// portable installs and tests. On Windows this is `%APPDATA%\Mecta`, on macOS
/// `~/Library/Application Support/Mecta`, and elsewhere
/// `$XDG_CONFIG_HOME/mecta` or `~/.config/mecta`.
pub fn config_dir() -> PathBuf {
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
            return format!("Подписка {index}");
        }
    } else {
        return format!("Подписка {index}");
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
        return format!("Подписка {index}");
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
            servers: Vec::new(),
            selected_server: None,
            size: TileSize::Wide,
        });
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("\"size\":\"wide\""));
        assert_eq!(parse_config(json.as_bytes()).unwrap().subscriptions[0].size, TileSize::Wide);

        // Older files without a size get the standard block.
        let missing = json.replace(",\"size\":\"wide\"", "");
        assert!(!missing.contains("\"size\""));
        assert_eq!(parse_config(missing.as_bytes()).unwrap().subscriptions[0].size, TileSize::Small);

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
                servers: Vec::new(),
                selected_server: None,
                size: TileSize::Small,
            }],
            active: Some(99),
            enabled: true,
            next_id: 0,
            prefs: UiPrefs { accent: 100, glass_tint: 4.0, ..UiPrefs::default() },
            connection: ConnectionPrefs::default(),
        };
        state.normalize();
        assert_eq!(state.active, Some(5));
        assert_eq!(state.next_id, 6);
        assert_eq!(state.prefs.accent, ACCENTS.len() - 1);
        assert_eq!(state.prefs.glass_tint, 1.0);
        // Server ids are unique per subscription, not across subscriptions.
        let mut multi = Persisted::default();
        multi.enabled = true;
        multi.subscriptions = vec![
            Subscription {
                id: 1,
                name: "One".into(),
                url: "https://one".into(),
                servers: vec![
                    Server { id: 1, name: "a".into(), host: "203.0.113.1".into(), port: 443, uuid: "u".into(), ..Default::default() },
                    Server { id: 1, name: "b".into(), host: "203.0.113.2".into(), port: 443, uuid: "u".into(), ..Default::default() },
                ],
                selected_server: Some(1),
                size: TileSize::Small,
            },
            Subscription {
                id: 2,
                name: "Two".into(),
                url: "https://two".into(),
                servers: vec![
                    Server { id: 1, name: "c".into(), host: "203.0.113.3".into(), port: 443, uuid: "u".into(), ..Default::default() },
                ],
                selected_server: Some(1),
                size: TileSize::Small,
            },
        ];
        multi.normalize();
        let first = &multi.subscriptions[0];
        assert_ne!(first.servers[0].id, first.servers[1].id);
        assert!(first.servers.iter().any(|s| Some(s.id) == first.selected_server));
        let second = &multi.subscriptions[1];
        assert_eq!(second.servers[0].id, 1);
        assert_eq!(second.selected_server, Some(1));
        assert!(multi.enabled, "a server is available so enabled stays set");

        let mut empty = Persisted { enabled: true, active: Some(1), ..Persisted::default() };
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
        assert_eq!(BackgroundMode::from_index(9), BackgroundMode::Gradient);
    }

    #[test]
    fn connection_prefs_round_trip_and_old_configs_load() {
        let mut state = Persisted::default();
        state.connection = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Proxy,
            port: 12345,
        };
        let json = serde_json::to_string(&state).unwrap();
        let back: Persisted = serde_json::from_str(&json).unwrap();
        assert_eq!(back.connection, state.connection);
        // Configs written before the connection fields existed still load.
        let old: Persisted = serde_json::from_str(r#"{"subscriptions":[],"enabled":true}"#).unwrap();
        assert_eq!(old.connection, ConnectionPrefs::default());
        assert_eq!(Engine::from_index(1), Engine::Xray);
        assert_eq!(Engine::from_index(9), Engine::SingBox);
        assert_eq!(ConnectionMode::from_index(1), ConnectionMode::Tun);
        assert_eq!(ConnectionMode::from_index(9), ConnectionMode::Mixed);
    }

    #[test]
    fn background_prefs_round_trip_and_default() {
        let mut prefs = UiPrefs::default();
        prefs.background = BackgroundMode::Solid;
        prefs.solid_color = 0x123456;
        let json = serde_json::to_string(&prefs).unwrap();
        let back: UiPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, prefs);
        // Older configs without background fields still load.
        let old: UiPrefs = serde_json::from_str(r#"{"dark":false,"accent":2}"#).unwrap();
        assert_eq!(old.background, BackgroundMode::Gradient);
        assert_eq!(old.solid_color, UiPrefs::default().solid_color);
    }
}

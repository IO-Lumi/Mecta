//! Subscription loading: share-link parsing and HTTP download.

use std::io::Read;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use serde_json::Value;

use crate::i18n::{self, tr};
use crate::state::{Server, ServerKind, Transport};

const MAX_SUBSCRIPTION_BYTES: u64 = 8 * 1024 * 1024;

/// Downloads or reads `source` and parses its servers.
///
/// `source` can be an HTTP(S) link to a subscription, a `file://` URL, a raw
/// share link, a block of share links or a base64-encoded list of them.
pub fn load_servers(source: &str) -> Result<Vec<Server>, String> {
    let src = source.trim();
    if src.is_empty() {
        return Err(tr("Пустая ссылка подписки", "Subscription link is empty").into());
    }
    let lower = src.to_ascii_lowercase();
    let text = if lower.starts_with("http://") || lower.starts_with("https://") {
        http_get(src)?
    } else if let Some(path) = src.strip_prefix("file://") {
        let file = std::fs::File::open(path).map_err(|err| {
            if i18n::is_english() {
                format!("Failed to read file: {err}")
            } else {
                format!("Не удалось прочитать файл: {err}")
            }
        })?;
        read_limited(file).map_err(|err| {
            if i18n::is_english() {
                format!("Failed to read file: {err}")
            } else {
                format!("Не удалось прочитать файл: {err}")
            }
        })?
    } else {
        src.to_string()
    };
    parse_subscription_body(&text)
}

fn read_limited(reader: impl Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_SUBSCRIPTION_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() as u64 > MAX_SUBSCRIPTION_BYTES {
        return Err(if i18n::is_english() {
            format!(
                "Subscription response is too large. Maximum size is {} MB",
                MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
            )
        } else {
            format!(
                "Ответ подписки слишком большой. Максимальный размер — {} МБ",
                MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
            )
        });
    }
    String::from_utf8(bytes).map_err(|_| {
        tr(
            "Ответ подписки не является UTF-8 текстом",
            "Subscription response is not UTF-8 text",
        )
        .into()
    })
}

/// A random installation ID. No hardware serial numbers are collected.
pub fn hwid() -> Result<String, String> {
    use std::io::Write;
    use std::sync::OnceLock;
    static ID: OnceLock<Result<String, String>> = OnceLock::new();
    ID.get_or_init(|| {
        let dir = crate::state::config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("hwid");
        match std::fs::read_to_string(&path) {
            Ok(id) => {
                let id = id.trim();
                if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Ok(id.to_string());
                }
                return Err(tr(
                    "Повреждён файл HWID; сохраните его копию и удалите для создания нового ID",
                    "HWID file is corrupted; save a copy and delete it to create a new ID",
                )
                .into());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
        let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).map_err(|e| {
            if i18n::is_english() {
                format!("Failed to create HWID: {e}")
            } else {
                format!("Не удалось создать HWID: {e}")
            }
        })?;
        file.write_all(id.as_bytes()).map_err(|e| e.to_string())?;
        Ok(id)
    })
    .clone()
}

#[cfg(windows)]
fn wildcard_match(pattern: &str, host: &str) -> bool {
    let parts: Vec<_> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == host;
    }
    let mut rest = host;
    if !parts[0].is_empty() {
        let Some(next) = rest.strip_prefix(parts[0]) else {
            return false;
        };
        rest = next;
    }
    for part in &parts[1..parts.len() - 1] {
        let Some(pos) = rest.find(part) else {
            return false;
        };
        rest = &rest[pos + part.len()..];
    }
    rest.ends_with(parts[parts.len() - 1])
}
// Select the static Windows proxy when no environment proxy is configured.
// Automatic PAC/WPAD configuration is not evaluated here.
#[cfg(windows)]
fn windows_proxy(url: &str) -> Option<ureq::Proxy> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let mut enabled = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            wide("ProxyEnable").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut enabled as *mut u32).cast(),
            &mut size,
        )
    };
    if result != 0 || enabled == 0 {
        return None;
    }
    fn read_string(key: &[u16], name: &str) -> Option<String> {
        use std::ptr::null_mut;
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW,
        };
        let name = wide(name);
        let mut size = 0u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                null_mut(),
                &mut size,
            )
        };
        if result != 0 || size == 0 || size > 65536 {
            return None;
        }
        let mut buf = vec![0u16; (size as usize + 1) / 2];
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
    // Honor common Windows bypass rules for local hosts and wildcard entries.
    let uri: ureq::http::Uri = url.parse().ok()?;
    let host = uri.host()?.to_ascii_lowercase();
    if let Some(overrides) = read_string(&key, "ProxyOverride") {
        for pattern in overrides
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pattern = pattern.to_ascii_lowercase();
            if pattern == "<local>" && !host.contains('.') {
                return None;
            }
            if wildcard_match(&pattern, &host) {
                return None;
            }
        }
    }
    let server = read_string(&key, "ProxyServer")?;
    let scheme = if url.to_ascii_lowercase().starts_with("https://") {
        "https"
    } else {
        "http"
    };
    let address = if server.contains('=') {
        server
            .split(';')
            .filter_map(|s| s.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(scheme))
            .map(|(_, v)| v.trim().to_string())?
    } else {
        server.trim().to_string()
    };
    let address = if address.contains("://") {
        address
    } else {
        format!("http://{address}")
    };
    ureq::Proxy::new(&address).ok()
}

#[cfg(windows)]
fn device_os_version() -> String {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide("CurrentBuildNumber");
    let mut buffer = [0u16; 32];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = buffer.iter().position(|&x| x == 0).unwrap_or(buffer.len());
    let build = String::from_utf16_lossy(&buffer[..end]).parse::<u32>().ok();
    match (status, build) {
        (0, Some(n)) if n >= 22000 => "11".into(),
        (0, Some(_)) => "10".into(),
        _ => "unknown".into(),
    }
}

fn http_get(url: &str) -> Result<String, String> {
    let builder = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .user_agent("Mecta/1.0");
    #[cfg(windows)]
    let builder = {
        let env_proxy = ureq::Proxy::try_from_env();
        let system_proxy = if env_proxy.is_none() {
            windows_proxy(url)
        } else {
            None
        };
        if let Some(proxy) = &system_proxy {
            let host = proxy.host().trim_matches(&['[', ']'][..]);
            if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                if ip.is_loopback() {
                    let address = std::net::SocketAddr::new(ip, proxy.port());
                    if std::net::TcpStream::connect_timeout(&address, Duration::from_secs(2))
                        .is_err()
                    {
                        return Err(if i18n::is_english() {
                            format!(
                                "System proxy {address} is unavailable. Start the application that provides it or check the Windows proxy settings."
                            )
                        } else {
                            format!(
                                "Системный прокси {address} недоступен. Запустите приложение, которое его предоставляет, или проверьте настройки прокси Windows."
                            )
                        });
                    }
                }
            }
        }
        builder.proxy(env_proxy.or(system_proxy))
    };
    let config = builder.build();
    let agent: ureq::Agent = config.into();
    let request = agent.get(url).header("Accept", "*/*");
    // Installation IDs should only be sent over an encrypted connection.
    let request = if url.to_ascii_lowercase().starts_with("https://") {
        #[cfg(windows)]
        let request = request
            .header("x-device-os", "Windows")
            .header("x-ver-os", &device_os_version())
            .header("x-device-model", "PC");
        #[cfg(not(windows))]
        let request = request
            .header("x-device-os", std::env::consts::OS)
            .header("x-ver-os", "unknown")
            .header("x-device-model", std::env::consts::ARCH);
        request.header("x-hwid", &hwid()?)
    } else {
        request
    };
    let mut response = request.call().map_err(map_http_error)?;
    for (header, message) in [
        (
            "x-hwid-max-devices-reached",
            tr(
                "Достигнут лимит устройств. Проверьте список устройств у провайдера.",
                "Device limit reached. Check the device list with your provider.",
            ),
        ),
        (
            "x-hwid-not-supported",
            tr(
                "Провайдер не принял HWID. Уточните у него поддерживаемый формат.",
                "The provider did not accept HWID. Ask them about the supported format.",
            ),
        ),
    ] {
        if response
            .headers()
            .get(header)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "" | "0" | "false"))
        {
            return Err(message.into());
        }
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_SUBSCRIPTION_BYTES + 1)
        .read_to_string()
        .map_err(map_http_error)?;
    if text.len() as u64 > MAX_SUBSCRIPTION_BYTES {
        return Err(if i18n::is_english() {
            format!(
                "Subscription response is too large. Maximum size is {} MB",
                MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
            )
        } else {
            format!(
                "Ответ подписки слишком большой. Максимальный размер — {} МБ",
                MAX_SUBSCRIPTION_BYTES / (1024 * 1024)
            )
        });
    }
    Ok(text)
}

fn map_http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => {
            if i18n::is_english() {
                format!("Subscription server returned error {code}")
            } else {
                format!("Сервер подписки ответил ошибкой {code}")
            }
        }
        ureq::Error::Timeout(_) => tr(
            "Тайм-аут сети при загрузке подписки. Проверьте прокси и доступность сервера",
            "Network timeout while loading the subscription. Check the proxy and server availability",
        )
        .into(),
        ureq::Error::HostNotFound => tr(
            "Не удалось найти сервер подписки (DNS)",
            "Could not find the subscription server (DNS)",
        )
        .into(),
        // A transport error may contain the full subscription URL and token.
        ureq::Error::Io(_) => tr("Сетевая ошибка при загрузке подписки","Network error downloading subscription").into(),
        ureq::Error::BadUri(_) => tr("Некорректная ссылка подписки","Invalid subscription link").into(),
        _ => tr("Не удалось загрузить подписку","Subscription download failed").into(),
    }
}

/// Parses a subscription payload: raw links, a base64-wrapped link list or a
/// JSON subscription (Xray config array / object, or sing-box outbounds).
pub fn parse_subscription_body(body: &str) -> Result<Vec<Server>, String> {
    let body = body.trim_start_matches('\u{feff}').trim();
    if body.is_empty() {
        return Err(tr("Пустой ответ подписки", "Subscription response is empty").into());
    }
    let mut servers = Vec::new();
    let mut json_err: Option<String> = None;
    if body.starts_with('[') || body.starts_with('{') {
        match parse_json_subscription(body) {
            Ok(list) => servers = list,
            Err(err) => json_err = Some(err),
        }
    }
    if servers.is_empty() && json_err.is_none() {
        servers = parse_links(body);
        if servers.is_empty()
            && let Some(decoded) = decode_base64_text(body)
        {
            let decoded = decoded.trim_start_matches('\u{feff}').trim();
            if decoded.starts_with('[') || decoded.starts_with('{') {
                servers = parse_json_subscription(decoded).unwrap_or_default();
            } else {
                servers = parse_links(decoded);
            }
        }
    }
    if servers.is_empty() {
        if let Some(err) = json_err {
            return Err(err);
        }
        return Err(
            tr(
                "В ответе не найдено поддерживаемых серверов (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
                "No supported servers found in the response (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
            )
            .into(),
        );
    }
    for (index, server) in servers.iter_mut().enumerate() {
        server.id = index as u64 + 1;
        if server.name.trim().is_empty() {
            server.name = format!("{} {}", server.kind.label(), server.address());
        }
    }
    Ok(servers)
}

/// Parses an Xray JSON config array/object or sing-box JSON config into servers.
///
/// Providers often answer with full configs instead of a list of share links.
/// Such configs contain one `outbounds` list per configuration with remarks
/// naming the location; the proxy outbound carries protocol and stream
/// settings. Non-proxy outbounds (`freedom`, `blackhole`, `direct`, DNS,
/// selector/urltest) are skipped. Placeholder entries with `0.0.0.0:1` or an
/// all-zero UUID are rejected with an explicit explanation.
fn parse_json_subscription(body: &str) -> Result<Vec<Server>, String> {
    let value: Value = serde_json::from_str(body).map_err(|err| {
        if i18n::is_english() {
            format!("Invalid JSON in subscription response: {err}")
        } else {
            format!("Некорректный JSON в ответе подписки: {err}")
        }
    })?;
    let configs: Vec<&Value> = match &value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) if map.contains_key("outbounds") => vec![&value],
        _ => {
            return Err(
                tr(
                    "В JSON-подписке не найден список outbounds (ожидается конфигурация Xray или sing-box)",
                    "No outbounds list found in the JSON subscription (expected an Xray or sing-box configuration)",
                )
                .into(),
            );
        }
    };

    let mut servers = Vec::new();
    let mut parsed_any = false;
    let mut placeholders = 0usize;
    let mut invalid = 0usize;

    for config in configs {
        let Some(obj) = config.as_object() else {
            continue;
        };
        let remarks = json_str(config, "remarks");
        let remarks = if remarks.is_empty() {
            json_str(config, "name")
        } else {
            remarks
        };
        let Some(outbounds) = obj.get("outbounds").and_then(Value::as_array) else {
            continue;
        };
        // Count supported proxy outbounds so multi-server configs can be told
        // apart by their tag in the display name.
        let proxy_count = outbounds
            .iter()
            .filter(|outbound| is_proxy_outbound(outbound))
            .count();
        for outbound in outbounds {
            if !is_proxy_outbound(outbound) {
                continue;
            }
            let candidate = if outbound.get("protocol").is_some() {
                parse_xray_outbound(&remarks, outbound, proxy_count)
            } else {
                parse_singbox_outbound(&remarks, outbound, proxy_count)
            };
            let Some(server) = candidate else {
                invalid += 1;
                continue;
            };
            parsed_any = true;
            if server.is_valid() {
                servers.push(server);
            } else {
                invalid += 1;
                if server.is_placeholder() {
                    placeholders += 1;
                }
            }
        }
    }

    if servers.is_empty() {
        if placeholders > 0 {
            return Err(
                tr(
                    "Подписка вернула только шаблонную заглушку без рабочих серверов (0.0.0.0:1, нулевой UUID). Проверьте тариф и обновите ссылку у провайдера.",
                    "The subscription returned only a template placeholder without working servers (0.0.0.0:1, zero UUID). Check your plan and refresh the link with your provider.",
                )
                .into(),
            );
        }
        if parsed_any || invalid > 0 {
            return Err(
                tr(
                    "В JSON-конфигурации подписки не найдено рабочих серверов (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
                    "No working servers found in the JSON subscription configuration (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
                )
                .into(),
            );
        }
        return Err(
            tr(
                "В JSON-конфигурации подписки не найдено поддерживаемых серверов (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
                "No supported servers found in the JSON subscription configuration (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)",
            )
            .into(),
        );
    }
    Ok(servers)
}

fn is_proxy_outbound(outbound: &Value) -> bool {
    if outbound.as_object().is_none() {
        return false;
    }
    let protocol = json_str(outbound, "protocol").to_ascii_lowercase();
    if !protocol.is_empty() {
        return matches!(
            protocol.as_str(),
            "vless" | "vmess" | "trojan" | "shadowsocks" | "hysteria2" | "hy2"
        );
    }
    let kind = json_str(outbound, "type").to_ascii_lowercase();
    matches!(
        kind.as_str(),
        "vless" | "vmess" | "trojan" | "shadowsocks" | "hysteria2" | "hy2"
    )
}

fn outbound_display_name(remarks: &str, tag: &str, proxy_count: usize) -> String {
    let remarks = remarks.trim();
    let tag = tag.trim();
    if remarks.is_empty() {
        return tag.to_string();
    }
    let generic_tag = tag.is_empty()
        || tag.eq_ignore_ascii_case("proxy")
        || tag.eq_ignore_ascii_case("proxy-out")
        || tag.eq_ignore_ascii_case("out");
    if proxy_count > 1 && !generic_tag {
        format!("{remarks} · {tag}")
    } else {
        remarks.to_string()
    }
}

fn json_str(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn json_port(value: Option<&Value>) -> Option<u16> {
    match value? {
        Value::Number(number) => number
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|&port| port > 0),
        Value::String(text) => text.trim().parse::<u16>().ok().filter(|&port| port > 0),
        _ => None,
    }
}

fn json_alpn(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .collect::<Vec<_>>()
            .join(","),
        _ => String::new(),
    }
}

fn json_host_list(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .find(|item| !item.is_empty())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn json_extra(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Object(_)) | Some(Value::Array(_)) => value
            .and_then(|v| serde_json::to_string(v).ok())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn json_header(value: &Value, name: &str) -> String {
    value
        .get("headers")
        .and_then(Value::as_object)
        .and_then(|headers| {
            headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
        .and_then(|value| match value {
            Value::String(text) => Some(text.trim().to_string()),
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .find(|item| !item.is_empty())
                .map(str::to_string),
            _ => None,
        })
        .unwrap_or_default()
}

fn parse_xray_outbound(remarks: &str, outbound: &Value, proxy_count: usize) -> Option<Server> {
    let protocol = json_str(outbound, "protocol").to_ascii_lowercase();
    let settings = outbound.get("settings")?;
    let tag = json_str(outbound, "tag");
    let name = outbound_display_name(remarks, &tag, proxy_count);
    let mut server = match protocol.as_str() {
        "vless" | "vmess" => {
            let vnext = settings.get("vnext")?.as_array()?.first()?;
            let host = json_str(vnext, "address");
            let port = json_port(vnext.get("port"))?;
            let user = vnext.get("users")?.as_array()?.first()?;
            let id = json_str(user, "id");
            if host.is_empty() || id.is_empty() {
                return None;
            }
            let mut server = Server {
                kind: if protocol == "vless" {
                    ServerKind::Vless
                } else {
                    ServerKind::Vmess
                },
                host,
                port,
                uuid: id,
                name,
                flow: json_str(user, "flow"),
                ..Default::default()
            };
            if protocol == "vmess" {
                server.alter_id = json_str(user, "alterId").parse().unwrap_or(0);
                let cipher = json_str(user, "security");
                let cipher = if cipher.is_empty() {
                    json_str(user, "encryption")
                } else {
                    cipher
                };
                server.security = if cipher.is_empty() {
                    "auto".into()
                } else {
                    cipher
                };
            }
            server
        }
        "trojan" => {
            let entry = settings
                .get("servers")
                .and_then(Value::as_array)
                .and_then(|servers| servers.first())?;
            let host = json_str(entry, "address");
            let port = json_port(entry.get("port"))?;
            let password = json_str(entry, "password");
            if host.is_empty() || password.is_empty() {
                return None;
            }
            Server {
                kind: ServerKind::Trojan,
                host,
                port,
                password,
                flow: json_str(entry, "flow"),
                tls: true,
                name,
                ..Default::default()
            }
        }
        "shadowsocks" => {
            let entry = settings
                .get("servers")
                .and_then(Value::as_array)
                .and_then(|servers| servers.first())?;
            let host = json_str(entry, "address");
            let port = json_port(entry.get("port"))?;
            let method = json_str(entry, "method");
            let password = json_str(entry, "password");
            if host.is_empty() || method.is_empty() || password.is_empty() {
                return None;
            }
            Server {
                kind: ServerKind::Shadowsocks,
                host,
                port,
                method,
                password,
                name,
                ..Default::default()
            }
        }
        _ => return None,
    };
    let default_tls = server.kind == ServerKind::Trojan;
    if !apply_xray_stream(&mut server, outbound, default_tls) {
        return None;
    }
    Some(server)
}

/// Applies Xray `streamSettings` to `server`. Returns `false` for unsupported
/// transports so the caller can skip that outbound.
fn apply_xray_stream(server: &mut Server, outbound: &Value, default_tls: bool) -> bool {
    let Some(stream) = outbound.get("streamSettings").and_then(Value::as_object) else {
        server.tls = default_tls;
        return true;
    };
    let stream = Value::Object(stream.clone());
    let network = json_str(&stream, "network");
    let Some(transport) = parse_transport(if network.is_empty() { "tcp" } else { &network }) else {
        return false;
    };
    server.transport = transport;
    match json_str(&stream, "security").to_ascii_lowercase().as_str() {
        "reality" => {
            server.tls = true;
            server.reality = true;
        }
        "tls" => server.tls = true,
        "none" => server.tls = false,
        _ => server.tls = default_tls,
    }
    if let Some(tls) = stream.get("tlsSettings") {
        let sni = json_str(tls, "serverName");
        if !sni.is_empty() {
            server.sni = sni;
        }
        let alpn = json_alpn(tls.get("alpn"));
        if !alpn.is_empty() {
            server.alpn = alpn;
        }
        if tls.get("allowInsecure").and_then(Value::as_bool) == Some(true) {
            server.insecure = true;
        }
        let fingerprint = json_str(tls, "fingerprint");
        if !fingerprint.is_empty() {
            server.fingerprint = fingerprint;
        }
    }
    if let Some(reality) = stream.get("realitySettings") {
        let sni = json_str(reality, "serverName");
        if !sni.is_empty() {
            server.sni = sni;
        }
        let public_key = json_str(reality, "publicKey");
        if !public_key.is_empty() {
            server.public_key = public_key;
        }
        let short_id = json_str(reality, "shortId");
        if !short_id.is_empty() {
            server.short_id = short_id;
        }
        let fingerprint = json_str(reality, "fingerprint");
        if !fingerprint.is_empty() {
            server.fingerprint = fingerprint;
        }
    }
    match transport {
        Transport::Tcp => {}
        Transport::Ws => {
            if let Some(ws) = stream.get("wsSettings") {
                let path = json_str(ws, "path");
                if !path.is_empty() {
                    server.path = path;
                }
                let host = json_str(ws, "host");
                let header = json_header(ws, "Host");
                server.host_header = if !host.is_empty() { host } else { header };
            }
        }
        Transport::Grpc => {
            if let Some(grpc) = stream.get("grpcSettings") {
                let service = json_str(grpc, "serviceName");
                if !service.is_empty() {
                    server.service_name = service;
                }
                let authority = json_str(grpc, "authority");
                if !authority.is_empty() {
                    server.host_header = authority;
                }
            }
        }
        Transport::Http => {
            if let Some(http) = stream.get("httpSettings") {
                let path = json_str(http, "path");
                if !path.is_empty() {
                    server.path = path;
                }
                let host = json_host_list(http.get("host"));
                if !host.is_empty() {
                    server.host_header = host;
                }
                let alpn = json_alpn(http.get("alpn"));
                if !alpn.is_empty() && server.alpn.is_empty() {
                    server.alpn = alpn;
                }
            }
        }
        Transport::HttpUpgrade => {
            if let Some(upgrade) = stream.get("httpupgradeSettings") {
                let path = json_str(upgrade, "path");
                if !path.is_empty() {
                    server.path = path;
                }
                let host = json_str(upgrade, "host");
                if !host.is_empty() {
                    server.host_header = host;
                }
            }
        }
        Transport::Xhttp => {
            if let Some(xhttp) = stream
                .get("xhttpSettings")
                .or_else(|| stream.get("splithttpSettings"))
            {
                let path = json_str(xhttp, "path");
                if !path.is_empty() {
                    server.path = path;
                }
                let host = json_str(xhttp, "host");
                if !host.is_empty() {
                    server.host_header = host;
                }
                server.xhttp_mode = json_str(xhttp, "mode");
                server.xhttp_extra = json_extra(xhttp.get("extra"));
            }
        }
    }
    true
}

fn parse_singbox_outbound(remarks: &str, outbound: &Value, proxy_count: usize) -> Option<Server> {
    let kind_text = json_str(outbound, "type").to_ascii_lowercase();
    let kind = match kind_text.as_str() {
        "vless" => ServerKind::Vless,
        "vmess" => ServerKind::Vmess,
        "trojan" => ServerKind::Trojan,
        "shadowsocks" => ServerKind::Shadowsocks,
        "hysteria2" | "hy2" => ServerKind::Hysteria2,
        _ => return None,
    };
    let host = json_str(outbound, "server");
    let port = json_port(outbound.get("server_port"))?;
    if host.is_empty() {
        return None;
    }
    let tag = json_str(outbound, "tag");
    let name = outbound_display_name(remarks, &tag, proxy_count);
    let mut server = Server {
        kind,
        host,
        port,
        name,
        ..Default::default()
    };
    match kind {
        ServerKind::Vless => {
            server.uuid = json_str(outbound, "uuid");
            server.flow = json_str(outbound, "flow");
        }
        ServerKind::Vmess => {
            server.uuid = json_str(outbound, "uuid");
            server.flow = json_str(outbound, "flow");
            server.alter_id = json_str(outbound, "alter_id").parse().unwrap_or(0);
            let cipher = json_str(outbound, "security");
            server.security = if cipher.is_empty() {
                "auto".into()
            } else {
                cipher
            };
        }
        ServerKind::Trojan => {
            server.password = json_str(outbound, "password");
            server.tls = true;
        }
        ServerKind::Shadowsocks => {
            server.method = json_str(outbound, "method");
            server.password = json_str(outbound, "password");
        }
        ServerKind::Hysteria2 => {
            server.password = json_str(outbound, "password");
            server.tls = true;
            if let Some(obfs) = outbound.get("obfs") {
                let obfs_type = json_str(obfs, "type").to_ascii_lowercase();
                if !obfs_type.is_empty() && obfs_type != "none" {
                    server.obfs = obfs_type;
                    server.obfs_password = json_str(obfs, "password");
                }
            }
        }
    }
    if let Some(tls) = outbound.get("tls") {
        let enabled = tls
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(kind == ServerKind::Hysteria2);
        if enabled {
            server.tls = true;
            let sni = json_str(tls, "server_name");
            if !sni.is_empty() {
                server.sni = sni;
            }
            let alpn = json_alpn(tls.get("alpn"));
            if !alpn.is_empty() {
                server.alpn = alpn;
            }
            if tls.get("insecure").and_then(Value::as_bool) == Some(true) {
                server.insecure = true;
            }
            if let Some(reality) = tls.get("reality") {
                let on = reality
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if on {
                    server.reality = true;
                    let public_key = json_str(reality, "public_key");
                    if !public_key.is_empty() {
                        server.public_key = public_key;
                    }
                    let short_id = json_str(reality, "short_id");
                    if !short_id.is_empty() {
                        server.short_id = short_id;
                    }
                }
            }
            if let Some(utls) = tls.get("utls") {
                let on = utls.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                if on {
                    let fingerprint = json_str(utls, "fingerprint");
                    if !fingerprint.is_empty() {
                        server.fingerprint = fingerprint;
                    }
                }
            }
        }
    }
    if kind != ServerKind::Hysteria2
        && let Some(transport) = outbound.get("transport")
    {
        let network = json_str(transport, "type");
        let transport_kind = parse_transport(if network.is_empty() { "tcp" } else { &network })?;
        server.transport = transport_kind;
        match transport_kind {
            Transport::Tcp => {}
            Transport::Grpc => {
                let service = json_str(transport, "service_name");
                if !service.is_empty() {
                    server.service_name = service;
                }
            }
            Transport::Ws | Transport::Http | Transport::HttpUpgrade | Transport::Xhttp => {
                let path = json_str(transport, "path");
                if !path.is_empty() {
                    server.path = path;
                }
                let host = json_header(transport, "Host");
                if !host.is_empty() {
                    server.host_header = host;
                }
            }
        }
    }
    Some(server)
}

fn parse_links(text: &str) -> Vec<Server> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((scheme, _)) = line.split_once("://") else {
            continue;
        };
        let parsed = if scheme.eq_ignore_ascii_case("vless") {
            parse_vless(line)
        } else if scheme.eq_ignore_ascii_case("vmess") {
            parse_vmess(line)
        } else if scheme.eq_ignore_ascii_case("trojan") {
            parse_trojan(line)
        } else if scheme.eq_ignore_ascii_case("ss") {
            parse_shadowsocks(line)
        } else if scheme.eq_ignore_ascii_case("hysteria2") || scheme.eq_ignore_ascii_case("hy2") {
            parse_hysteria2(line)
        } else {
            None
        };
        if let Some(server) = parsed
            && server.is_valid()
        {
            out.push(server);
        }
    }
    out
}

struct RawLink<'a> {
    scheme: &'a str,
    before_query: &'a str,
    query: &'a str,
    fragment: &'a str,
}

fn split_link(link: &str) -> Option<RawLink<'_>> {
    let (scheme, rest) = link.split_once("://")?;
    let (rest, fragment) = match rest.split_once('#') {
        Some((before, fragment)) => (before, fragment),
        None => (rest, ""),
    };
    let (before_query, query) = match rest.split_once('?') {
        Some((before, query)) => (before, query),
        None => (rest, ""),
    };
    Some(RawLink {
        scheme,
        before_query,
        query,
        fragment,
    })
}

/// Splits `[userinfo@]host:port[/path]` into its parts.
fn authority_parts(before_query: &str) -> Option<(Option<&str>, String, u16)> {
    let (userinfo, after) = match before_query.rsplit_once('@') {
        Some((userinfo, after)) => (Some(userinfo), after),
        None => (None, before_query),
    };
    let (host, port) = parse_host_port(after)?;
    Some((userinfo, host, port))
}

fn parse_host_port(text: &str) -> Option<(String, u16)> {
    let authority = text.split('/').next().unwrap_or(text);
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':')?;
        if host.is_empty() {
            return None;
        }
        Some((host.to_string(), parse_port(port)?))
    } else {
        let (host, port) = authority.rsplit_once(':')?;
        let host = host.trim();
        if host.is_empty() {
            return None;
        }
        Some((host.to_string(), parse_port(port)?))
    }
}

fn parse_port(text: &str) -> Option<u16> {
    // Hysteria2 port hopping lists like `443,8443` or `20000-30000`: the
    // first port is used for the single-server config.
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u16>().ok().filter(|&port| port > 0)
}

fn query_params(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (pct_decode(key).to_ascii_lowercase(), pct_decode(value))
        })
        .collect()
}

fn get<'a>(params: &'a [(String, String)], keys: &[&str]) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, value)| !value.is_empty() && keys.contains(&key.as_str()))
        .map(|(_, value)| value.as_str())
}

fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn pct_decode(input: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let clean: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    let trimmed = clean.trim_end_matches('=');
    if trimmed.is_empty() {
        return None;
    }
    STANDARD_NO_PAD
        .decode(trimmed)
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .ok()
}

fn decode_base64_text(input: &str) -> Option<String> {
    String::from_utf8(decode_base64(input)?).ok()
}

fn parse_transport(value: &str) -> Option<Transport> {
    match value.trim().to_ascii_lowercase().as_str() {
        "" | "tcp" | "raw" | "none" => Some(Transport::Tcp),
        "ws" | "websocket" => Some(Transport::Ws),
        "grpc" | "gun" => Some(Transport::Grpc),
        "http" | "h2" => Some(Transport::Http),
        "httpupgrade" => Some(Transport::HttpUpgrade),
        "xhttp" | "splithttp" => Some(Transport::Xhttp),
        _ => None,
    }
}

fn apply_security(server: &mut Server, params: &[(String, String)], default_tls: bool) {
    let security = get(params, &["security", "tls"])
        .unwrap_or("")
        .to_ascii_lowercase();
    match security.as_str() {
        "reality" => {
            server.tls = true;
            server.reality = true;
        }
        "tls" | "true" | "1" => server.tls = true,
        "none" | "false" | "0" => server.tls = false,
        _ => server.tls = default_tls,
    }
}

fn fill_common_params(server: &mut Server, params: &[(String, String)]) {
    server.sni = get(params, &["sni", "peer", "servername"])
        .unwrap_or("")
        .to_string();
    server.host_header = get(params, &["host"]).unwrap_or("").to_string();
    server.path = get(params, &["path"]).unwrap_or("").to_string();
    server.service_name = get(params, &["servicename", "service_name"])
        .unwrap_or("")
        .to_string();
    server.flow = get(params, &["flow"]).unwrap_or("").to_string();
    server.alpn = get(params, &["alpn"]).unwrap_or("").to_string();
    server.fingerprint = get(params, &["fp", "fingerprint"])
        .unwrap_or("")
        .to_string();
    server.insecure =
        parse_bool(get(params, &["allowinsecure", "insecure", "skip-cert-verify"]).unwrap_or(""));
    server.public_key = get(params, &["pbk", "publickey", "public_key"])
        .unwrap_or("")
        .to_string();
    server.short_id = get(params, &["sid", "shortid", "short_id"])
        .unwrap_or("")
        .to_string();
    server.xhttp_mode = get(params, &["mode"]).unwrap_or("").to_string();
    server.xhttp_extra = get(params, &["extra"]).unwrap_or("").to_string();
}

fn parse_vless(link: &str) -> Option<Server> {
    let raw = split_link(link)?;
    if !raw.scheme.eq_ignore_ascii_case("vless") {
        return None;
    }
    let (userinfo, host, port) = authority_parts(raw.before_query)?;
    let params = query_params(raw.query);
    let transport = parse_transport(get(&params, &["type", "net"]).unwrap_or("tcp"))?;
    let mut server = Server {
        kind: ServerKind::Vless,
        host,
        port,
        uuid: pct_decode(userinfo.unwrap_or("")),
        name: pct_decode(raw.fragment).trim().to_string(),
        transport,
        ..Default::default()
    };
    apply_security(&mut server, &params, false);
    fill_common_params(&mut server, &params);
    Some(server).filter(Server::is_valid)
}

fn parse_trojan(link: &str) -> Option<Server> {
    let raw = split_link(link)?;
    if !raw.scheme.eq_ignore_ascii_case("trojan") {
        return None;
    }
    let (userinfo, host, port) = authority_parts(raw.before_query)?;
    let params = query_params(raw.query);
    let transport = parse_transport(get(&params, &["type", "net"]).unwrap_or("tcp"))?;
    let mut server = Server {
        kind: ServerKind::Trojan,
        host,
        port,
        password: pct_decode(userinfo.unwrap_or("")),
        name: pct_decode(raw.fragment).trim().to_string(),
        transport,
        ..Default::default()
    };
    apply_security(&mut server, &params, true);
    fill_common_params(&mut server, &params);
    Some(server).filter(Server::is_valid)
}

fn parse_vmess(link: &str) -> Option<Server> {
    let (_, rest) = link.split_once("://")?;
    let payload = rest.split('#').next().unwrap_or(rest).trim();
    if let Some(raw) = decode_base64_text(payload)
        && let Some(server) = parse_vmess_json(&raw)
    {
        return Some(server);
    }
    parse_vmess_uri(link)
}

fn json_field(obj: &serde_json::Map<String, Value>, key: &str) -> String {
    match obj.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn parse_vmess_json(raw: &str) -> Option<Server> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let obj = value.as_object()?;
    let host = json_field(obj, "add").trim().to_string();
    let port: u16 = json_field(obj, "port").trim().parse().ok()?;
    let uuid = json_field(obj, "id").trim().to_string();
    if host.is_empty() || port == 0 || uuid.is_empty() {
        return None;
    }
    let net = json_field(obj, "net");
    let transport = parse_transport(if net.is_empty() { "tcp" } else { &net })?;
    let mut cipher = json_field(obj, "scy");
    if cipher.is_empty() {
        cipher = json_field(obj, "security");
    }
    let tls_field = json_field(obj, "tls").to_ascii_lowercase();
    let mut server = Server {
        kind: ServerKind::Vmess,
        host,
        port,
        uuid,
        name: json_field(obj, "ps").trim().to_string(),
        alter_id: json_field(obj, "aid").trim().parse().unwrap_or(0),
        security: if cipher.is_empty() {
            "auto".into()
        } else {
            cipher
        },
        transport,
        flow: json_field(obj, "flow"),
        ..Default::default()
    };
    if tls_field == "reality" {
        server.tls = true;
        server.reality = true;
    } else if tls_field == "tls" {
        server.tls = true;
    }
    let sni = json_field(obj, "sni");
    server.sni = if sni.is_empty() {
        json_field(obj, "peer")
    } else {
        sni
    };
    server.host_header = json_field(obj, "host");
    let path = json_field(obj, "path");
    if server.transport == Transport::Grpc {
        let service = json_field(obj, "serviceName");
        server.service_name = if service.is_empty() { path } else { service };
    } else {
        server.path = path;
    }
    server.xhttp_mode = json_field(obj, "mode");
    server.xhttp_extra = match obj.get("extra") {
        Some(Value::String(text)) => text.clone(),
        Some(value @ Value::Object(_)) => value.to_string(),
        _ => String::new(),
    };
    server.alpn = json_field(obj, "alpn");
    let fp = json_field(obj, "fp");
    server.fingerprint = if fp.is_empty() {
        json_field(obj, "fingerprint")
    } else {
        fp
    };
    let pbk = json_field(obj, "pbk");
    server.public_key = if pbk.is_empty() {
        json_field(obj, "publicKey")
    } else {
        pbk
    };
    let sid = json_field(obj, "sid");
    server.short_id = if sid.is_empty() {
        json_field(obj, "shortId")
    } else {
        sid
    };
    server.insecure = parse_bool(&json_field(obj, "allowInsecure"))
        || parse_bool(&json_field(obj, "insecure"))
        || parse_bool(&json_field(obj, "skip-cert-verify"));
    Some(server).filter(Server::is_valid)
}

fn parse_vmess_uri(link: &str) -> Option<Server> {
    let raw = split_link(link)?;
    if !raw.scheme.eq_ignore_ascii_case("vmess") {
        return None;
    }
    let (userinfo, host, port) = authority_parts(raw.before_query)?;
    let params = query_params(raw.query);
    let transport = parse_transport(get(&params, &["type", "net"]).unwrap_or("tcp"))?;
    let mut server = Server {
        kind: ServerKind::Vmess,
        host,
        port,
        uuid: pct_decode(userinfo.unwrap_or("")),
        name: pct_decode(raw.fragment).trim().to_string(),
        transport,
        ..Default::default()
    };
    server.alter_id = get(&params, &["aid", "alterid"])
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let cipher = get(&params, &["encryption", "scy"]).unwrap_or("");
    server.security = if cipher.is_empty() {
        "auto".into()
    } else {
        cipher.to_string()
    };
    apply_security(&mut server, &params, false);
    fill_common_params(&mut server, &params);
    Some(server).filter(Server::is_valid)
}

fn parse_shadowsocks(link: &str) -> Option<Server> {
    let raw = split_link(link)?;
    if !raw.scheme.eq_ignore_ascii_case("ss") {
        return None;
    }
    let before = raw.before_query;
    let (method, password, host, port) = if let Some((raw_user, after_at)) = before.rsplit_once('@')
    {
        let (host, port) = parse_host_port(after_at)?;
        let user = pct_decode(raw_user);
        let creds = match decode_base64_text(&user) {
            Some(decoded) if decoded.contains(':') => decoded,
            _ => user,
        };
        let (method, password) = creds.split_once(':')?;
        (method.to_string(), password.to_string(), host, port)
    } else {
        // Legacy form: ss://base64(method:password@host:port)#name
        let main = before.split('/').next().unwrap_or(before);
        let decoded = decode_base64_text(main)?;
        let (creds, host_port) = decoded.rsplit_once('@')?;
        let (method, password) = creds.split_once(':')?;
        let (host, port) = parse_host_port(host_port)?;
        (method.to_string(), password.to_string(), host, port)
    };
    let server = Server {
        kind: ServerKind::Shadowsocks,
        host,
        port,
        method,
        password,
        name: pct_decode(raw.fragment).trim().to_string(),
        ..Default::default()
    };
    Some(server).filter(Server::is_valid)
}

fn parse_hysteria2(link: &str) -> Option<Server> {
    let raw = split_link(link)?;
    if !raw.scheme.eq_ignore_ascii_case("hysteria2") && !raw.scheme.eq_ignore_ascii_case("hy2") {
        return None;
    }
    let params = query_params(raw.query);
    let (userinfo, host, port) = match authority_parts(raw.before_query) {
        Some(parts) => parts,
        None => {
            let (host, port) = parse_host_port(raw.before_query)?;
            (None, host, port)
        }
    };
    let mut password = userinfo.map(pct_decode).unwrap_or_default();
    if password.is_empty() {
        password = get(&params, &["password", "auth"])
            .unwrap_or("")
            .to_string();
    }
    let mut server = Server {
        kind: ServerKind::Hysteria2,
        host,
        port,
        password,
        name: pct_decode(raw.fragment).trim().to_string(),
        tls: true,
        ..Default::default()
    };
    server.sni = get(&params, &["sni", "peer"]).unwrap_or("").to_string();
    server.insecure = parse_bool(get(&params, &["insecure", "allowinsecure"]).unwrap_or(""));
    server.alpn = get(&params, &["alpn"]).unwrap_or("").to_string();
    server.obfs = get(&params, &["obfs"]).unwrap_or("").to_string();
    server.obfs_password = get(&params, &["obfs-password", "obfs_password", "obfspassword"])
        .unwrap_or("")
        .to_string();
    if server.obfs.eq_ignore_ascii_case("none") {
        server.obfs.clear();
    }
    Some(server).filter(Server::is_valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_subscription_responses_over_size_limit() {
        let body = std::io::Cursor::new(vec![b'x'; MAX_SUBSCRIPTION_BYTES as usize + 1]);
        let error = read_limited(body).unwrap_err();
        assert!(error.contains("слишком большой"));
    }

    fn b64(text: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
    }

    #[test]
    fn parses_vless_reality_vision() {
        let link = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=tcp&security=reality&sni=example.com&fp=chrome&pbk=Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw&sid=6ba85179e30d4fc2&flow=xtls-rprx-vision#%D0%A1%D0%B5%D1%80%D0%B2%D0%B5%D1%80%20EU";
        let servers = parse_subscription_body(link).unwrap();
        assert_eq!(servers.len(), 1);
        let s = &servers[0];
        assert_eq!(s.id, 1);
        assert_eq!(s.name, "Сервер EU");
        assert_eq!(s.kind, ServerKind::Vless);
        assert_eq!(s.host, "203.0.113.10");
        assert_eq!(s.port, 443);
        assert_eq!(s.uuid, "11111111-2222-3333-4444-555555555555");
        assert_eq!(s.flow, "xtls-rprx-vision");
        assert!(s.tls && s.reality);
        assert_eq!(s.sni, "example.com");
        assert_eq!(s.fingerprint, "chrome");
        assert_eq!(s.public_key, "Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw");
        assert_eq!(s.short_id, "6ba85179e30d4fc2");
        assert_eq!(s.transport, Transport::Tcp);
        assert!(s.is_valid());
    }

    #[test]
    fn parses_vless_ws_tls_and_transports() {
        let link = "vless://11111111-2222-3333-4444-555555555555@[2001:db8::1]:8443?type=ws&security=tls&sni=cdn.example.com&host=cdn.example.com&path=%2Fws%3Fed%3D2048&alpn=h2%2Chttp%2F1.1&allowInsecure=1#WS";
        let s = &parse_subscription_body(link).unwrap()[0];
        assert_eq!(s.host, "2001:db8::1");
        assert_eq!(s.port, 8443);
        assert_eq!(s.transport, Transport::Ws);
        assert!(s.tls && !s.reality);
        assert_eq!(s.host_header, "cdn.example.com");
        assert_eq!(s.path, "/ws?ed=2048");
        assert_eq!(s.alpn, "h2,http/1.1");
        assert!(s.insecure);
        assert_eq!(s.address(), "[2001:db8::1]:8443");

        let grpc = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=grpc&security=tls&serviceName=svc#gRPC";
        let s = &parse_subscription_body(grpc).unwrap()[0];
        assert_eq!(s.transport, Transport::Grpc);
        assert_eq!(s.service_name, "svc");
        assert_eq!(s.name, "gRPC");

        let h2 = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=http&security=tls&host=example.com&path=/h2";
        let s = &parse_subscription_body(h2).unwrap()[0];
        assert_eq!(s.transport, Transport::Http);
        assert_eq!(s.path, "/h2");
    }

    #[test]
    fn parses_xhttp_links_and_params() {
        let link = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=xhttp&security=reality&sni=example.com&fp=chrome&pbk=Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw&sid=6ba85179e30d4fc2&path=%2Fxhttp&host=example.com&mode=stream-one&extra=%7B%22xPaddingBytes%22%3A%22100-1000%22%7D#XHTTP";
        let s = &parse_subscription_body(link).unwrap()[0];
        assert_eq!(s.transport, Transport::Xhttp);
        assert_eq!(s.path, "/xhttp");
        assert_eq!(s.host_header, "example.com");
        assert_eq!(s.xhttp_mode, "stream-one");
        assert_eq!(s.xhttp_extra, r#"{"xPaddingBytes":"100-1000"}"#);
        assert!(s.reality);
        assert_eq!(s.sni, "example.com");

        let split = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?type=splithttp&path=%2Fsplit#Split";
        let s = &parse_subscription_body(split).unwrap()[0];
        assert_eq!(s.transport, Transport::Xhttp);
        assert_eq!(s.path, "/split");
    }

    #[test]
    fn parses_vmess_json_and_uri() {
        let json = r#"{"v":"2","ps":"VMess DE","add":"203.0.113.20","port":"443","id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","aid":"0","scy":"auto","net":"ws","host":"vm.example.com","path":"/vm","tls":"tls","sni":"vm.example.com","alpn":"h2"}"#;
        let link = format!("vmess://{}", b64(json));
        let s = &parse_subscription_body(&link).unwrap()[0];
        assert_eq!(s.kind, ServerKind::Vmess);
        assert_eq!(s.name, "VMess DE");
        assert_eq!(s.host, "203.0.113.20");
        assert_eq!(s.port, 443);
        assert_eq!(s.uuid, "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
        assert_eq!(s.transport, Transport::Ws);
        assert_eq!(s.host_header, "vm.example.com");
        assert_eq!(s.path, "/vm");
        assert!(s.tls);
        assert_eq!(s.sni, "vm.example.com");
        assert_eq!(s.alpn, "h2");

        let uri = "vmess://aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee@203.0.113.21:80?type=tcp&security=none&aid=0&encryption=auto#URI";
        let s = &parse_subscription_body(uri).unwrap()[0];
        assert_eq!(s.host, "203.0.113.21");
        assert_eq!(s.port, 80);
        assert!(!s.tls);
        assert_eq!(s.name, "URI");
    }

    #[test]
    fn parses_trojan_ss_hysteria2() {
        let trojan = "trojan://s3cret-pw@203.0.113.30:443?type=ws&path=%2Ftr&host=tr.example.com&sni=tr.example.com&allowInsecure=0#Trojan";
        let s = &parse_subscription_body(trojan).unwrap()[0];
        assert_eq!(s.kind, ServerKind::Trojan);
        assert_eq!(s.password, "s3cret-pw");
        assert!(s.tls);
        assert_eq!(s.transport, Transport::Ws);
        assert_eq!(s.path, "/tr");
        assert_eq!(s.host_header, "tr.example.com");

        let ss_user = b64("aes-256-gcm:pa:ss");
        let ss = format!("ss://{ss_user}@203.0.113.40:8388#SS%20SIP002");
        let s = &parse_subscription_body(&ss).unwrap()[0];
        assert_eq!(s.kind, ServerKind::Shadowsocks);
        assert_eq!(s.method, "aes-256-gcm");
        assert_eq!(s.password, "pa:ss");
        assert_eq!(s.name, "SS SIP002");
        assert_eq!(s.host, "203.0.113.40");
        assert_eq!(s.port, 8388);

        let legacy = format!(
            "ss://{}#Legacy",
            b64("chacha20-ietf-poly1305:pw@203.0.113.41:8388")
        );
        let s = &parse_subscription_body(&legacy).unwrap()[0];
        assert_eq!(s.method, "chacha20-ietf-poly1305");
        assert_eq!(s.password, "pw");
        assert_eq!(s.host, "203.0.113.41");
        assert_eq!(s.name, "Legacy");

        let hy2 = "hysteria2://pw@203.0.113.50:443?sni=hy.example.com&insecure=1&obfs=salamander&obfs-password=obfs-pw&alpn=h3#Hy2";
        let s = &parse_subscription_body(hy2).unwrap()[0];
        assert_eq!(s.kind, ServerKind::Hysteria2);
        assert_eq!(s.password, "pw");
        assert!(s.tls);
        assert_eq!(s.sni, "hy.example.com");
        assert!(s.insecure);
        assert_eq!(s.obfs, "salamander");
        assert_eq!(s.obfs_password, "obfs-pw");
        assert_eq!(s.alpn, "h3");
    }

    #[test]
    fn parses_base64_subscription_and_skips_bad_lines() {
        let body = [
            "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?security=tls#One",
            "not a link",
            "trojan://pw@203.0.113.30:443#Two",
        ]
        .join("\n");
        let encoded = b64(&body);
        let servers = parse_subscription_body(&encoded).unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!((servers[0].id, servers[0].name.as_str()), (1, "One"));
        assert_eq!((servers[1].id, servers[1].name.as_str()), (2, "Two"));

        // URL-safe base64 without padding also works.
        let urlsafe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(body.as_bytes());
        let servers = parse_subscription_body(&urlsafe).unwrap();
        assert_eq!(servers.len(), 2);

        assert!(parse_subscription_body("").is_err());
        assert!(parse_subscription_body("hello world").is_err());
        assert!(parse_subscription_body("vless://broken").is_err());
    }

    #[test]
    fn unnamed_servers_get_readable_names() {
        let body = "vless://11111111-2222-3333-4444-555555555555@203.0.113.10:443?security=tls\ntrojan://pw@203.0.113.30:443";
        let servers = parse_subscription_body(body).unwrap();
        assert_eq!(servers[0].name, "VLESS 203.0.113.10:443");
        assert_eq!(servers[1].name, "Trojan 203.0.113.30:443");
    }

    #[test]
    fn parses_xray_json_config_array() {
        let body = r#"[
            {
                "remarks": "Франкфурт",
                "outbounds": [
                    {"tag": "direct", "protocol": "freedom", "settings": {}},
                    {
                        "tag": "proxy",
                        "protocol": "vless",
                        "settings": {
                            "vnext": [{
                                "address": "203.0.113.60",
                                "port": 443,
                                "users": [{
                                    "id": "11111111-2222-3333-4444-555555555555",
                                    "encryption": "none",
                                    "flow": "xtls-rprx-vision"
                                }]
                            }]
                        },
                        "streamSettings": {
                            "network": "tcp",
                            "security": "reality",
                            "realitySettings": {
                                "serverName": "reality.example.com",
                                "publicKey": "Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw",
                                "shortId": "6ba85179e30d4fc2",
                                "fingerprint": "chrome",
                                "spiderX": "/"
                            }
                        }
                    }
                ]
            },
            {
                "remarks": "Амстердам",
                "outbounds": [{
                    "tag": "proxy",
                    "protocol": "trojan",
                    "settings": {
                        "servers": [{
                            "address": "203.0.113.61",
                            "port": 8443,
                            "password": "pw-tr"
                        }]
                    },
                    "streamSettings": {
                        "network": "ws",
                        "security": "tls",
                        "tlsSettings": {
                            "serverName": "tr.example.com",
                            "alpn": ["h2", "http/1.1"],
                            "allowInsecure": true
                        },
                        "wsSettings": {
                            "path": "/tr",
                            "headers": {"Host": "cdn.example.com"}
                        }
                    }
                }]
            }
        ]"#;
        let servers = parse_subscription_body(body).unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!((servers[0].id, servers[1].id), (1, 2));

        let v = &servers[0];
        assert_eq!(v.name, "Франкфурт");
        assert_eq!(v.kind, ServerKind::Vless);
        assert_eq!(v.host, "203.0.113.60");
        assert_eq!(v.port, 443);
        assert_eq!(v.uuid, "11111111-2222-3333-4444-555555555555");
        assert_eq!(v.flow, "xtls-rprx-vision");
        assert_eq!(v.transport, Transport::Tcp);
        assert!(v.tls && v.reality);
        assert_eq!(v.sni, "reality.example.com");
        assert_eq!(v.public_key, "Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw");
        assert_eq!(v.short_id, "6ba85179e30d4fc2");
        assert_eq!(v.fingerprint, "chrome");

        let t = &servers[1];
        assert_eq!(t.name, "Амстердам");
        assert_eq!(t.kind, ServerKind::Trojan);
        assert_eq!(t.host, "203.0.113.61");
        assert_eq!(t.port, 8443);
        assert_eq!(t.password, "pw-tr");
        assert_eq!(t.transport, Transport::Ws);
        assert!(t.tls && !t.reality);
        assert_eq!(t.sni, "tr.example.com");
        assert_eq!(t.alpn, "h2,http/1.1");
        assert!(t.insecure);
        assert_eq!(t.path, "/tr");
        assert_eq!(t.host_header, "cdn.example.com");
    }

    #[test]
    fn parses_xray_json_shadowsocks_and_xhttp() {
        let body = r#"[{
            "remarks": "SS XHTTP",
            "outbounds": [{
                "protocol": "shadowsocks",
                "settings": {
                    "servers": [{
                        "address": "203.0.113.62",
                        "port": 8388,
                        "method": "chacha20-ietf-poly1305",
                        "password": "ss-pw"
                    }]
                },
                "streamSettings": {
                    "network": "xhttp",
                    "security": "tls",
                    "tlsSettings": {"serverName": "x.example.com"},
                    "xhttpSettings": {
                        "path": "/x",
                        "host": "cdn.example.com",
                        "mode": "packet-up",
                        "extra": {"xPaddingBytes": "100-1000"}
                    }
                }
            }]
        }]"#;
        let servers = parse_subscription_body(body).unwrap();
        assert_eq!(servers.len(), 1);
        let s = &servers[0];
        assert_eq!(s.kind, ServerKind::Shadowsocks);
        assert_eq!(s.method, "chacha20-ietf-poly1305");
        assert_eq!(s.password, "ss-pw");
        assert_eq!(s.host, "203.0.113.62");
        assert_eq!(s.port, 8388);
        assert_eq!(s.transport, Transport::Xhttp);
        assert!(s.tls);
        assert_eq!(s.sni, "x.example.com");
        assert_eq!(s.path, "/x");
        assert_eq!(s.host_header, "cdn.example.com");
        assert_eq!(s.xhttp_mode, "packet-up");
        assert_eq!(s.xhttp_extra, r#"{"xPaddingBytes":"100-1000"}"#);
        assert_eq!(s.name, "SS XHTTP");
    }

    #[test]
    fn parses_singbox_json_config() {
        let body = r#"{
            "remarks": "Мой VPN",
            "outbounds": [
                {"type": "selector", "tag": "select", "outbounds": ["proxy"]},
                {
                    "type": "vless",
                    "tag": "proxy",
                    "server": "203.0.113.70",
                    "server_port": 8443,
                    "uuid": "11111111-2222-3333-4444-555555555555",
                    "flow": "xtls-rprx-vision",
                    "tls": {
                        "enabled": true,
                        "server_name": "sb.example.com",
                        "utls": {"enabled": true, "fingerprint": "chrome"},
                        "reality": {
                            "enabled": true,
                            "public_key": "Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw",
                            "short_id": "abcd"
                        }
                    },
                    "transport": {"type": "grpc", "service_name": "svc-grpc"}
                },
                {
                    "type": "hysteria2",
                    "tag": "hy",
                    "server": "203.0.113.71",
                    "server_port": 443,
                    "password": "hy-pw",
                    "obfs": {"type": "salamander", "password": "obfs-pw"},
                    "tls": {
                        "enabled": true,
                        "server_name": "hy.example.com",
                        "insecure": true
                    }
                }
            ]
        }"#;
        let servers = parse_subscription_body(body).unwrap();
        assert_eq!(servers.len(), 2);
        let v = &servers[0];
        assert_eq!(v.name, "Мой VPN");
        assert_eq!(v.kind, ServerKind::Vless);
        assert_eq!(v.host, "203.0.113.70");
        assert_eq!(v.port, 8443);
        assert_eq!(v.uuid, "11111111-2222-3333-4444-555555555555");
        assert_eq!(v.flow, "xtls-rprx-vision");
        assert_eq!(v.transport, Transport::Grpc);
        assert_eq!(v.service_name, "svc-grpc");
        assert!(v.tls && v.reality);
        assert_eq!(v.sni, "sb.example.com");
        assert_eq!(v.fingerprint, "chrome");
        assert_eq!(v.public_key, "Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw");
        assert_eq!(v.short_id, "abcd");

        let h = &servers[1];
        assert_eq!(h.name, "Мой VPN · hy");
        assert_eq!(h.kind, ServerKind::Hysteria2);
        assert_eq!(h.host, "203.0.113.71");
        assert_eq!(h.port, 443);
        assert_eq!(h.password, "hy-pw");
        assert!(h.tls);
        assert_eq!(h.sni, "hy.example.com");
        assert!(h.insecure);
        assert_eq!(h.obfs, "salamander");
        assert_eq!(h.obfs_password, "obfs-pw");
    }

    #[test]
    fn rejects_placeholder_json_and_links() {
        let body = r#"[{
            "remarks": "Тарифы на подключение, писать https://t.me/paralichevsky",
            "outbounds": [
                {"tag": "direct", "protocol": "freedom", "settings": {}},
                {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                        "vnext": [{
                            "address": "0.0.0.0",
                            "port": 1,
                            "users": [{
                                "id": "00000000-0000-0000-0000-000000000000",
                                "encryption": "none",
                                "flow": ""
                            }]
                        }]
                    },
                    "streamSettings": {"network": "tcp", "security": "none"}
                }
            ]
        }]"#;
        let err = parse_subscription_body(body).unwrap_err();
        assert!(err.contains("заглушк"), "{err}");

        let link =
            "vless://00000000-0000-0000-0000-000000000000@0.0.0.0:1?type=tcp&security=none#Шаблон";
        assert!(parse_subscription_body(link).is_err());

        let placeholder = Server {
            kind: ServerKind::Vless,
            host: "0.0.0.0".into(),
            port: 1,
            uuid: "00000000-0000-0000-0000-000000000000".into(),
            ..Default::default()
        };
        assert!(placeholder.is_placeholder());
        assert!(!placeholder.is_valid());

        let zero_id = Server {
            kind: ServerKind::Vless,
            host: "203.0.113.10".into(),
            port: 443,
            uuid: "00000000-0000-0000-0000-000000000000".into(),
            ..Default::default()
        };
        assert!(!zero_id.is_valid());
    }

    #[test]
    fn parses_base64_wrapped_xray_json() {
        let json = r#"{"remarks":"Base64 JSON","outbounds":[{"protocol":"trojan","settings":{"servers":[{"address":"203.0.113.80","port":443,"password":"pw"}]},"streamSettings":{"network":"tcp","security":"tls"}}]}"#;
        let servers = parse_subscription_body(&b64(json)).unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].name, "Base64 JSON");
        assert_eq!(servers[0].kind, ServerKind::Trojan);
        assert!(servers[0].tls);
    }
}

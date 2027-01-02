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

include!("subscription_parse.rs");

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

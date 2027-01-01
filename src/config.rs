//! Engine configuration generation for sing-box and Xray.

use std::net::{IpAddr, ToSocketAddrs};

use serde_json::{Map, Value, json};

use crate::i18n::{self, tr};
use crate::state::{ConnectionPrefs, DnsMode, Engine, Server, ServerKind, SplitMode, Transport};

/// Name of the TUN interface created by both engines.
pub const TUN_NAME: &str = "mecta0";
/// IPv4 address of the TUN interface.
pub const TUN_ADDRESS_V4: &str = "172.19.0.1/30";
/// IPv6 address of the TUN interface.
pub const TUN_ADDRESS_V6: &str = "fdfe:dcba:9876::1/126";
/// TUN MTU.
pub const TUN_MTU: u16 = 1500;

/// Replaces a domain server address with its resolved IP so the engine never
/// has to resolve its uplink while the TUN default route is in place. The
/// original host name is kept for TLS SNI and Host headers.
pub fn resolve_server(server: &Server) -> Result<Server, String> {
    if server.host.parse::<IpAddr>().is_ok() {
        return Ok(server.clone());
    }
    let host = server.host.trim();
    if host.is_empty() {
        return Err(tr(
            "У сервера не указан адрес",
            "Server address is not specified",
        )
        .into());
    }
    let addrs = (host, server.port).to_socket_addrs().map_err(|err| {
        if i18n::is_english() {
            format!("Could not resolve server address \"{}\": {err}", host)
        } else {
            format!("Не удалось определить адрес сервера «{}»: {err}", host)
        }
    })?;
    let mut ipv4 = None;
    let mut any = None;
    for addr in addrs {
        match addr.ip() {
            IpAddr::V4(ip) => {
                ipv4 = Some(IpAddr::V4(ip));
                break;
            }
            IpAddr::V6(ip) => {
                if any.is_none() {
                    any = Some(IpAddr::V6(ip));
                }
            }
        }
    }
    let ip = ipv4.or(any).ok_or_else(|| {
        if i18n::is_english() {
            format!("Could not resolve server address \"{}\"", host)
        } else {
            format!("Не удалось определить адрес сервера «{}»", host)
        }
    })?;
    let mut resolved = server.clone();
    if resolved.sni.trim().is_empty() {
        resolved.sni = host.to_string();
    }
    if resolved.host_header.trim().is_empty() {
        resolved.host_header = host.to_string();
    }
    resolved.host = ip.to_string();
    Ok(resolved)
}

/// Builds the engine configuration for `server` and `prefs`.
pub fn generate_config(server: &Server, prefs: &ConnectionPrefs) -> Result<Value, String> {
    if !server.is_valid() {
        return Err(tr(
            "В выбранном сервере не хватает обязательных данных",
            "The selected server is missing required data",
        )
        .into());
    }
    if server.reality && server.public_key.trim().is_empty() {
        return Err(tr(
            "В ссылке Reality не указан публичный ключ (pbk)",
            "The Reality link does not specify a public key (pbk)",
        )
        .into());
    }
    if prefs.mode.has_proxy() && prefs.port == u16::MAX {
        return Err(tr(
            "Порт локального прокси выходит за допустимый диапазон",
            "Local proxy port is out of the allowed range",
        )
        .into());
    }
    if prefs.dns == DnsMode::Custom
        && prefs.mode.uses_tun()
        && prefs.dns_custom.trim().parse::<IpAddr>().is_err()
    {
        return Err(tr(
            "Укажите IP-адрес DNS-сервера, например 1.1.1.1",
            "Specify the DNS server IP address, for example 1.1.1.1",
        )
        .into());
    }
    match prefs.engine {
        Engine::SingBox => sing_box_config(server, prefs),
        Engine::Xray => xray_config(server, prefs),
    }
}

fn split_alpn(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn effective_sni(server: &Server) -> String {
    if !server.sni.trim().is_empty() {
        server.sni.trim().to_string()
    } else if !server.host_header.trim().is_empty() {
        server.host_header.trim().to_string()
    } else {
        server.host.clone()
    }
}

fn non_empty_path(path: &str) -> String {
    if path.trim().is_empty() {
        "/".into()
    } else {
        path.to_string()
    }
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !value.is_empty() && !list.iter().any(|old| old.eq_ignore_ascii_case(&value)) {
        list.push(value);
    }
}

fn strip_exe(name: &str) -> &str {
    let Some(suffix) = name.get(name.len().saturating_sub(4)..) else {
        return name;
    };
    if name.len() > 4 && suffix.eq_ignore_ascii_case(".exe") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn split_clean(target: &str) -> &str {
    target.trim().trim_matches('"').trim_matches('\'').trim()
}

/// Process patterns understood by Xray's `process` rule: bare names (without
/// `.exe`) or absolute paths with forward slashes. Works on Linux and Windows.
fn split_xray_patterns(prefs: &ConnectionPrefs) -> Vec<String> {
    let mut out = Vec::new();
    if !prefs.split.is_active() {
        return out;
    }
    for app in &prefs.split.apps {
        let raw = split_clean(&app.target);
        if raw.is_empty() {
            continue;
        }
        if raw.contains('/') || raw.contains('\\') {
            push_unique(&mut out, raw.replace('\\', "/"));
        } else {
            push_unique(&mut out, strip_exe(raw).to_string());
        }
    }
    out
}

/// Process names and paths for sing-box. On Windows both slash variants are
/// included so paths typed with either separator match the running process.
fn split_sing_box_patterns(prefs: &ConnectionPrefs) -> (Vec<String>, Vec<String>) {
    let mut names = Vec::new();
    let mut paths = Vec::new();
    if !prefs.split.is_active() {
        return (names, paths);
    }
    for app in &prefs.split.apps {
        let raw = split_clean(&app.target);
        if raw.is_empty() {
            continue;
        }
        if raw.contains('/') || raw.contains('\\') {
            let slash = raw.replace('\\', "/");
            if cfg!(windows) {
                push_unique(&mut paths, slash.replace('/', "\\"));
                push_unique(&mut paths, slash);
            } else {
                push_unique(&mut paths, raw.to_string());
            }
        } else {
            let stripped = strip_exe(raw);
            push_unique(&mut names, raw.to_string());
            if stripped != raw {
                push_unique(&mut names, stripped.to_string());
            } else if cfg!(windows) {
                push_unique(&mut names, format!("{raw}.exe"));
            }
        }
    }
    (names, paths)
}

// ---------------------------------------------------------------------------
// Xray
// ---------------------------------------------------------------------------

fn xray_network(transport: Transport) -> &'static str {
    match transport {
        Transport::Tcp => "tcp",
        Transport::Ws => "ws",
        Transport::Grpc => "grpc",
        // Modern Xray removed the old HTTP/2 transport and replaced it with
        // XHTTP, so old `type=http` links are emitted as XHTTP as well.
        Transport::Http | Transport::Xhttp => "xhttp",
        Transport::HttpUpgrade => "httpupgrade",
    }
}

fn xray_stream_settings(server: &Server) -> Result<Value, String> {
    let sni = effective_sni(server);
    let alpn = split_alpn(&server.alpn);
    let mut stream = Map::new();
    stream.insert("network".into(), json!(xray_network(server.transport)));
    let security = if server.reality {
        "reality"
    } else if server.tls {
        "tls"
    } else {
        "none"
    };
    stream.insert("security".into(), json!(security));

    if server.reality {
        if server.public_key.trim().is_empty() {
            return Err(tr(
                "В ссылке Reality не указан публичный ключ (pbk)",
                "The Reality link does not specify a public key (pbk)",
            )
            .into());
        }
        let fingerprint = if server.fingerprint.trim().is_empty() {
            "chrome"
        } else {
            server.fingerprint.trim()
        };
        let mut reality = Map::new();
        reality.insert("serverName".into(), json!(sni));
        reality.insert("fingerprint".into(), json!(fingerprint));
        reality.insert("publicKey".into(), json!(server.public_key.trim()));
        reality.insert("shortId".into(), json!(server.short_id.trim()));
        reality.insert("spiderX".into(), json!("/"));
        stream.insert("realitySettings".into(), Value::Object(reality));
    } else if server.tls {
        let mut tls = Map::new();
        tls.insert("serverName".into(), json!(sni));
        tls.insert("allowInsecure".into(), json!(server.insecure));
        if !alpn.is_empty() {
            tls.insert("alpn".into(), json!(alpn));
        }
        if !server.fingerprint.trim().is_empty() {
            tls.insert("fingerprint".into(), json!(server.fingerprint.trim()));
        }
        stream.insert("tlsSettings".into(), Value::Object(tls));
    }

    let host_header = server.host_header.trim();
    match server.transport {
        Transport::Tcp => {}
        Transport::Ws => {
            let mut ws = Map::new();
            ws.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                ws.insert("headers".into(), json!({ "Host": host_header }));
            }
            stream.insert("wsSettings".into(), Value::Object(ws));
        }
        Transport::Grpc => {
            stream.insert(
                "grpcSettings".into(),
                json!({ "serviceName": server.service_name.trim() }),
            );
        }
        Transport::Http | Transport::Xhttp => {
            let mode = match server.xhttp_mode.trim().to_ascii_lowercase().as_str() {
                "" | "auto" => "auto",
                "packet-up" => "packet-up",
                "stream-up" => "stream-up",
                "stream-one" => "stream-one",
                other => {
                    return Err(if i18n::is_english() {
                        format!(
                            "Unsupported XHTTP mode \"{other}\". Allowed values are auto, packet-up, stream-up and stream-one."
                        )
                    } else {
                        format!(
                            "Неподдерживаемый режим XHTTP «{other}». Допустимы auto, packet-up, stream-up и stream-one."
                        )
                    });
                }
            };
            let mut http = Map::new();
            http.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                http.insert("host".into(), json!(host_header));
            }
            http.insert("mode".into(), json!(mode));
            let extra = server.xhttp_extra.trim();
            if !extra.is_empty() {
                let parsed: Value = serde_json::from_str(extra).map_err(|err| {
                    if i18n::is_english() {
                        format!("Invalid XHTTP extra parameter: {err}")
                    } else {
                        format!("Некорректный параметр extra для XHTTP: {err}")
                    }
                })?;
                if !parsed.is_object() {
                    return Err(tr(
                        "Параметр extra для XHTTP должен быть JSON-объектом",
                        "XHTTP extra parameter must be a JSON object",
                    )
                    .into());
                }
                http.insert("extra".into(), parsed);
            }
            stream.insert("xhttpSettings".into(), Value::Object(http));
        }
        Transport::HttpUpgrade => {
            let mut upgrade = Map::new();
            upgrade.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                upgrade.insert("host".into(), json!(host_header));
            }
            stream.insert("httpupgradeSettings".into(), Value::Object(upgrade));
        }
    }
    Ok(Value::Object(stream))
}

fn xray_settings(server: &Server) -> Result<Value, String> {
    match server.kind {
        ServerKind::Vless => {
            let mut user = Map::new();
            user.insert("id".into(), json!(server.uuid.trim()));
            user.insert("encryption".into(), json!("none"));
            if !server.flow.trim().is_empty() {
                user.insert("flow".into(), json!(server.flow.trim()));
            }
            Ok(json!({
                "vnext": [{
                    "address": server.host,
                    "port": server.port,
                    "users": [Value::Object(user)]
                }]
            }))
        }
        ServerKind::Vmess => {
            let cipher = if server.security.trim().is_empty() {
                "auto"
            } else {
                server.security.trim()
            };
            Ok(json!({
                "vnext": [{
                    "address": server.host,
                    "port": server.port,
                    "users": [{
                        "id": server.uuid.trim(),
                        "alterId": server.alter_id,
                        "security": cipher
                    }]
                }]
            }))
        }
        ServerKind::Trojan => Ok(json!({
            "servers": [{
                "address": server.host,
                "port": server.port,
                "password": server.password
            }]
        })),
        ServerKind::Shadowsocks => Ok(json!({
            "servers": [{
                "address": server.host,
                "port": server.port,
                "method": server.method.trim(),
                "password": server.password
            }]
        })),
        ServerKind::Hysteria2 => Err(tr(
            "Движок Xray не поддерживает Hysteria2. Выберите sing-box или другой сервер.",
            "The Xray engine does not support Hysteria2. Choose sing-box or another server.",
        )
        .into()),
    }
}

fn xray_config(server: &Server, prefs: &ConnectionPrefs) -> Result<Value, String> {
    if server.kind == ServerKind::Hysteria2 {
        return Err(tr(
            "Движок Xray не поддерживает Hysteria2. Выберите sing-box или другой сервер.",
            "The Xray engine does not support Hysteria2. Choose sing-box or another server.",
        )
        .into());
    }
    let mut inbounds = Vec::new();
    if prefs.mode.uses_tun() {
        let tun_dns = prefs.dns_server();
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {
                "name": TUN_NAME,
                "mtu": TUN_MTU,
                "gateway": [TUN_ADDRESS_V4, TUN_ADDRESS_V6],
                "dns": [tun_dns],
                "autoSystemRoutingTable": ["0.0.0.0/0", "::/0"],
                "autoOutboundsInterface": "auto"
            }
        }));
    }
    if prefs.mode.has_proxy() {
        inbounds.push(json!({
            "tag": "socks-in",
            "listen": "127.0.0.1",
            "port": prefs.port,
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true }
        }));
        inbounds.push(json!({
            "tag": "http-in",
            "listen": "127.0.0.1",
            "port": prefs.port + 1,
            "protocol": "http",
            "settings": {}
        }));
    }

    let protocol = match server.kind {
        ServerKind::Vless => "vless",
        ServerKind::Vmess => "vmess",
        ServerKind::Trojan => "trojan",
        ServerKind::Shadowsocks => "shadowsocks",
        ServerKind::Hysteria2 => unreachable!("checked by xray_settings"),
    };
    let mut outbound = Map::new();
    outbound.insert("tag".into(), json!("proxy"));
    outbound.insert("protocol".into(), json!(protocol));
    outbound.insert("settings".into(), xray_settings(server)?);
    if server.kind != ServerKind::Shadowsocks {
        outbound.insert("streamSettings".into(), xray_stream_settings(server)?);
    }

    let split_active = prefs.split.is_active();
    let bypass = prefs.split.mode == SplitMode::Bypass;
    let process_patterns = split_xray_patterns(prefs);

    let mut outbounds = vec![Value::Object(outbound)];
    if split_active {
        outbounds.push(json!({
            "tag": "direct", "protocol": "freedom", "settings": {}
        }));
    }

    let mut rules = Vec::new();
    if prefs.mode.uses_tun() {
        rules.push(json!({
            "type": "field", "inboundTag": ["dns-internal"], "outboundTag": "proxy"
        }));
        rules.push(json!({
            "type": "field", "port": "53", "network": "tcp,udp",
            "inboundTag": ["tun-in"], "outboundTag": "dns-out"
        }));
    }
    if split_active && !process_patterns.is_empty() {
        rules.push(json!({
            "type": "field",
            "process": process_patterns,
            "network": "tcp,udp",
            "outboundTag": if bypass { "direct" } else { "proxy" }
        }));
    }
    rules.push(json!({
        "type": "field",
        "network": "tcp,udp",
        "outboundTag": if split_active && !bypass { "direct" } else { "proxy" }
    }));

    let mut root = json!({
        "log": { "loglevel": "warning" },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": rules
        }
    });
    if prefs.mode.uses_tun() {
        let resolver = prefs.dns_server();
        let host = if resolver.parse::<std::net::Ipv6Addr>().is_ok() {
            format!("[{resolver}]")
        } else {
            resolver
        };
        root["dns"] = json!({
            "tag": "dns-internal",
            "servers": [format!("https://{host}/dns-query")]
        });
        root["outbounds"].as_array_mut().unwrap().push(json!({
            "tag": "dns-out", "protocol": "dns", "settings": {}
        }));
    }
    Ok(root)
}

// ---------------------------------------------------------------------------
// sing-box
// ---------------------------------------------------------------------------

fn sing_box_transport(server: &Server) -> Result<Option<Value>, String> {
    let host_header = server.host_header.trim();
    match server.transport {
        Transport::Tcp => Ok(None),
        Transport::Ws => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("ws"));
            transport.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                transport.insert("headers".into(), json!({ "Host": host_header }));
            }
            Ok(Some(Value::Object(transport)))
        }
        Transport::Grpc => Ok(Some(json!({
            "type": "grpc",
            "service_name": server.service_name.trim()
        }))),
        Transport::Xhttp => Err(tr(
            "Движок sing-box не поддерживает транспорт XHTTP. Выберите Xray.",
            "The sing-box engine does not support the XHTTP transport. Choose Xray.",
        )
        .into()),
        Transport::Http => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("http"));
            transport.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                transport.insert("host".into(), json!([host_header]));
            }
            Ok(Some(Value::Object(transport)))
        }
        Transport::HttpUpgrade => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("httpupgrade"));
            transport.insert("path".into(), json!(non_empty_path(&server.path)));
            if !host_header.is_empty() {
                transport.insert("host".into(), json!(host_header));
            }
            Ok(Some(Value::Object(transport)))
        }
    }
}

fn sing_box_tls(server: &Server, force_enabled: bool) -> Result<Option<Value>, String> {
    if !server.tls && !server.reality && !force_enabled {
        return Ok(None);
    }
    let mut tls = Map::new();
    tls.insert("enabled".into(), json!(true));
    tls.insert("server_name".into(), json!(effective_sni(server)));
    if server.insecure {
        tls.insert("insecure".into(), json!(true));
    }
    let alpn = split_alpn(&server.alpn);
    if !alpn.is_empty() {
        tls.insert("alpn".into(), json!(alpn));
    }
    if server.reality {
        if server.public_key.trim().is_empty() {
            return Err(tr(
                "В ссылке Reality не указан публичный ключ (pbk)",
                "The Reality link does not specify a public key (pbk)",
            )
            .into());
        }
        let fingerprint = if server.fingerprint.trim().is_empty() {
            "chrome"
        } else {
            server.fingerprint.trim()
        };
        tls.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": fingerprint }),
        );
        tls.insert(
            "reality".into(),
            json!({
                "enabled": true,
                "public_key": server.public_key.trim(),
                "short_id": server.short_id.trim()
            }),
        );
    } else if !server.fingerprint.trim().is_empty() {
        tls.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": server.fingerprint.trim() }),
        );
    }
    Ok(Some(Value::Object(tls)))
}

fn sing_box_outbound(server: &Server) -> Result<Value, String> {
    let mut outbound = Map::new();
    outbound.insert("tag".into(), json!("proxy"));
    match server.kind {
        ServerKind::Vless => {
            outbound.insert("type".into(), json!("vless"));
            outbound.insert("server".into(), json!(server.host));
            outbound.insert("server_port".into(), json!(server.port));
            outbound.insert("uuid".into(), json!(server.uuid.trim()));
            outbound.insert("packet_encoding".into(), json!("xudp"));
            if !server.flow.trim().is_empty() {
                outbound.insert("flow".into(), json!(server.flow.trim()));
            }
            if let Some(tls) = sing_box_tls(server, false)? {
                outbound.insert("tls".into(), tls);
            }
            if let Some(transport) = sing_box_transport(server)? {
                outbound.insert("transport".into(), transport);
            }
        }
        ServerKind::Vmess => {
            outbound.insert("type".into(), json!("vmess"));
            outbound.insert("server".into(), json!(server.host));
            outbound.insert("server_port".into(), json!(server.port));
            outbound.insert("uuid".into(), json!(server.uuid.trim()));
            outbound.insert(
                "security".into(),
                json!(if server.security.trim().is_empty() {
                    "auto"
                } else {
                    server.security.trim()
                }),
            );
            outbound.insert("alter_id".into(), json!(server.alter_id));
            if let Some(tls) = sing_box_tls(server, false)? {
                outbound.insert("tls".into(), tls);
            }
            if let Some(transport) = sing_box_transport(server)? {
                outbound.insert("transport".into(), transport);
            }
        }
        ServerKind::Trojan => {
            outbound.insert("type".into(), json!("trojan"));
            outbound.insert("server".into(), json!(server.host));
            outbound.insert("server_port".into(), json!(server.port));
            outbound.insert("password".into(), json!(server.password));
            if let Some(tls) = sing_box_tls(server, true)? {
                outbound.insert("tls".into(), tls);
            }
            if let Some(transport) = sing_box_transport(server)? {
                outbound.insert("transport".into(), transport);
            }
        }
        ServerKind::Shadowsocks => {
            outbound.insert("type".into(), json!("shadowsocks"));
            outbound.insert("server".into(), json!(server.host));
            outbound.insert("server_port".into(), json!(server.port));
            outbound.insert("method".into(), json!(server.method.trim()));
            outbound.insert("password".into(), json!(server.password));
        }
        ServerKind::Hysteria2 => {
            outbound.insert("type".into(), json!("hysteria2"));
            outbound.insert("server".into(), json!(server.host));
            outbound.insert("server_port".into(), json!(server.port));
            outbound.insert("password".into(), json!(server.password));
            if !server.obfs.trim().is_empty() {
                outbound.insert(
                    "obfs".into(),
                    json!({
                        "type": server.obfs.trim(),
                        "password": server.obfs_password
                    }),
                );
            }
            if let Some(tls) = sing_box_tls(server, true)? {
                outbound.insert("tls".into(), tls);
            }
        }
    }
    Ok(Value::Object(outbound))
}

fn sing_box_config(server: &Server, prefs: &ConnectionPrefs) -> Result<Value, String> {
    let mut inbounds = Vec::new();
    if prefs.mode.uses_tun() {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": TUN_NAME,
            "address": [TUN_ADDRESS_V4, TUN_ADDRESS_V6],
            "mtu": TUN_MTU,
            "auto_route": true,
            "strict_route": false,
            "stack": "mixed"
        }));
    }
    if prefs.mode.has_proxy() {
        inbounds.push(json!({
            "type": "mixed",
            "tag": "mixed-in",
            "listen": "127.0.0.1",
            "listen_port": prefs.port
        }));
    }
    let outbound = sing_box_outbound(server)?;
    let split_active = prefs.split.is_active();
    let bypass = prefs.split.mode == SplitMode::Bypass;
    let (split_names, split_paths) = split_sing_box_patterns(prefs);
    let mut outbounds = vec![outbound];
    if split_active {
        outbounds.push(json!({ "type": "direct", "tag": "direct" }));
    }
    let mut root = Map::new();
    root.insert("log".into(), json!({ "level": "warn" }));
    root.insert("inbounds".into(), Value::Array(inbounds));
    root.insert("outbounds".into(), Value::Array(outbounds));
    if prefs.mode.uses_tun() {
        // Send DNS queries through the proxy instead of letting sing-box's
        // auto_route rule bypass them to the local resolver. The resolver is
        // picked in the profile's Pro settings.
        let dns_server = prefs.dns_server();
        root.insert(
            "dns".into(),
            json!({
                "servers": [{
                    "type": "https",
                    "tag": "dns-proxy",
                    "server": dns_server,
                    "detour": "proxy"
                }]
            }),
        );
    }
    if prefs.mode.uses_tun() || split_active {
        let mut rules = Vec::new();
        if prefs.mode.uses_tun() {
            rules.push(json!({
                "action": "hijack-dns",
                "protocol": "dns"
            }));
        }
        if split_active {
            let outbound = if bypass { "direct" } else { "proxy" };
            if !split_names.is_empty() {
                rules.push(json!({
                    "process_name": split_names,
                    "outbound": outbound
                }));
            }
            if !split_paths.is_empty() {
                rules.push(json!({
                    "process_path": split_paths,
                    "outbound": outbound
                }));
            }
        }
        let mut route = Map::new();
        if prefs.mode.uses_tun() {
            route.insert("auto_detect_interface".into(), json!(true));
            route.insert("default_domain_resolver".into(), json!("dns-proxy"));
        }
        route.insert(
            "final".into(),
            json!(if split_active && !bypass {
                "direct"
            } else {
                "proxy"
            }),
        );
        route.insert("rules".into(), Value::Array(rules));
        root.insert("route".into(), Value::Object(route));
    }
    Ok(Value::Object(root))
}

/// Checks that the proxy port (and HTTP port for Xray) is free on loopback.
/// Returns the busy port on failure.
pub fn check_proxy_ports(prefs: &ConnectionPrefs) -> Result<(), u16> {
    if !prefs.mode.has_proxy() {
        return Ok(());
    }
    if std::net::TcpListener::bind(("127.0.0.1", prefs.port)).is_err() {
        return Err(prefs.port);
    }
    if prefs.engine == Engine::Xray
        && std::net::TcpListener::bind(("127.0.0.1", prefs.port + 1)).is_err()
    {
        return Err(prefs.port + 1);
    }
    Ok(())
}

/// Short hint about where the local proxy listens.
pub fn proxy_hint(prefs: &ConnectionPrefs) -> String {
    match (prefs.mode.has_proxy(), prefs.engine) {
        (true, Engine::SingBox) => {
            if i18n::is_english() {
                format!("Local proxy: 127.0.0.1:{} (SOCKS and HTTP)", prefs.port)
            } else {
                format!("Локальный прокси: 127.0.0.1:{} (SOCKS и HTTP)", prefs.port)
            }
        }
        (true, Engine::Xray) => {
            if i18n::is_english() {
                format!(
                    "Local proxy: 127.0.0.1:{} (SOCKS) and 127.0.0.1:{} (HTTP)",
                    prefs.port,
                    prefs.port + 1
                )
            } else {
                format!(
                    "Локальный прокси: 127.0.0.1:{} (SOCKS) и 127.0.0.1:{} (HTTP)",
                    prefs.port,
                    prefs.port + 1
                )
            }
        }
        (false, _) => {
            if i18n::is_english() {
                format!("TUN interface {TUN_NAME}, local proxy is not opened")
            } else {
                format!("TUN-интерфейс {TUN_NAME}, локальный прокси не открывается")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::config_dir;
    use crate::state::{
        ConnectionMode, ConnectionPrefs, Engine, ServerKind, SplitApp, SplitMode, SplitTunnel,
        Transport,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);

    fn vless(transport: Transport) -> Server {
        Server {
            id: 1,
            name: "VLESS".into(),
            kind: ServerKind::Vless,
            host: "203.0.113.10".into(),
            port: 443,
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            flow: "xtls-rprx-vision".into(),
            transport,
            tls: true,
            reality: true,
            sni: "example.com".into(),
            fingerprint: "chrome".into(),
            public_key: "iBu-5og3eq0EeoTehqoz01PBjJhx23rjHziInCM9Jw0".into(),
            short_id: "c6c91a4bb11e741c".into(),
            ..Default::default()
        }
    }

    fn sample_servers() -> Vec<Server> {
        let mut ws = vless(Transport::Ws);
        ws.flow.clear();
        ws.reality = false;
        ws.public_key.clear();
        ws.short_id.clear();
        ws.host_header = "example.com".into();
        ws.path = "/ws".into();
        ws.alpn = "h2,http/1.1".into();

        let mut grpc = vless(Transport::Grpc);
        grpc.flow.clear();
        grpc.tls = true;
        grpc.reality = false;
        grpc.public_key.clear();
        grpc.short_id.clear();
        grpc.service_name = "svc".into();

        let mut upgrade = vless(Transport::HttpUpgrade);
        upgrade.flow.clear();
        upgrade.reality = false;
        upgrade.public_key.clear();
        upgrade.short_id.clear();
        upgrade.path = "/up".into();
        upgrade.host_header = "example.com".into();

        let mut h2 = vless(Transport::Http);
        h2.flow.clear();
        h2.reality = false;
        h2.public_key.clear();
        h2.short_id.clear();
        h2.path = "/h2".into();
        h2.host_header = "example.com".into();
        h2.alpn = "h2".into();

        let vmess = Server {
            id: 5,
            name: "VMess".into(),
            kind: ServerKind::Vmess,
            host: "203.0.113.11".into(),
            port: 443,
            uuid: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into(),
            alter_id: 0,
            security: "auto".into(),
            transport: Transport::Ws,
            path: "/vm".into(),
            host_header: "vm.example.com".into(),
            tls: true,
            sni: "vm.example.com".into(),
            ..Default::default()
        };
        let trojan = Server {
            id: 6,
            name: "Trojan".into(),
            kind: ServerKind::Trojan,
            host: "203.0.113.12".into(),
            port: 443,
            password: "trojan-pw".into(),
            transport: Transport::Grpc,
            service_name: "grpc-svc".into(),
            tls: true,
            sni: "tr.example.com".into(),
            ..Default::default()
        };
        let ss = Server {
            id: 7,
            name: "SS".into(),
            kind: ServerKind::Shadowsocks,
            host: "203.0.113.13".into(),
            port: 8388,
            method: "aes-256-gcm".into(),
            password: "ss-pw".into(),
            ..Default::default()
        };
        let hy2 = Server {
            id: 8,
            name: "Hysteria2".into(),
            kind: ServerKind::Hysteria2,
            host: "203.0.113.14".into(),
            port: 443,
            password: "hy-pw".into(),
            tls: true,
            sni: "hy.example.com".into(),
            alpn: "h3".into(),
            obfs: "salamander".into(),
            obfs_password: "obfs-pw".into(),
            ..Default::default()
        };
        vec![
            vless(Transport::Tcp),
            ws,
            grpc,
            upgrade,
            h2,
            vmess,
            trojan,
            ss,
            hy2,
        ]
    }

    fn find_bin(engine: Engine) -> Option<PathBuf> {
        let env_key = match engine {
            Engine::Xray => "MECTA_XRAY_BIN",
            Engine::SingBox => "MECTA_SINGBOX_BIN",
        };
        if let Ok(path) = std::env::var(env_key)
            && PathBuf::from(&path).is_file()
        {
            return Some(PathBuf::from(path));
        }
        let local = config_dir().join("bin").join(if cfg!(windows) {
            format!("{}.exe", engine.binary_name())
        } else {
            engine.binary_name().to_string()
        });
        if local.is_file() {
            return Some(local);
        }
        let fallback = match engine {
            Engine::Xray => "/opt/happ/bin/core/xray",
            Engine::SingBox => "/opt/happ/bin/tun/sing-box",
        };
        let path = PathBuf::from(fallback);
        path.is_file().then_some(path)
    }

    fn validate(engine: Engine, config: &Value) -> Result<(), String> {
        let Some(bin) = find_bin(engine) else {
            return Ok(());
        };
        let dir = std::env::temp_dir().join(format!("mecta-config-tests-{}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let n = NEXT_FILE.fetch_add(1, Ordering::SeqCst);
        let path = dir.join(format!("config-{n}.json"));
        fs::write(&path, serde_json::to_vec_pretty(config).unwrap())
            .map_err(|err| err.to_string())?;
        let output = match engine {
            Engine::Xray => Command::new(bin)
                .args(["run", "-test", "-c"])
                .arg(&path)
                .output(),
            Engine::SingBox => Command::new(bin).args(["check", "-c"]).arg(&path).output(),
        }
        .map_err(|err| err.to_string())?;
        let _ = fs::remove_file(&path);
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "{engine:?} rejected config:\nstdout: {}\nstderr: {}\nconfig: {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                serde_json::to_string_pretty(config).unwrap()
            ))
        }
    }

    #[test]
    fn xray_configs_pass_xray_check() {
        for server in sample_servers() {
            if server.kind == ServerKind::Hysteria2 {
                continue;
            }
            for mode in ConnectionMode::ALL {
                let prefs = ConnectionPrefs {
                    engine: Engine::Xray,
                    mode,
                    port: 17890,
                    ..ConnectionPrefs::default()
                };
                let config = generate_config(&server, &prefs).unwrap();
                validate(Engine::Xray, &config)
                    .unwrap_or_else(|err| panic!("{} {mode:?}: {err}", server.name));
            }
        }
    }

    #[test]
    fn sing_box_configs_pass_sing_box_check() {
        for server in sample_servers() {
            for mode in ConnectionMode::ALL {
                let prefs = ConnectionPrefs {
                    engine: Engine::SingBox,
                    mode,
                    port: 17890,
                    ..ConnectionPrefs::default()
                };
                let config = generate_config(&server, &prefs).unwrap();
                validate(Engine::SingBox, &config)
                    .unwrap_or_else(|err| panic!("{} {mode:?}: {err}", server.name));
            }
        }
    }

    #[test]
    fn xhttp_config_uses_xhttp_settings_and_sing_box_rejects_it() {
        let mut server = vless(Transport::Xhttp);
        server.flow.clear();
        server.reality = false;
        server.public_key.clear();
        server.short_id.clear();
        server.path = "/x".into();
        server.host_header = "example.com".into();
        server.xhttp_mode = "stream-one".into();
        server.xhttp_extra = r#"{"xPaddingBytes":"100-1000"}"#.into();

        let xray = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap();
        let stream = &xray["outbounds"][0]["streamSettings"];
        assert_eq!(stream["network"], "xhttp");
        assert_eq!(stream["xhttpSettings"]["path"], "/x");
        assert_eq!(stream["xhttpSettings"]["host"], "example.com");
        assert_eq!(stream["xhttpSettings"]["mode"], "stream-one");
        assert_eq!(
            stream["xhttpSettings"]["extra"]["xPaddingBytes"],
            "100-1000"
        );
        assert!(stream.get("httpSettings").is_none());
        validate(Engine::Xray, &xray).unwrap();

        let sing_box = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        );
        assert!(sing_box.is_err());

        // Old `type=http` links still produce valid configs for both engines.
        let mut http = server.clone();
        http.transport = Transport::Http;
        http.xhttp_mode.clear();
        http.xhttp_extra.clear();
        let xray_h2 = generate_config(
            &http,
            &ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap();
        assert_eq!(
            xray_h2["outbounds"][0]["streamSettings"]["network"],
            "xhttp"
        );
        validate(Engine::Xray, &xray_h2).unwrap();
        let sb_h2 = generate_config(
            &http,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap();
        assert_eq!(sb_h2["outbounds"][0]["transport"]["type"], "http");
        validate(Engine::SingBox, &sb_h2).unwrap();

        // An unknown XHTTP mode is reported before the engine sees it.
        server.xhttp_mode = "bogus".into();
        let err = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("XHTTP"));
    }

    #[test]
    fn tun_mode_hijacks_dns_through_proxy_for_sing_box() {
        let server = vless(Transport::Tcp);
        let tun = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                mode: ConnectionMode::Tun,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap();
        assert_eq!(tun["dns"]["servers"][0]["detour"], "proxy");
        assert_eq!(tun["route"]["default_domain_resolver"], "dns-proxy");
        assert_eq!(tun["route"]["rules"][0]["action"], "hijack-dns");
        validate(Engine::SingBox, &tun).unwrap();

        let proxy = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                mode: ConnectionMode::Proxy,
                port: 17890,
                ..ConnectionPrefs::default()
            },
        )
        .unwrap();
        assert!(proxy.get("dns").is_none());
    }

    #[test]
    fn xray_rejects_hysteria2() {
        let hy2 = sample_servers()
            .into_iter()
            .find(|s| s.kind == ServerKind::Hysteria2)
            .unwrap();
        let prefs = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Proxy,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        assert!(generate_config(&hy2, &prefs).is_err());
    }

    #[test]
    fn modes_add_and_omit_inbounds() {
        let server = vless(Transport::Tcp);
        let proxy = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Proxy,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        let tun = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Tun,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        let mixed = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Mixed,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        let x_proxy = generate_config(&server, &proxy).unwrap();
        let x_tun = generate_config(&server, &tun).unwrap();
        let x_mixed = generate_config(&server, &mixed).unwrap();
        let tags = |cfg: &Value| -> Vec<String> {
            cfg["inbounds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["tag"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(tags(&x_proxy), ["socks-in", "http-in"]);
        assert_eq!(tags(&x_tun), ["tun-in"]);
        assert_eq!(tags(&x_mixed), ["tun-in", "socks-in", "http-in"]);
        assert_eq!(x_mixed["inbounds"][0]["settings"]["name"], TUN_NAME);
        assert_eq!(x_mixed["inbounds"][1]["port"], 17890);
        assert_eq!(x_mixed["inbounds"][2]["port"], 17891);
        assert!(x_mixed["inbounds"][0]["settings"]["autoSystemRoutingTable"].is_array());

        let sb_proxy = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                ..proxy
            },
        )
        .unwrap();
        let sb_tun = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                ..tun
            },
        )
        .unwrap();
        let sb_mixed = generate_config(
            &server,
            &ConnectionPrefs {
                engine: Engine::SingBox,
                ..mixed
            },
        )
        .unwrap();
        let sb_types = |cfg: &Value| -> Vec<String> {
            cfg["inbounds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["type"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(sb_types(&sb_proxy), ["mixed"]);
        assert_eq!(sb_types(&sb_tun), ["tun"]);
        assert_eq!(sb_types(&sb_mixed), ["tun", "mixed"]);
        assert_eq!(sb_mixed["inbounds"][0]["interface_name"], TUN_NAME);
        assert_eq!(sb_mixed["inbounds"][0]["auto_route"], true);
        assert_eq!(sb_mixed["route"]["auto_detect_interface"], true);
        assert!(sb_proxy.get("route").is_none());
        assert_eq!(sb_mixed["inbounds"][1]["listen_port"], 17890);
    }

    #[test]
    fn split_process_patterns_cover_names_and_paths() {
        let prefs = ConnectionPrefs {
            split: SplitTunnel {
                enabled: true,
                mode: SplitMode::Bypass,
                apps: vec![
                    SplitApp {
                        id: 1,
                        target: "Telegram.exe".into(),
                    },
                    SplitApp {
                        id: 2,
                        target: "  \"firefox\" ".into(),
                    },
                    SplitApp {
                        id: 3,
                        target: "C:\\Program Files\\App\\app.exe".into(),
                    },
                ],
            },
            ..ConnectionPrefs::default()
        };
        let xray = split_xray_patterns(&prefs);
        assert_eq!(
            xray,
            vec![
                "Telegram".to_string(),
                "firefox".to_string(),
                "C:/Program Files/App/app.exe".to_string()
            ]
        );
        let (names, paths) = split_sing_box_patterns(&prefs);
        assert_eq!(
            names,
            vec![
                "Telegram.exe".to_string(),
                "Telegram".to_string(),
                "firefox".to_string()
            ]
        );
        if cfg!(windows) {
            assert!(paths.iter().any(|p| p == "C:\\Program Files\\App\\app.exe"));
            assert!(paths.iter().any(|p| p == "C:/Program Files/App/app.exe"));
        } else {
            assert_eq!(paths, vec!["C:\\Program Files\\App\\app.exe".to_string()]);
        }

        let mut disabled = prefs.clone();
        disabled.split.enabled = false;
        assert!(split_xray_patterns(&disabled).is_empty());
        let (names, paths) = split_sing_box_patterns(&disabled);
        assert!(names.is_empty() && paths.is_empty());
    }

    #[test]
    fn split_tunnel_routing_rules_and_engine_validation() {
        let server = vless(Transport::Tcp);
        let split = SplitTunnel {
            enabled: true,
            mode: SplitMode::Bypass,
            apps: vec![
                SplitApp {
                    id: 1,
                    target: "firefox".into(),
                },
                SplitApp {
                    id: 2,
                    target: "C:\\Tools\\app.exe".into(),
                },
            ],
        };
        for engine in [Engine::Xray, Engine::SingBox] {
            for mode in ConnectionMode::ALL {
                for split_mode in SplitMode::ALL {
                    let prefs = ConnectionPrefs {
                        engine,
                        mode,
                        port: 17890,
                        split: SplitTunnel {
                            mode: split_mode,
                            ..split.clone()
                        },
                        ..ConnectionPrefs::default()
                    };
                    let config = generate_config(&server, &prefs).unwrap();
                    validate(engine, &config)
                        .unwrap_or_else(|err| panic!("{engine:?} {mode:?} {split_mode:?}: {err}"));
                    match engine {
                        Engine::Xray => {
                            let rules = config["routing"]["rules"].as_array().unwrap();
                            let process_rule = rules
                                .iter()
                                .find(|rule| rule.get("process").is_some())
                                .expect("xray process rule");
                            assert_eq!(
                                process_rule["outboundTag"],
                                if split_mode == SplitMode::Bypass {
                                    "direct"
                                } else {
                                    "proxy"
                                }
                            );
                            assert_eq!(
                                process_rule["process"],
                                json!(["firefox", "C:/Tools/app.exe"])
                            );
                            let last = rules.last().unwrap();
                            assert_eq!(
                                last["outboundTag"],
                                if split_mode == SplitMode::Bypass {
                                    "proxy"
                                } else {
                                    "direct"
                                }
                            );
                        }
                        Engine::SingBox => {
                            let rules = config["route"]["rules"].as_array().unwrap();
                            let by_name = rules
                                .iter()
                                .find(|rule| rule.get("process_name").is_some())
                                .expect("sing-box process_name rule");
                            let by_path = rules
                                .iter()
                                .find(|rule| rule.get("process_path").is_some())
                                .expect("sing-box process_path rule");
                            let expected = if split_mode == SplitMode::Bypass {
                                "direct"
                            } else {
                                "proxy"
                            };
                            assert_eq!(by_name["outbound"], expected);
                            assert_eq!(by_path["outbound"], expected);
                            assert!(
                                by_name["process_name"]
                                    .as_array()
                                    .unwrap()
                                    .contains(&json!("firefox"))
                            );
                            assert_eq!(
                                config["route"]["final"],
                                if split_mode == SplitMode::Bypass {
                                    "proxy"
                                } else {
                                    "direct"
                                }
                            );
                        }
                    }
                }
            }
        }

        // Without split tunneling the generated routing stays as before.
        let plain = ConnectionPrefs {
            engine: Engine::SingBox,
            mode: ConnectionMode::Proxy,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        let config = generate_config(&server, &plain).unwrap();
        assert!(config.get("route").is_none());
        let xray = ConnectionPrefs {
            engine: Engine::Xray,
            mode: ConnectionMode::Proxy,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        let config = generate_config(&server, &xray).unwrap();
        assert_eq!(config["routing"]["rules"].as_array().unwrap().len(), 1);
        assert_eq!(config["outbounds"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn reality_requires_public_key() {
        let mut server = vless(Transport::Tcp);
        server.public_key.clear();
        let prefs = ConnectionPrefs {
            engine: Engine::SingBox,
            mode: ConnectionMode::Proxy,
            port: 17890,
            ..ConnectionPrefs::default()
        };
        assert!(generate_config(&server, &prefs).is_err());
    }

    #[test]
    fn resolve_server_keeps_hostname_for_tls_sni() {
        let mut server = vless(Transport::Tcp);
        server.host = "localhost".into();
        server.sni.clear();
        let resolved = resolve_server(&server).unwrap();
        assert!(resolved.host.parse::<IpAddr>().is_ok());
        assert_eq!(resolved.sni, "localhost");
        assert_eq!(resolved.host_header, "localhost");

        // IP addresses are left alone.
        let unchanged = resolve_server(&vless(Transport::Tcp)).unwrap();
        assert_eq!(unchanged, vless(Transport::Tcp));
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;
    #[test]
    fn xray_tun_routes_dns_to_proxy() {
        let server = Server {
            kind: ServerKind::Vless,
            host: "192.0.2.1".into(),
            port: 443,
            uuid: "test-id".into(),
            ..Default::default()
        };
        let prefs = ConnectionPrefs {
            engine: Engine::Xray,
            mode: crate::state::ConnectionMode::Tun,
            dns: DnsMode::Quad9,
            ..Default::default()
        };
        let config = generate_config(&server, &prefs).unwrap();
        assert_eq!(config["dns"]["servers"][0], "https://9.9.9.9/dns-query");
        assert_eq!(config["routing"]["rules"][0]["outboundTag"], "proxy");
        assert_eq!(config["routing"]["rules"][1]["outboundTag"], "dns-out");
    }
}

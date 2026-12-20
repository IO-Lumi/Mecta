//! Subscription loading: share-link parsing and HTTP download.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use serde_json::Value;

use crate::state::{Server, ServerKind, Transport};

/// Downloads or reads `source` and parses its servers.
///
/// `source` can be an HTTP(S) link to a subscription, a `file://` URL, a raw
/// share link, a block of share links or a base64-encoded list of them.
pub fn load_servers(source: &str) -> Result<Vec<Server>, String> {
    let src = source.trim();
    if src.is_empty() {
        return Err("Пустая ссылка подписки".into());
    }
    let lower = src.to_ascii_lowercase();
    let text = if lower.starts_with("http://") || lower.starts_with("https://") {
        http_get(src)?
    } else if let Some(path) = src.strip_prefix("file://") {
        std::fs::read_to_string(path).map_err(|err| format!("Не удалось прочитать файл: {err}"))?
    } else {
        src.to_string()
    };
    parse_subscription_body(&text)
}

fn http_get(url: &str) -> Result<String, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .user_agent("Mecta/1.0")
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent
        .get(url)
        .header("Accept", "*/*")
        .call()
        .map_err(map_http_error)?;
    response.body_mut().read_to_string().map_err(map_http_error)
}

fn map_http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => format!("Сервер подписки ответил ошибкой {code}"),
        ureq::Error::Timeout(_) => "Сервер подписки не ответил вовремя".into(),
        ureq::Error::HostNotFound => "Не удалось найти сервер подписки (DNS)".into(),
        ureq::Error::Io(io) => format!("Сетевая ошибка: {io}"),
        ureq::Error::BadUri(uri) => format!("Некорректная ссылка: {uri}"),
        other => format!("Ошибка загрузки: {other}"),
    }
}

/// Parses a subscription payload: raw links or a base64-wrapped link list.
pub fn parse_subscription_body(body: &str) -> Result<Vec<Server>, String> {
    let body = body.trim_start_matches('\u{feff}').trim();
    if body.is_empty() {
        return Err("Пустой ответ подписки".into());
    }
    let mut servers = parse_links(body);
    if servers.is_empty()
        && let Some(decoded) = decode_base64_text(body)
    {
        servers = parse_links(&decoded);
    }
    if servers.is_empty() {
        return Err(
            "В ответе не найдено поддерживаемых серверов (VLESS, VMess, Trojan, Shadowsocks, Hysteria2)"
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
    server.insecure = parse_bool(
        get(params, &["allowinsecure", "insecure", "skip-cert-verify"]).unwrap_or(""),
    );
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
        security: if cipher.is_empty() { "auto".into() } else { cipher },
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
    server.sni = if sni.is_empty() { json_field(obj, "peer") } else { sni };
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
    server.fingerprint = if fp.is_empty() { json_field(obj, "fingerprint") } else { fp };
    let pbk = json_field(obj, "pbk");
    server.public_key = if pbk.is_empty() { json_field(obj, "publicKey") } else { pbk };
    let sid = json_field(obj, "sid");
    server.short_id = if sid.is_empty() { json_field(obj, "shortId") } else { sid };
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
    server.security = if cipher.is_empty() { "auto".into() } else { cipher.to_string() };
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
    let (method, password, host, port) = if let Some((raw_user, after_at)) = before.rsplit_once('@') {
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
        password = get(&params, &["password", "auth"]).unwrap_or("").to_string();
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

        let legacy = format!("ss://{}#Legacy", b64("chacha20-ietf-poly1305:pw@203.0.113.41:8388"));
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
}

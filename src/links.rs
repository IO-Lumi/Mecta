//! Mecta and Incy crypt1 subscription envelopes. This is a public link
//! format, so possession of a link grants access to the wrapped URL.
//! Interoperability data and test vector from @incy/link-encoder 1.3.0
//! (Copyright 2026 INCY LLC, MIT, see assets/incy/LICENSE).

use crate::i18n::tr;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{aead, digest};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

const A: &[u8; 4096] = include_bytes!("../assets/incy/incy_assets_a.bin");
const B: &[u8; 4096] = include_bytes!("../assets/incy/incy_assets_b.bin");
const MAX_LINK: usize = 32 * 1024;
const NONCE: usize = aead::NONCE_LEN;

#[derive(Clone, Copy)]
pub enum Scheme {
    Mecta,
    Incy,
}

impl Scheme {
    fn prefix(self) -> &'static str {
        match self {
            Self::Mecta => "mecta://crypt1/",
            Self::Incy => "incy://crypt1/",
        }
    }
}

pub struct Link {
    pub url: String,
    pub name: String,
}

// Field order is part of the upstream deterministic test vector.
#[derive(Serialize, Deserialize)]
struct Message {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    n: Option<String>,
    url: String,
    v: u8,
}

fn key() -> &'static aead::LessSafeKey {
    static KEY: OnceLock<aead::LessSafeKey> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut hash = digest::Context::new(&digest::SHA256);
        hash.update(b"incydeepcrypt1v2026.06");
        hash.update(&A[1024..1056]);
        hash.update(&B[2048..2080]);
        let key = aead::UnboundKey::new(&aead::AES_256_GCM, hash.finish().as_ref())
            .expect("SHA256 provides exactly 32 bytes");
        aead::LessSafeKey::new(key)
    })
}

fn invalid() -> &'static str {
    tr(
        "Неверная или повреждённая ссылка Mecta / Incy",
        "Invalid or damaged Mecta / Incy link",
    )
}

pub fn recognized(input: &str) -> bool {
    input.trim().split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("incy") || scheme.eq_ignore_ascii_case("mecta")
    })
}

/// Return only the destination authority. Reject credentials, ambiguous
/// authorities and non-HTTP targets, including nested links and local files.
pub fn host(url: &str) -> Option<&str> {
    if url.len() > MAX_LINK
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains(['@', '%']) || authority.ends_with(':') {
        return None;
    }
    let parsed = url.parse::<ureq::http::Uri>().ok()?;
    let parts = parsed.authority()?;
    if parts.host().is_empty() || parts.as_str() != authority {
        return None;
    }
    if !authority.ends_with(']') && authority.contains(':') && parts.port_u16().is_none() {
        return None;
    }
    Some(authority)
}

fn clean_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(128)
        .collect()
}

pub fn decode(input: &str) -> Result<Option<Link>, &'static str> {
    let input = input.trim();
    if !recognized(input) {
        return Ok(None);
    }
    if input.len() > MAX_LINK {
        return Err(invalid());
    }
    let prefix = if input
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case("incy"))
    {
        Scheme::Incy
    } else {
        Scheme::Mecta
    }
    .prefix()
    .len();
    let Some((head, body)) = input.split_at_checked(prefix) else {
        return Err(invalid());
    };
    if !head.eq_ignore_ascii_case(Scheme::Mecta.prefix())
        && !head.eq_ignore_ascii_case(Scheme::Incy.prefix())
    {
        return Err(tr(
            "Поддерживаются только ссылки crypt1",
            "Only crypt1 links are supported",
        ));
    }
    let body = body.trim_end_matches('/');
    let encoded = body.trim_end_matches('=');
    if body.len() - encoded.len() > 2 {
        return Err(invalid());
    }
    let mut bytes = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| invalid())?;
    if bytes.len() <= NONCE + aead::AES_256_GCM.tag_len() {
        return Err(invalid());
    }
    let (nonce, data) = bytes.split_at_mut(NONCE);
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| invalid())?;
    let plain = key()
        .open_in_place(nonce, aead::Aad::empty(), data)
        .map_err(|_| invalid())?;
    let msg: Message = serde_json::from_slice(plain).map_err(|_| invalid())?;
    if msg.v != 1 || host(&msg.url).is_none() {
        return Err(invalid());
    }
    Ok(Some(Link {
        url: msg.url,
        name: clean_name(msg.n.as_deref().unwrap_or_default()),
    }))
}

pub fn encode(url: &str, name: &str, scheme: Scheme) -> Result<String, &'static str> {
    let mut iv = [0; NONCE];
    getrandom::fill(&mut iv)
        .map_err(|_| tr("Не удалось создать ссылку", "Could not create link"))?;
    seal(url, name, scheme, iv)
}

fn seal(url: &str, name: &str, scheme: Scheme, iv: [u8; NONCE]) -> Result<String, &'static str> {
    if host(url).is_none() {
        return Err(invalid());
    }
    let name = clean_name(name);
    let msg = Message {
        n: (!name.is_empty()).then_some(name),
        url: url.to_owned(),
        v: 1,
    };
    let mut data = serde_json::to_vec(&msg).map_err(|_| invalid())?;
    key()
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(iv),
            aead::Aad::empty(),
            &mut data,
        )
        .map_err(|_| invalid())?;
    let mut link = scheme.prefix().to_owned();
    URL_SAFE_NO_PAD.encode_string([iv.as_slice(), &data].concat(), &mut link);
    if link.len() > MAX_LINK {
        return Err(invalid());
    }
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::*;
    const VECTOR: &str = "incy://crypt1/AAECAwQFBgcICQoLNyIQL3rDwRZqnyoD8pGKSLXP6o8NdSXQVSSALNbbUyIr__tWGFUexdIfKvvmDnuDGbmBvuppfNef6aKNZUwOm4c-Sg";
    #[test]
    fn published_vector() {
        let url = "https://sub.example.com/test-vector";
        let generated = seal(
            url,
            "",
            Scheme::Incy,
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        )
        .unwrap();
        assert_eq!(generated, VECTOR);
        for input in [
            VECTOR.to_owned(),
            VECTOR.replace("incy:", "mecta:"),
            format!("{VECTOR}/"),
        ] {
            let link = decode(&input).unwrap().unwrap();
            assert_eq!(link.url, url);
            assert!(link.name.is_empty());
        }
    }

    #[test]
    fn roundtrip_names_and_fresh_nonces() {
        let url = "https://sub.example.org:9443/a?token=abc";
        for scheme in [Scheme::Mecta, Scheme::Incy] {
            let name = "Москва 🌏".repeat(32);
            let input = encode(url, &name, scheme).unwrap();
            assert!(input.starts_with(scheme.prefix()));
            assert_ne!(input, encode(url, &name, scheme).unwrap());
            let link = decode(&input).unwrap().unwrap();
            assert_eq!(link.name, name.chars().take(128).collect::<String>());
            assert_eq!(link.url, url);
            assert_eq!(host(&link.url), Some("sub.example.org:9443"));
        }
    }

    #[test]
    fn reject_invalid_targets_and_modified_links() {
        assert!(decode("vless://a").unwrap().is_none());
        for url in [
            "file:///etc/hosts",
            "https:///empty",
            "http://user@host/sub",
            "https://x:99999/",
            VECTOR,
            "https://foo\\@other/",
            "http://host/\na",
        ] {
            assert!(encode(url, "", Scheme::Mecta).is_err());
        }
        for bad in [
            "incy://crypt1/",
            "mecta://crypt2/example",
            "mecta:broken",
            "incy://crypt1/%%%",
            &VECTOR.replace("NyI", "NzI"),
            &format!("mecta://crypt1/{}", "a".repeat(MAX_LINK)),
        ] {
            assert!(decode(bad).is_err());
        }
    }
}

//! Shared stable release feed. Never trust a download URL supplied by JSON.
pub const FEED: &str = "https://api.github.com/repos/IO-Lumi/Mecta/releases";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut values = [0; 3];
    for (index, value) in values.iter_mut().enumerate() {
        let Some(part) = parts.next() else {
            return (index == 2).then_some(values);
        };
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *value = part.parse().ok()?;
    }
    parts.next().is_none().then_some(values)
}

pub fn latest(body: &str, installed: &str, asset: &str) -> Result<Option<Release>, &'static str> {
    let releases: Vec<serde_json::Value> =
        serde_json::from_str(body).map_err(|_| "invalid feed")?;
    let current = version(installed).ok_or("invalid version")?;
    let mut best = current;
    let mut found = None;
    for release in releases {
        if release["draft"] != false || release["prerelease"] != false {
            continue;
        }
        let Some(tag) = release["tag_name"].as_str() else {
            continue;
        };
        let Some(v) = version(tag) else { continue };
        if v <= best {
            continue;
        }
        let url = format!("https://github.com/IO-Lumi/Mecta/releases/download/{tag}/{asset}");
        if release["assets"].as_array().is_some_and(|list| {
            list.iter().any(|a| {
                a["name"] == asset && a["browser_download_url"] == url && a["state"] == "uploaded"
            })
        }) {
            best = v;
            found = Some(Release {
                version: tag.to_owned(),
                url,
            });
        }
    }
    Ok(found)
}

#[test]
fn filters_platform_origin_channel_and_version() {
    assert_eq!(version("1.2"), Some([1, 2, 0]));
    let asset = "Mecta-Android-arm64.apk";
    let mut rows:Vec<_>=["v1.3.0","v1.13.0","v1.4.0","v2.0.0","v3.0.0","v9.0.0/.."].iter()
        .map(|tag|serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false,
          "assets":[{"state":"uploaded","name":asset,"browser_download_url":format!("https://github.com/IO-Lumi/Mecta/releases/download/{tag}/{asset}")}]})).collect();
    rows[3]["prerelease"] = true.into();
    rows[4]["assets"][0]["browser_download_url"] = "https://example.org/app.apk".into();
    let feed = serde_json::to_string(&rows).unwrap();
    assert_eq!(
        latest(&feed, "1.2.1", asset).unwrap().unwrap().version,
        "v1.13.0"
    );
    assert_eq!(latest(&feed, "1.13.0", asset), Ok(None));
    assert_eq!(latest(&feed, "1.2.1", "other"), Ok(None));
    assert!(latest("{}", "1.2.1", asset).is_err());
}

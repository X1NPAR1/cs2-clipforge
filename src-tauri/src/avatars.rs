//! Steam avatars for the scoreboard.
//!
//! Uses the public community profile XML (no API key, no login) and caches the image in app
//! data, so each avatar is fetched once and then served locally through the asset protocol.
//! Private/unknown profiles simply have no avatar; the UI shows initials instead.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Extracts `<avatarMedium><![CDATA[url]]></avatarMedium>` from the profile XML.
fn avatar_url(xml: &str) -> Option<&str> {
    let start = xml.find("<avatarMedium><![CDATA[")? + "<avatarMedium><![CDATA[".len();
    let len = xml[start..].find("]]>")?;
    let url = &xml[start..start + len];
    // Only ever download images from Steam's own CDNs.
    let host_ok = ["https://avatars.steamstatic.com/", "https://avatars.akamai.steamstatic.com/", "https://avatars.cloudflare.steamstatic.com/", "https://steamcdn-a.akamaihd.net/"]
        .iter()
        .any(|h| url.starts_with(h));
    host_ok.then_some(url)
}

pub fn fetch(cache: &Path, ids: &[u64]) -> Vec<(u64, Option<PathBuf>)> {
    let _ = std::fs::create_dir_all(cache);
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(8))
        .build();
    ids.iter()
        .map(|&id| {
            let file = cache.join(format!("{id}.jpg"));
            let miss = cache.join(format!("{id}.none"));
            if file.is_file() {
                return (id, Some(file));
            }
            // Remember misses for a day so private profiles are not re-queried on every view.
            if miss.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(86_400)) {
                return (id, None);
            }
            let got = http.as_ref().ok().and_then(|h| {
                let xml = h.get(format!("https://steamcommunity.com/profiles/{id}/?xml=1")).send().ok()?.text().ok()?;
                let url = avatar_url(&xml)?.to_string();
                let bytes = h.get(url).send().ok()?.error_for_status().ok()?.bytes().ok()?;
                (bytes.len() < 2_000_000).then_some(bytes)
            });
            match got {
                Some(b) if std::fs::write(&file, &b).is_ok() => (id, Some(file)),
                _ => {
                    let _ = std::fs::write(&miss, "");
                    (id, None)
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_restricts_avatar_host() {
        let ok = "<profile><avatarMedium><![CDATA[https://avatars.steamstatic.com/ab_medium.jpg]]></avatarMedium></profile>";
        assert_eq!(avatar_url(ok), Some("https://avatars.steamstatic.com/ab_medium.jpg"));
        let evil = "<avatarMedium><![CDATA[https://evil.example/x.jpg]]></avatarMedium>";
        assert_eq!(avatar_url(evil), None);
        assert_eq!(avatar_url("<error>private</error>"), None);
    }
}

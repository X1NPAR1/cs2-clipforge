//! Per-match player and team metadata for the broadcast HUD: display names, countries and
//! team logos. Stored as JSON in app data (`meta/<match id>.json`), filled from HLTV (the
//! page the user opens in the in-app browser), FACEIT (Data API) or Steam profiles.

use clipforge_domain::SteamId;
use include_dir::{include_dir, Dir};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

static FLAGS: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/flags");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MatchMeta {
    /// steamid (as string) → display name.
    #[serde(default)]
    pub names: HashMap<String, String>,
    /// steamid → ISO country code (lower case).
    #[serde(default)]
    pub countries: HashMap<String, String>,
    /// team name → logo file in `meta/logos`.
    #[serde(default)]
    pub logos: HashMap<String, String>,
    /// steamid → player photo file in `meta/photos`.
    #[serde(default)]
    pub photos: HashMap<String, String>,
    /// Where the data came from: "hltv", "faceit", "steam".
    #[serde(default)]
    pub source: String,
}

fn dir(app_data: &Path) -> PathBuf {
    app_data.join("meta")
}

fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() < 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn load(app_data: &Path, match_id: &str) -> MatchMeta {
    if !safe(match_id) {
        return MatchMeta::default();
    }
    std::fs::read(dir(app_data).join(format!("{match_id}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(app_data: &Path, match_id: &str, m: &MatchMeta) -> std::io::Result<()> {
    if !safe(match_id) {
        return Err(std::io::Error::other("bad id"));
    }
    std::fs::create_dir_all(dir(app_data))?;
    std::fs::write(dir(app_data).join(format!("{match_id}.json")), serde_json::to_vec_pretty(m).unwrap_or_default())
}

pub fn names(app_data: &Path, match_id: &str) -> HashMap<SteamId, String> {
    load(app_data, match_id).names.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect()
}

pub fn countries(app_data: &Path, match_id: &str) -> HashMap<SteamId, String> {
    load(app_data, match_id).countries.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.to_lowercase()))).filter(|(_, v)| FLAGS.get_file(format!("{v}.svg")).is_some()).collect()
}

/// Decodes a logo file (PNG or SVG) into a square RGBA image.
pub fn decode_logo(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32)> {
    use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};
    let mut out = Pixmap::new(size, size)?;
    if let Ok(img) = image::load_from_memory(bytes) {
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        let mut src = Pixmap::new(w, h)?;
        for (d, s) in src.data_mut().chunks_exact_mut(4).zip(img.as_raw().chunks_exact(4)) {
            let a = s[3] as u16;
            d.copy_from_slice(&[(s[0] as u16 * a / 255) as u8, (s[1] as u16 * a / 255) as u8, (s[2] as u16 * a / 255) as u8, s[3]]);
        }
        let sc = size as f32 / w.max(h) as f32;
        let (ox, oy) = ((size as f32 - w as f32 * sc) / 2.0, (size as f32 - h as f32 * sc) / 2.0);
        let paint = PixmapPaint { quality: resvg::tiny_skia::FilterQuality::Bicubic, ..Default::default() };
        out.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_row(sc, 0.0, 0.0, sc, ox, oy), None);
    } else {
        let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default()).ok()?;
        let s = tree.size();
        let sc = size as f32 / s.width().max(s.height());
        let (ox, oy) = ((size as f32 - s.width() * sc) / 2.0, (size as f32 - s.height() * sc) / 2.0);
        resvg::render(&tree, Transform::from_row(sc, 0.0, 0.0, sc, ox, oy), &mut out.as_mut());
    }
    // Back to straight alpha (the HUD converts again when drawing).
    let mut d = out.take();
    for p in d.chunks_exact_mut(4) {
        let a = p[3] as u16;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = (*c as u16 * 255 / a).min(255) as u8;
            }
        }
    }
    Some((d, size))
}

pub fn logos(app_data: &Path, match_id: &str) -> HashMap<String, (Vec<u8>, u32)> {
    let m = load(app_data, match_id);
    m.logos
        .into_iter()
        .filter_map(|(team, file)| {
            let p = dir(app_data).join("logos").join(Path::new(&file).file_name()?);
            Some((team, decode_logo(&std::fs::read(p).ok()?, 256)?))
        })
        .collect()
}

pub fn photos(app_data: &Path, match_id: &str) -> HashMap<SteamId, (Vec<u8>, u32)> {
    load(app_data, match_id)
        .photos
        .into_iter()
        .filter_map(|(sid, file)| {
            let p = dir(app_data).join("photos").join(Path::new(&file).file_name()?);
            Some((sid.parse().ok()?, decode_logo(&std::fs::read(p).ok()?, 256)?))
        })
        .collect()
}

/// All bundled flags (flag-icons, MIT), rendered at 4:3, 60 px high.
pub fn flags() -> HashMap<String, (Vec<u8>, u32, u32)> {
    let mut out = HashMap::new();
    for f in FLAGS.files() {
        let Some(cc) = f.path().file_stem().and_then(|s| s.to_str()) else { continue };
        if f.path().extension().and_then(|e| e.to_str()) != Some("svg") {
            continue;
        }
        out.insert(cc.to_string(), f.contents());
    }
    out.into_iter()
        .filter_map(|(cc, bytes)| {
            let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default()).ok()?;
            let (w, h) = (80u32, 60u32);
            let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
            let s = tree.size();
            resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()), &mut pm.as_mut());
            Some((cc, (pm.take(), w, h)))
        })
        .collect()
}

/// Country name (as Steam or HLTV writes it) → ISO code from the bundled list.
pub fn code_for_country(name: &str) -> Option<String> {
    let names: HashMap<String, String> = serde_json::from_slice(FLAGS.get_file("names.json")?.contents()).ok()?;
    let n = name.trim().to_lowercase();
    let alias = match n.as_str() {
        "russian federation" => "russia",
        "united states of america" | "usa" => "united states",
        "uk" | "great britain" => "united kingdom",
        "czech republic" => "czechia",
        "turkey" | "türkiye" => "turkey",
        "korea, republic of" | "south korea" => "south korea",
        _ => n.as_str(),
    }
    .to_string();
    names.iter().find(|(_, v)| v.to_lowercase() == alias || v.to_lowercase().contains(&alias)).map(|(k, _)| k.clone())
}

/// Normalised name for matching demo names with HLTV/FACEIT nicks.
pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Steam profile country (public profile XML, `<location>`); `None` when hidden or missing.
pub fn steam_country(id: SteamId) -> Option<String> {
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .ok()?;
    let xml = http.get(format!("https://steamcommunity.com/profiles/{id}/?xml=1")).send().ok()?.text().ok()?;
    let start = xml.find("<location><![CDATA[")? + "<location><![CDATA[".len();
    let len = xml[start..].find("]]>")?;
    let loc = &xml[start..start + len];
    code_for_country(loc.rsplit(',').next()?)
}

/// Fills countries (and FACEIT nicknames) for every player that has none yet.
pub fn fill_auto(app_data: &Path, match_id: &str, source: &str, players: &[(SteamId, String)]) -> MatchMeta {
    let mut m = load(app_data, match_id);
    for (sid, _) in players {
        let key = sid.to_string();
        if m.countries.contains_key(&key) && (source != "faceit" || m.names.contains_key(&key)) {
            continue;
        }
        if source == "faceit" {
            if let Some((nick, cc)) = crate::integrations::player_by_steam(*sid) {
                m.names.insert(key.clone(), nick);
                if let Some(cc) = cc {
                    m.countries.insert(key, cc.to_lowercase());
                }
                continue;
            }
        }
        if let Some(cc) = steam_country(*sid) {
            m.countries.insert(key, cc);
        }
    }
    if m.source.is_empty() {
        m.source = source.into();
    }
    let _ = save(app_data, match_id, &m);
    m
}

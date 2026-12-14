//! FACEIT and Steam demo sources.
//!
//! FACEIT: official Data API (match history + match details) with the user's own API key,
//! kept in Windows Credential Manager. Demos are fetched through the Downloads API
//! (signed URL); when the key has no Downloads access, the public `demo_url` is tried directly.
//! FACEIT serves `.dem.gz` or `.dem.zst`; both are decompressed before import.
//!
//! Steam: Valve offers no public API that returns matchmaking demo files (they come from the
//! Game Coordinator), so we list demos CS2 itself downloaded (`csgo/replays`, `csgo/*.dem`).

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SERVICE: &str = "CS2 ClipForge";
const KEY_USER: &str = "faceit-api-key";
const API: &str = "https://open.faceit.com/data/v4";
const MAX_DEMO: u64 = 1_500 * 1024 * 1024;

fn entry() -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, KEY_USER).map_err(|e| AppError::user(format!("Credential Manager unavailable: {e}")))
}

pub fn set_key(key: &str) -> AppResult<()> {
    let key = key.trim();
    if key.is_empty() {
        let _ = entry()?.delete_credential();
        return Ok(());
    }
    if key.len() > 100 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::user("That does not look like a FACEIT API key."));
    }
    entry()?.set_password(key).map_err(|e| AppError::user(format!("Could not save the key: {e}")))
}

pub fn has_key() -> bool {
    entry().ok().and_then(|e| e.get_password().ok()).is_some()
}

fn key() -> AppResult<String> {
    entry()?.get_password().map_err(|_| AppError::user("Add your FACEIT API key first (Integrations → FACEIT)."))
}

fn http(timeout: u64) -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout))
        .dns_resolver(std::sync::Arc::new(crate::dns::FallbackResolver))
        .build()
        .map_err(|e| AppError::user(format!("Network error: {e}")))
}

fn get_json(c: &reqwest::blocking::Client, key: &str, url: &str) -> AppResult<serde_json::Value> {
    let r = c.get(url).bearer_auth(key).send().map_err(|e| AppError::user(format!("FACEIT is not reachable: {e}")))?;
    match r.status().as_u16() {
        200 => r.json().map_err(|e| AppError::user(format!("Unexpected FACEIT response: {e}"))),
        401 | 403 => Err(AppError::user("FACEIT rejected the API key. Use a server-side key from developers.faceit.com.")),
        404 => Err(AppError::user("Not found on FACEIT.")),
        429 => Err(AppError::user("FACEIT rate limit reached; try again in a minute.")),
        s => Err(AppError::user(format!("FACEIT error {s}."))),
    }
}

#[derive(Serialize)]
pub struct FaceitMatch {
    pub match_id: String,
    pub map: String,
    pub started_at: i64,
    pub team: String,
    pub opponent: String,
    pub score: String,
    pub won: Option<bool>,
    pub demo_available: bool,
}

#[derive(Serialize)]
pub struct FaceitProfile {
    pub player_id: String,
    pub nickname: String,
    pub avatar: String,
    pub elo: Option<u64>,
    pub level: Option<u64>,
    pub steam_id: Option<String>,
    pub matches: Vec<FaceitMatch>,
}

fn safe_id(s: &str) -> bool {
    !s.is_empty() && s.len() < 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn profile(nickname: &str) -> AppResult<FaceitProfile> {
    let nickname = nickname.trim();
    if nickname.is_empty() || nickname.len() > 40 {
        return Err(AppError::user("Enter your FACEIT nickname."));
    }
    let key = key()?;
    let c = http(20)?;
    let mut url = reqwest::Url::parse(&format!("{API}/players")).unwrap();
    url.query_pairs_mut().append_pair("nickname", nickname).append_pair("game", "cs2");
    let p = get_json(&c, &key, url.as_str())?;
    let player_id = p["player_id"].as_str().unwrap_or_default().to_string();
    if !safe_id(&player_id) {
        return Err(AppError::user("FACEIT player not found."));
    }
    let hist = get_json(&c, &key, &format!("{API}/players/{player_id}/history?game=cs2&offset=0&limit=20"))?;
    let mut matches = vec![];
    for m in hist["items"].as_array().cloned().unwrap_or_default() {
        let id = m["match_id"].as_str().unwrap_or_default().to_string();
        if !safe_id(&id) {
            continue;
        }
        // Which faction is the player on?
        let (mine, other) = if m["teams"]["faction1"]["players"].as_array().is_some_and(|ps| ps.iter().any(|x| x["player_id"] == player_id.as_str())) {
            ("faction1", "faction2")
        } else {
            ("faction2", "faction1")
        };
        let detail = get_json(&c, &key, &format!("{API}/matches/{id}")).unwrap_or_default();
        let map = detail["voting"]["map"]["pick"][0].as_str().unwrap_or_default().to_string();
        let demo_available = detail["demo_url"].as_array().is_some_and(|a| !a.is_empty());
        let s = &m["results"]["score"];
        matches.push(FaceitMatch {
            match_id: id,
            map,
            started_at: m["started_at"].as_i64().unwrap_or(0),
            team: m["teams"][mine]["nickname"].as_str().unwrap_or("Team").to_string(),
            opponent: m["teams"][other]["nickname"].as_str().unwrap_or("Opponent").to_string(),
            score: format!("{}–{}", s[mine].as_i64().unwrap_or(0), s[other].as_i64().unwrap_or(0)),
            won: m["results"]["winner"].as_str().map(|w| w == mine),
            demo_available,
        });
    }
    Ok(FaceitProfile {
        player_id,
        nickname: p["nickname"].as_str().unwrap_or(nickname).to_string(),
        avatar: p["avatar"].as_str().unwrap_or_default().to_string(),
        elo: p["games"]["cs2"]["faceit_elo"].as_u64(),
        level: p["games"]["cs2"]["skill_level"].as_u64(),
        steam_id: p["games"]["cs2"]["game_player_id"].as_str().or(p["steam_id_64"].as_str()).map(String::from),
        matches,
    })
}

/// Downloads and decompresses a FACEIT demo into `dir`, returning the `.dem` path.
pub fn download(match_id: &str, dir: &Path, progress: &dyn Fn(u64, u64)) -> AppResult<PathBuf> {
    if !safe_id(match_id) {
        return Err(AppError::user("Invalid match id."));
    }
    let key = key()?;
    let c = http(30)?;
    let detail = get_json(&c, &key, &format!("{API}/matches/{match_id}"))?;
    let resource = detail["demo_url"][0].as_str().ok_or_else(|| AppError::user("FACEIT has no demo for this match (it may have expired)."))?.to_string();
    let host_ok = reqwest::Url::parse(&resource).ok().and_then(|u| u.host_str().map(|h| h.ends_with(".faceit-cdn.net") || h.ends_with(".faceit.com"))).unwrap_or(false);
    if !host_ok {
        return Err(AppError::user("Unexpected demo location returned by FACEIT."));
    }
    // Downloads API → signed URL. Keys without Downloads access fall back to the raw URL.
    let signed_resp = c.post("https://open.faceit.com/download/v2/demos/download-url").bearer_auth(&key).json(&serde_json::json!({ "resource_url": resource })).send();
    let signed_status = signed_resp.as_ref().map(|r| r.status().as_u16()).unwrap_or(0);
    let signed = signed_resp
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.json::<serde_json::Value>().ok())
        .and_then(|v| v["payload"]["download_url"].as_str().map(String::from));
    tracing::info!(signed_status, has_signed = signed.is_some(), "faceit download url");
    // FACEIT's raw demo hosts are not public any more: without a signed link the file cannot be fetched.
    let Some(url) = signed else {
        return Err(AppError::user(format!(
            "FACEIT_NEEDS_BROWSER|FACEIT did not give a download link (HTTP {signed_status}). Your API key needs Downloads API access (developers.faceit.com). Meanwhile: open the match room, download the demo there and import the file."
        )));
    };

    std::fs::create_dir_all(dir)?;
    let big = http(1800)?;
    let mut resp = big.get(&url).send().map_err(|e| AppError::user(format!("Download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::user(if resp.status().as_u16() == 403 {
            "FACEIT denied the demo download. Your API key needs Downloads API access (apply at developers.faceit.com), or download the demo from the match room and import it."
                .to_string()
        } else {
            format!("Download failed ({}).", resp.status())
        }));
    }
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DEMO {
        return Err(AppError::user("Demo file is unexpectedly large."));
    }
    let raw = dir.join(format!("faceit_{match_id}.part"));
    {
        let mut f = std::fs::File::create(&raw)?;
        let mut buf = vec![0u8; 1 << 16];
        let mut got = 0u64;
        loop {
            let n = resp.read(&mut buf).map_err(|e| AppError::user(format!("Download interrupted: {e}")))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > MAX_DEMO {
                let _ = std::fs::remove_file(&raw);
                return Err(AppError::user("Demo file is unexpectedly large."));
            }
            f.write_all(&buf[..n])?;
            progress(got, total);
        }
    }
    let out = dir.join(format!("faceit_{match_id}.dem"));
    let res = decompress(&raw, &out);
    let _ = std::fs::remove_file(&raw);
    res?;
    Ok(out)
}

/// Opens the FACEIT match room in the default browser (the demo can be downloaded there).
pub fn open_room(match_id: &str) -> AppResult<()> {
    if !safe_id(match_id) {
        return Err(AppError::user("Invalid match id."));
    }
    std::process::Command::new("explorer").arg(format!("https://www.faceit.com/en/cs2/room/{match_id}")).spawn()?;
    Ok(())
}

/// Finds the newest demo for `match_id` in the user's Downloads folder (downloaded in the
/// browser), unpacks it into `dir` and returns the `.dem` path.
pub fn from_downloads(match_id: &str, dir: &Path) -> AppResult<PathBuf> {
    if !safe_id(match_id) {
        return Err(AppError::user("Invalid match id."));
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).ok_or_else(|| AppError::user("Downloads folder not found."))?;
    let downloads = home.join("Downloads");
    let found = std::fs::read_dir(&downloads)
        .map_err(|_| AppError::user("Downloads folder not found."))?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.contains(&match_id.to_lowercase()) && (n.ends_with(".dem") || n.ends_with(".zst") || n.ends_with(".gz"))
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
    let Some(src) = found else {
        return Err(AppError::user("No demo for this match in your Downloads folder yet. Download it in the match room first."));
    };
    std::fs::create_dir_all(dir)?;
    let out = dir.join(format!("faceit_{match_id}.dem"));
    decompress(&src.path(), &out)?;
    Ok(out)
}

fn decompress(src: &Path, out: &Path) -> AppResult<()> {
    let mut head = [0u8; 4];
    std::fs::File::open(src)?.read_exact(&mut head).map_err(|_| AppError::user("Downloaded file is empty."))?;
    let input = std::io::BufReader::new(std::fs::File::open(src)?);
    let mut dst = std::fs::File::create(out)?;
    let r = match head {
        [0x1f, 0x8b, ..] => std::io::copy(&mut flate2::read::GzDecoder::new(input).take(MAX_DEMO * 3), &mut dst).map(|_| ()),
        [0x28, 0xb5, 0x2f, 0xfd] => zstd::stream::read::Decoder::new(input).and_then(|d| std::io::copy(&mut d.take(MAX_DEMO * 3), &mut dst).map(|_| ())),
        _ => {
            drop(dst);
            std::fs::copy(src, out).map(|_| ())
        }
    };
    r.map_err(|e| {
        let _ = std::fs::remove_file(out);
        AppError::user(format!("Could not unpack the demo: {e}"))
    })
}

#[derive(Serialize)]
pub struct LocalDemo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: String,
}

/// Demos CS2 downloaded itself (Watch → Your Matches → Download) or that sit in the game folder.
pub fn local_demos(cs2_dir: &Path) -> Vec<LocalDemo> {
    let csgo = cs2_dir.join("game/csgo");
    let mut v: Vec<LocalDemo> = [csgo.join("replays"), csgo.clone()]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("dem")))
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            Some(LocalDemo {
                path: e.path().display().to_string(),
                name: e.file_name().to_string_lossy().into_owned(),
                size: md.len(),
                modified: md.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()).unwrap_or_default(),
            })
        })
        .collect();
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompresses_gzip_and_passes_plain_demos() {
        let dir = std::env::temp_dir().join(format!("cf-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gz = dir.join("a.part");
        let mut e = flate2::write::GzEncoder::new(std::fs::File::create(&gz).unwrap(), flate2::Compression::fast());
        e.write_all(b"PBDEMS2\0payload").unwrap();
        e.finish().unwrap();
        decompress(&gz, &dir.join("a.dem")).unwrap();
        assert_eq!(std::fs::read(dir.join("a.dem")).unwrap(), b"PBDEMS2\0payload");
        let zs = dir.join("b.part");
        std::fs::write(&zs, zstd::encode_all(&b"PBDEMS2\0zst"[..], 1).unwrap()).unwrap();
        decompress(&zs, &dir.join("b.dem")).unwrap();
        assert_eq!(std::fs::read(dir.join("b.dem")).unwrap(), b"PBDEMS2\0zst");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(safe_id("1-abc_def") && !safe_id("../x") && !safe_id(""));
    }
}

/// FACEIT nickname and country for a Steam account (Data API); `None` without a key or match.
pub fn player_by_steam(steamid: u64) -> Option<(String, Option<String>)> {
    let key = key().ok()?;
    let c = http(15).ok()?;
    let p = get_json(&c, &key, &format!("{API}/players?game=cs2&game_player_id={steamid}")).ok()?;
    let nick = p["nickname"].as_str().filter(|n| !n.is_empty() && n.len() < 40)?.to_string();
    let cc = p["country"].as_str().filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_alphabetic())).map(|c| c.to_lowercase());
    Some((nick, cc))
}

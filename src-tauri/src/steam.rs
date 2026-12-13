//! Steam account match history (Premier / Competitive / Wingman) and GOTV replay downloads.
//!
//! The user signs in on Steam's own login page in a separate window (no IPC access; ClipForge
//! never sees the password). That window shares the app's WebView2 profile, so its session
//! cookies are read here only to request the user's own Game history page
//! (`steamcommunity.com/my/gcpd/730`), which lists each match with its GOTV replay link
//! (`replayNNN.valve.net/730/….dem.bz2`). Replays expire after a few weeks on Valve's side.

use crate::error::{AppError, AppResult};
use regex::Regex;
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

pub const TABS: &[&str] = &["matchhistorypremier", "matchhistorycompetitive", "matchhistorywingman"];
const MAX_DEMO: u64 = 1_500 * 1024 * 1024;

#[derive(Debug, Serialize, PartialEq)]
pub struct SteamMatch {
    pub mode: String,
    pub map: String,
    pub date: String,
    pub duration: String,
    pub score: String,
    /// From the signed-in player's perspective when they appear in the scoreboard.
    pub won: Option<bool>,
    pub demo_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SteamHistory {
    pub steam_id: Option<String>,
    pub matches: Vec<SteamMatch>,
    pub continue_token: Option<String>,
}

static TD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<td[^>]*>(.*?)</td>").unwrap());
static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]+>").unwrap());
static DEMO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"href="(https?://replay\d+\.valve\.net/730/[A-Za-z0-9_]+\.dem\.bz2)""#).unwrap());
static SCORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)csgo_scoreboard_score[^>]*>\s*(\d+)\s*:\s*(\d+)").unwrap());
static PROFILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"data-miniprofile="(\d+)""#).unwrap());

fn text(html: &str) -> String {
    TAGS.replace_all(html, " ").split_whitespace().collect::<Vec<_>>().join(" ").replace("&amp;", "&")
}

/// "Premier Mirage" → ("Premier", "de_mirage").
fn mode_and_map(title: &str) -> (String, String) {
    let (mode, name) = ["Premier", "Competitive", "Wingman"].iter().find_map(|m| title.strip_prefix(m).map(|r| (m.to_string(), r.trim().to_string()))).unwrap_or_default();
    let id = match name.to_lowercase().as_str() {
        "dust ii" | "dust2" => "de_dust2".to_string(),
        n if n.is_empty() => String::new(),
        n => format!("de_{}", n.replace(' ', "")),
    };
    (mode, id)
}

/// SteamID64 → 32-bit account id used by `data-miniprofile`.
fn account_id(steam_id: u64) -> u64 {
    steam_id.wrapping_sub(76_561_197_960_265_728)
}

/// Parses one GCPD page (or the `html` field of its AJAX "load more" response).
pub fn parse(html: &str, me: Option<u64>) -> Vec<SteamMatch> {
    let me = me.map(account_id);
    html.split("csgo_scoreboard_inner_left").skip(1).filter_map(|chunk| {
        let cells: Vec<String> = TD.captures_iter(chunk).take(6).map(|c| text(&c[1])).collect();
        let (mode, map) = mode_and_map(cells.first()?);
        if map.is_empty() {
            return None;
        }
        let date = cells.get(1).cloned().unwrap_or_default();
        let duration = cells.iter().find_map(|c| c.strip_prefix("Match Duration:").map(|d| d.trim().to_string())).unwrap_or_default();
        let sc = SCORE.captures(chunk);
        let score = sc.as_ref().map(|c| format!("{}–{}", &c[1], &c[2])).unwrap_or_default();
        // Players listed before the score row are the first team.
        let won = (|| {
            let c = sc.as_ref()?;
            let split = c.get(0)?.start();
            let pos = PROFILE.captures_iter(chunk).find(|p| p[1].parse::<u64>().ok() == me)?.get(0)?.start();
            let (a, b): (u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?);
            if a == b {
                return None;
            }
            Some((pos < split) == (a > b))
        })();
        Some(SteamMatch { mode, map, date, duration, score, won, demo_url: DEMO.captures(chunk).map(|c| c[1].to_string()) })
    })
    .collect()
}

fn client(timeout: u64) -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout))
        .build()
        .map_err(|e| AppError::user(format!("Network error: {e}")))
}

/// `cookie` is the `Cookie:` header for steamcommunity.com; `sessionid` is needed for paging.
pub fn history(cookie: &str, sessionid: &str, tab: &str, continue_token: Option<&str>, my_steam_id: Option<u64>) -> AppResult<SteamHistory> {
    if !TABS.contains(&tab) {
        return Err(AppError::user("Unknown match list."));
    }
    let c = client(30)?;
    let not_signed_in = || AppError::user("Sign in to Steam first (Integrations → Steam → Sign in).");
    if let Some(tok) = continue_token {
        if !tok.chars().all(|c| c.is_ascii_digit()) {
            return Err(AppError::user("Invalid page token."));
        }
        let mut url = reqwest::Url::parse("https://steamcommunity.com/my/gcpd/730").unwrap();
        url.query_pairs_mut().append_pair("ajax", "1").append_pair("tab", tab).append_pair("continue_token", tok).append_pair("sessionid", sessionid);
        let r = c.get(url).header("Cookie", cookie).send().map_err(|e| AppError::user(format!("Steam is not reachable: {e}")))?;
        let v: serde_json::Value = r.json().map_err(|_| not_signed_in())?;
        if v["success"] != true {
            return Err(not_signed_in());
        }
        let html = v["html"].as_str().unwrap_or_default();
        return Ok(SteamHistory { steam_id: None, matches: parse(html, my_steam_id), continue_token: v["continue_token"].as_str().map(String::from) });
    }
    let r = c.get(format!("https://steamcommunity.com/my/gcpd/730?tab={tab}")).header("Cookie", cookie).send().map_err(|e| AppError::user(format!("Steam is not reachable: {e}")))?;
    let final_url = r.url().to_string();
    if final_url.contains("/login") {
        return Err(not_signed_in());
    }
    let steam_id = final_url.split("/profiles/").nth(1).and_then(|s| s.split('/').next()).filter(|s| s.chars().all(|c| c.is_ascii_digit())).map(String::from);
    let html = r.text().map_err(|e| AppError::user(format!("Steam error: {e}")))?;
    if !html.contains("gcpd") && !html.contains("csgo_scoreboard") {
        return Err(not_signed_in());
    }
    let me = my_steam_id.or_else(|| steam_id.as_deref().and_then(|s| s.parse().ok()));
    let continue_token = Regex::new(r#"g_sGcContinueToken\s*=\s*'(\d+)'"#).unwrap().captures(&html).map(|c| c[1].to_string());
    Ok(SteamHistory { steam_id, matches: parse(&html, me), continue_token })
}

/// Downloads a GOTV replay (`.dem.bz2`) and unpacks it into `dir`.
pub fn download(url: &str, dir: &Path, progress: &dyn Fn(u64, u64)) -> AppResult<PathBuf> {
    let caps = Regex::new(r"^https?://replay\d+\.valve\.net/730/([A-Za-z0-9_]+)\.dem\.bz2$").unwrap().captures(url).ok_or_else(|| AppError::user("Not a Valve replay link."))?;
    let name = caps[1].to_string();
    std::fs::create_dir_all(dir)?;
    let out = dir.join(format!("{name}.dem"));
    if out.is_file() {
        return Ok(out);
    }
    let mut r = client(1800)?.get(url).send().map_err(|e| AppError::user(format!("Download failed: {e}")))?;
    if !r.status().is_success() {
        return Err(AppError::user(if r.status().as_u16() == 404 { "Valve no longer has this replay (they expire after a few weeks).".to_string() } else { format!("Download failed ({}).", r.status()) }));
    }
    let total = r.content_length().unwrap_or(0);
    let part = dir.join(format!("{name}.bz2.part"));
    {
        let mut f = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; 1 << 16];
        let mut got = 0u64;
        loop {
            let n = r.read(&mut buf).map_err(|e| AppError::user(format!("Download interrupted: {e}")))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > MAX_DEMO {
                let _ = std::fs::remove_file(&part);
                return Err(AppError::user("Replay is unexpectedly large."));
            }
            f.write_all(&buf[..n])?;
            progress(got, total);
        }
    }
    let res = (|| -> std::io::Result<()> {
        let mut d = bzip2::read::BzDecoder::new(std::io::BufReader::new(std::fs::File::open(&part)?)).take(MAX_DEMO * 4);
        std::io::copy(&mut d, &mut std::fs::File::create(&out)?)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&part);
    res.map_err(|e| {
        let _ = std::fs::remove_file(&out);
        AppError::user(format!("Could not unpack the replay: {e}"))
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"
<script>var g_sGcContinueToken = '3658123';</script>
<tr><td class="val_left"><table class="csgo_scoreboard_inner_left"><tbody>
<tr><td>Premier Dust II</td></tr><tr><td>2026-12-01 18:22:10 GMT</td></tr><tr><td>Wait Time: 00:47</td></tr>
<tr><td>Match Duration: 38:12</td></tr>
<tr><td class="csgo_scoreboard_cell_noborder"><a href="http://replay181.valve.net/730/003658_1428046958.dem.bz2"><div class="csgo_scoreboard_btn_gotv">Download GOTV Replay</div></a></td></tr>
</tbody></table></td><td><table class="csgo_scoreboard_inner_right">
<tr><td><a class="linkTitle" href="https://steamcommunity.com/profiles/76561198000000010" data-miniprofile="39734282">me</a></td></tr>
<tr><td colspan="8" class="csgo_scoreboard_score">13 : 9</td></tr>
<tr><td><a data-miniprofile="1">other</a></td></tr></table></td></tr>
<tr><td class="val_left"><table class="csgo_scoreboard_inner_left"><tbody>
<tr><td>Competitive Ancient</td></tr><tr><td>2026-11-30 10:00:00 GMT</td></tr>
</tbody></table></td><td><table class="csgo_scoreboard_inner_right">
<tr><td><a data-miniprofile="1">x</a></td></tr><tr><td class="csgo_scoreboard_score">5 : 13</td></tr>
<tr><td><a data-miniprofile="39734282">me</a></td></tr></table></td></tr>"#;

    #[test]
    fn parses_matches_scores_and_replays() {
        let m = parse(PAGE, Some(76561198000000010));
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].mode.as_str(), m[0].map.as_str(), m[0].score.as_str()), ("Premier", "de_dust2", "13–9"));
        assert_eq!(m[0].duration, "38:12");
        assert_eq!(m[0].won, Some(true));
        assert_eq!(m[0].demo_url.as_deref(), Some("http://replay181.valve.net/730/003658_1428046958.dem.bz2"));
        assert_eq!((m[1].map.as_str(), m[1].won, m[1].demo_url.is_none()), ("de_ancient", Some(true), true));
    }

    #[test]
    fn rejects_foreign_download_urls() {
        let dir = std::env::temp_dir();
        assert!(download("https://evil.example/730/x.dem.bz2", &dir, &|_, _| {}).is_err());
        assert!(download("http://replay1.valve.net/730/../x.dem.bz2", &dir, &|_, _| {}).is_err());
    }
}

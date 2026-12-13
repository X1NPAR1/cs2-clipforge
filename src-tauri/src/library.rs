//! Match library: import (hash de-dup + parse cache), listing, details.

use clipforge_demo::{DemoParser, DemoParser2, ParsedDemo};
use clipforge_domain::{MatchData, Side};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::db::Db;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchSummary {
    pub id: String,
    pub file_name: String,
    pub path: String,
    pub source: String,
    pub map: String,
    pub server_name: String,
    pub imported_at: String,
    pub demo_date: Option<String>,
    pub duration_s: f64,
    pub tick_rate: f64,
    pub rounds: u32,
    pub score_ct: u32,
    pub score_t: u32,
    pub team_a: String,
    pub team_b: String,
    pub clip_count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchDetail {
    #[serde(flatten)]
    pub summary: MatchSummary,
    pub players: Vec<clipforge_domain::Player>,
    pub default_player: Option<String>,
    pub default_player_is_you: bool,
    /// Rounds won per half as (team_a, team_b); overtime halves are 3 rounds each.
    pub halves: Vec<(u32, u32)>,
}

/// Guess where a demo came from (only used as a label).
fn source_of(path: &Path, server: &str) -> &'static str {
    let p = path.display().to_string().to_lowercase();
    let s = server.to_lowercase();
    if p.contains("faceit") || s.contains("faceit") {
        "faceit"
    } else if s.contains("valve") && s.contains("wingman") {
        "wingman"
    } else if s.contains("valve") {
        "premier"
    } else if p.contains("hltv") || p.contains("pgl") || p.contains("major") || s.contains("major") || s.contains("blast") || s.contains("esl") {
        "hltv"
    } else {
        "imported"
    }
}

fn summarize(id: &str, path: &Path, d: &ParsedDemo, imported_at: &str, demo_date: Option<String>) -> MatchSummary {
    let m = &d.data;
    MatchSummary {
        id: id.to_string(),
        file_name: path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
        path: path.display().to_string(),
        source: source_of(path, &m.server_name).into(),
        map: m.map.clone(),
        server_name: m.server_name.clone(),
        imported_at: imported_at.into(),
        demo_date,
        duration_s: m.ticks_to_seconds(m.total_ticks - d.match_start_tick),
        tick_rate: m.tick_rate,
        rounds: m.rounds.len() as u32,
        score_ct: d.score_ct_first_half_side.0,
        score_t: d.score_ct_first_half_side.1,
        team_a: d.team_a.clone(),
        team_b: d.team_b.clone(),
        clip_count: 0,
    }
}

const MAX_DEMO_BYTES: u64 = 4 * 1024 * 1024 * 1024;

pub fn import(db: &Db, path: &Path) -> AppResult<MatchSummary> {
    let meta = std::fs::metadata(path).map_err(|_| AppError::user(format!("{} could not be opened.", path.display())))?;
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dem")) {
        return Err(AppError::user("Only CS2 .dem files can be imported."));
    }
    if meta.len() > MAX_DEMO_BYTES {
        return Err(AppError::user("This file is larger than 4 GB and is not a valid CS2 demo."));
    }
    clipforge_demo::check_magic(path).map_err(|_| AppError::user(format!("{} is not a CS2 demo (CS:GO demos are not supported).", path.display())))?;
    let id = clipforge_demo::file_hash(path)?;
    if let Some(existing) = get_summary(db, &id)? {
        // Same content already imported: refresh the path in case the file moved.
        db.conn().execute("UPDATE matches SET path = ?1 WHERE id = ?2", params![path.display().to_string(), id])?;
        return Ok(MatchSummary { path: path.display().to_string(), ..existing });
    }
    let parsed = DemoParser2.parse(path)?;
    let now = chrono::Utc::now().to_rfc3339();
    let demo_date = meta.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let summary = summarize(&id, path, &parsed, &now, demo_date.clone());
    db.conn().execute(
        "INSERT INTO matches (id, path, file_name, source, map, imported_at, demo_date, summary_json, data_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, summary.path, summary.file_name, summary.source, summary.map, now, demo_date, serde_json::to_string(&summary)?, serde_json::to_string(&parsed)?],
    )?;
    tracing::info!(match_id = %id, map = %summary.map, parse_ms = parsed.parse_ms, "demo imported");
    Ok(summary)
}

fn with_counts(db: &Db, mut s: MatchSummary) -> AppResult<MatchSummary> {
    s.clip_count = db.conn().query_row("SELECT COUNT(*) FROM clips WHERE match_id = ?1", [&s.id], |r| r.get(0))?;
    Ok(s)
}

pub fn get_summary(db: &Db, id: &str) -> AppResult<Option<MatchSummary>> {
    let row: Option<(String, String)> = {
        let c = db.conn();
        let mut st = c.prepare("SELECT summary_json, path FROM matches WHERE id = ?1")?;
        let mut rows = st.query([id])?;
        match rows.next()? {
            Some(r) => Some((r.get(0)?, r.get(1)?)),
            None => None,
        }
    };
    match row {
        Some((json, path)) => {
            let s: MatchSummary = serde_json::from_str(&json)?;
            Ok(Some(with_counts(db, MatchSummary { path, ..s })?))
        }
        None => Ok(None),
    }
}

pub fn list(db: &Db) -> AppResult<Vec<MatchSummary>> {
    let rows: Vec<(String, String)> = {
        let c = db.conn();
        let mut st = c.prepare("SELECT summary_json, path FROM matches ORDER BY imported_at DESC")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        v
    };
    rows.into_iter()
        .map(|(j, path)| {
            let s: MatchSummary = serde_json::from_str(&j)?;
            with_counts(db, MatchSummary { path, ..s })
        })
        .collect()
}

pub fn parsed(db: &Db, id: &str) -> AppResult<ParsedDemo> {
    let j = db.get_json("SELECT data_json FROM matches WHERE id = ?1", id)?.ok_or_else(|| AppError::user("Match not found."))?;
    let p: ParsedDemo = serde_json::from_str(&j)?;
    if p.version >= clipforge_demo::PARSER_VERSION {
        return Ok(p);
    }
    // Cached by an older parser: re-parse once so new stats (damage, flashes, bomb) exist.
    let path = db.get_json("SELECT path FROM matches WHERE id = ?1", id)?.unwrap_or_default();
    match DemoParser2.parse(Path::new(&path)) {
        Ok(fresh) => {
            db.conn().execute("UPDATE matches SET data_json = ?1 WHERE id = ?2", params![serde_json::to_string(&fresh)?, id])?;
            // Team names may only be readable by the newer parser.
            if let Some(mut sum) = get_summary(db, id)? {
                sum.team_a = fresh.team_a.clone();
                sum.team_b = fresh.team_b.clone();
                db.conn().execute("UPDATE matches SET summary_json = ?1 WHERE id = ?2", params![serde_json::to_string(&sum)?, id])?;
            }
            Ok(fresh)
        }
        Err(e) => {
            tracing::warn!(match_id = %id, error = %e, "re-parse failed; using cached data without detailed stats");
            Ok(p)
        }
    }
}

pub fn detail(db: &Db, id: &str, my_steam_id: Option<&str>) -> AppResult<MatchDetail> {
    let summary = get_summary(db, id)?.ok_or_else(|| AppError::user("Match not found."))?;
    let p = parsed(db, id)?;
    let preferred = my_steam_id.and_then(|s| s.parse().ok());
    let def = p.data.default_player(preferred);
    let mut players: Vec<_> = p.data.players.iter().filter(|pl| pl.start_side.is_some()).cloned().collect();
    players.sort_by_key(|pl| (pl.start_side != Some(Side::Ct), std::cmp::Reverse(pl.kills)));
    Ok(MatchDetail {
        summary,
        players,
        default_player: def.map(|(id, _)| id.to_string()),
        default_player_is_you: def.is_some_and(|(_, you)| you),
        halves: halves(&p.data.rounds),
    })
}

/// team_a started CT. Regulation: 12-round halves (MR12). Overtime: 3-round halves, and
/// each team keeps its second-half side for the first OT half.
fn halves(rounds: &[clipforge_domain::Round]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    for r in rounds {
        let Some(w) = r.winner else { continue };
        let n = r.number.max(1);
        let (half, a_is_ct) = if n <= 12 {
            (0, true)
        } else if n <= 24 {
            (1, false)
        } else {
            let h = ((n - 25) / 3) as usize;
            (2 + h, h % 2 == 1)
        };
        if out.len() <= half {
            out.resize(half + 1, (0, 0));
        }
        if (w == Side::Ct) == a_is_ct {
            out[half].0 += 1;
        } else {
            out[half].1 += 1;
        }
    }
    out
}

pub fn remove(db: &Db, id: &str) -> AppResult<()> {
    db.conn().execute("DELETE FROM matches WHERE id = ?1", [id])?;
    Ok(())
}

pub fn match_data(db: &Db, id: &str) -> AppResult<MatchData> {
    Ok(parsed(db, id)?.data)
}

//! CS2 demo adapter. Everything parser-specific stays in this crate; it returns the
//! normalized `clipforge_domain::MatchData` plus capture metadata (player slots).

pub mod ticks;
use ahash::AHashMap;
use clipforge_domain::{Blind, BombEvent, BombKind, Damage, Kill, MatchData, Player, Round, Side, SteamId, Tick};
use parser::first_pass::parser_settings::{create_mmap, rm_user_friendly_names, ParserInputs};
use parser::parse_demo::{Parser, ParsingMode};
use parser::second_pass::game_events::GameEvent;
use parser::second_pass::parser_settings::create_huffman_lookup_table;
use parser::second_pass::variants::{VarVec, Variant};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum DemoError {
    #[error("file not found or unreadable: {0}")]
    Io(String),
    #[error("not a CS2 (Source 2) demo")]
    NotCs2,
    #[error("parser failed: {0}")]
    Parse(String),
    #[error("demo contains no completed rounds")]
    Empty,
}

/// Per-player identifiers needed by the playback driver.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerSlot {
    pub steamid: SteamId,
    pub user_id: Option<i32>,
    pub entity_id: Option<i32>,
    #[serde(default)]
    pub clan: Option<String>,
    /// The player's own crosshair share code (`CSGO-…`), when the demo carries it.
    #[serde(default)]
    pub crosshair: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedDemo {
    pub data: MatchData,
    pub slots: Vec<PlayerSlot>,
    pub team_a: String,
    pub team_b: String,
    pub score_ct_first_half_side: (u32, u32),
    pub match_start_tick: Tick,
    pub parse_ms: u128,
    /// Bumped when the parser extracts new data; older cached parses are re-parsed on read.
    #[serde(default)]
    pub version: u32,
}

pub const PARSER_VERSION: u32 = 5;

/// Port of the parser abstraction so the app never depends on parser types.
pub trait DemoParser {
    fn parse(&self, path: &Path) -> Result<ParsedDemo, DemoError>;
}

pub struct DemoParser2;

/// SHA-256 of the file contents, streamed (used for content-hash de-duplication).
pub fn file_hash(path: &Path) -> Result<String, DemoError> {
    let mut f = std::fs::File::open(path).map_err(|e| DemoError::Io(e.to_string()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| DemoError::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Cheap validation before handing the file to the parser.
pub fn check_magic(path: &Path) -> Result<(), DemoError> {
    let mut f = std::fs::File::open(path).map_err(|e| DemoError::Io(e.to_string()))?;
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic).map_err(|_| DemoError::NotCs2)?;
    if &magic != b"PBDEMS2\0" {
        return Err(DemoError::NotCs2);
    }
    Ok(())
}

fn field<'a>(e: &'a GameEvent, name: &str) -> Option<&'a Variant> {
    e.fields.iter().find(|f| f.name == name).and_then(|f| f.data.as_ref())
}
fn f_i64(e: &GameEvent, name: &str) -> Option<i64> {
    match field(e, name)? {
        Variant::I32(v) => Some(*v as i64),
        Variant::U32(v) => Some(*v as i64),
        Variant::U64(v) => Some(*v as i64),
        Variant::String(s) => s.parse().ok(),
        _ => None,
    }
}
fn f_str(e: &GameEvent, name: &str) -> String {
    match field(e, name) {
        Some(Variant::String(s)) => s.clone(),
        Some(other) => format!("{other:?}"),
        None => String::new(),
    }
}
fn f_f64(e: &GameEvent, name: &str) -> Option<f64> {
    match field(e, name)? {
        Variant::F32(v) => Some(*v as f64),
        Variant::I32(v) => Some(*v as f64),
        _ => None,
    }
}
fn f_bool(e: &GameEvent, name: &str) -> bool {
    matches!(field(e, name), Some(Variant::Bool(true)))
}
fn f_steamid(e: &GameEvent, name: &str) -> Option<SteamId> {
    match field(e, name)? {
        Variant::String(s) => s.parse().ok().filter(|v: &u64| *v != 0),
        Variant::U64(v) if *v != 0 => Some(*v),
        _ => None,
    }
}

impl DemoParser for DemoParser2 {
    fn parse(&self, path: &Path) -> Result<ParsedDemo, DemoError> {
        check_magic(path)?;
        let t0 = std::time::Instant::now();
        let mmap = create_mmap(path).map_err(|e| DemoError::Io(format!("{e:?}")))?;
        let huf = create_huffman_lookup_table();

        let friendly_player = vec!["team_num".to_string(), "entity_id".to_string(), "user_id".to_string(), "team_clan_name".to_string(), "crosshair_code".to_string()];
        let friendly_other = vec!["total_rounds_played".to_string()];
        let real_player = rm_user_friendly_names(&friendly_player).map_err(|e| DemoError::Parse(format!("{e:?}")))?;
        let real_other = rm_user_friendly_names(&friendly_other).map_err(|e| DemoError::Parse(format!("{e:?}")))?;
        let mut names = AHashMap::default();
        for (r, f) in real_player.iter().zip(&friendly_player).chain(real_other.iter().zip(&friendly_other)) {
            names.insert(r.clone(), f.clone());
        }

        // First pass: events only (fast). Second pass reads identifiers at one tick.
        let settings = ParserInputs {
            real_name_to_og_name: names.clone(),
            wanted_players: vec![],
            wanted_player_props: vec![real_player[0].clone()],
            wanted_other_props: real_other.clone(),
            wanted_events: [
                "player_death",
                "player_hurt",
                "player_blind",
                "bomb_planted",
                "bomb_defused",
                "bomb_exploded",
                "round_start",
                "round_freeze_end",
                "round_end",
                "round_officially_ended",
                "round_announce_match_start",
            ]
                .map(String::from)
                .to_vec(),
            wanted_prop_states: AHashMap::default(),
            parse_ents: true,
            wanted_ticks: vec![],
            parse_projectiles: false,
            parse_grenades: false,
            parse_weapons: false,
            vector_props_as_lists: false,
            only_header: false,
            list_props: false,
            only_convars: false,
            huffman_lookup_table: &huf,
            order_by_steamid: false,
            fallback_bytes: None,
        };
        let out = Parser::new(settings, ParsingMode::Normal)
            .parse_demo(&mmap)
            .map_err(|e| DemoError::Parse(format!("{e}")))?;

        let header = out.header.clone().unwrap_or_default();
        let map = header.get("map_name").cloned().unwrap_or_default();
        let server_name = header.get("server_name").cloned().unwrap_or_default();

        let mut events: Vec<&GameEvent> = out.game_events.iter().collect();
        events.sort_by_key(|e| e.tick);
        let match_start = events.iter().filter(|e| e.name == "round_announce_match_start").map(|e| e.tick).max().unwrap_or(0);
        let live: Vec<&GameEvent> = events.into_iter().filter(|e| e.tick >= match_start).collect();

        // Rounds: number = total_rounds_played at freeze end + 1.
        let mut rounds: Vec<Round> = vec![];
        let mut cur_start = match_start;
        let mut cur_freeze: Option<Tick> = None;
        for e in &live {
            match e.name.as_str() {
                "round_start" => {
                    cur_start = e.tick;
                    cur_freeze = None;
                }
                "round_freeze_end" => cur_freeze = Some(e.tick),
                "round_end" => {
                    let number = f_i64(e, "total_rounds_played").map(|v| v as u32).unwrap_or(rounds.len() as u32 + 1);
                    if rounds.iter().any(|r| r.number == number) || number == 0 {
                        continue;
                    }
                    let winner = match f_str(e, "winner").as_str() {
                        "CT" | "3" => Some(Side::Ct),
                        "T" | "TERRORIST" | "2" => Some(Side::T),
                        _ => None,
                    };
                    rounds.push(Round {
                        number,
                        start_tick: cur_start,
                        freeze_end_tick: cur_freeze.unwrap_or(cur_start),
                        end_tick: e.tick,
                        winner,
                        reason: Some(f_str(e, "reason")).filter(|s| !s.is_empty()),
                    });
                }
                _ => {}
            }
        }
        if rounds.is_empty() {
            return Err(DemoError::Empty);
        }

        let kills: Vec<Kill> = live
            .iter()
            .filter(|e| e.name == "player_death")
            .filter_map(|e| {
                let victim = f_steamid(e, "user_steamid")?;
                let round = f_i64(e, "total_rounds_played").map(|v| v as u32 + 1).unwrap_or(1);
                Some(Kill {
                    tick: e.tick,
                    round,
                    killer: f_steamid(e, "attacker_steamid"),
                    killer_name: f_str(e, "attacker_name"),
                    killer_side: f_i64(e, "attacker_team_num").and_then(Side::from_team_num),
                    victim,
                    victim_name: f_str(e, "user_name"),
                    victim_side: f_i64(e, "user_team_num").and_then(Side::from_team_num),
                    weapon: f_str(e, "weapon"),
                    headshot: f_bool(e, "headshot"),
                    penetrated: f_i64(e, "penetrated").unwrap_or(0).max(0) as u32,
                    thru_smoke: f_bool(e, "thrusmoke"),
                    noscope: f_bool(e, "noscope"),
                    attacker_blind: f_bool(e, "attackerblind"),
                    in_air: f_bool(e, "attackerinair"),
                    assister: f_steamid(e, "assister_steamid"),
                    assisted_flash: f_bool(e, "assistedflash"),
                })
            })
            .collect();

        let round_at = |tick: Tick| rounds.iter().find(|r| tick >= r.start_tick && tick <= r.end_tick + 64 * 8).map(|r| r.number).unwrap_or(0);
        let damage: Vec<Damage> = live
            .iter()
            .filter(|e| e.name == "player_hurt")
            .filter_map(|e| {
                let victim = f_steamid(e, "user_steamid")?;
                let attacker = f_steamid(e, "attacker_steamid");
                // dmg_health can exceed remaining HP; health after the hit tells the real damage.
                let dmg = f_i64(e, "dmg_health").unwrap_or(0).max(0) as u32;
                let left = f_i64(e, "health").unwrap_or(0).max(0) as u32;
                let before = (left + dmg).min(100);
                Some(Damage {
                    tick: e.tick,
                    round: round_at(e.tick),
                    attacker,
                    victim,
                    health: before.saturating_sub(left),
                    weapon: f_str(e, "weapon"),
                    team_damage: matches!((f_i64(e, "attacker_team_num"), f_i64(e, "user_team_num")), (Some(a), Some(b)) if a == b),
                })
            })
            .filter(|d| d.round > 0 && d.attacker != Some(d.victim))
            .collect();
        let blinds: Vec<Blind> = live
            .iter()
            .filter(|e| e.name == "player_blind")
            .filter_map(|e| {
                Some(Blind {
                    tick: e.tick,
                    attacker: f_steamid(e, "attacker_steamid"),
                    victim: f_steamid(e, "user_steamid")?,
                    duration_s: f_f64(e, "blind_duration").unwrap_or(0.0),
                    team_flash: matches!((f_i64(e, "attacker_team_num"), f_i64(e, "user_team_num")), (Some(a), Some(b)) if a == b),
                })
            })
            .collect();
        let bomb: Vec<BombEvent> = live
            .iter()
            .filter_map(|e| {
                let kind = match e.name.as_str() {
                    "bomb_planted" => BombKind::Planted,
                    "bomb_defused" => BombKind::Defused,
                    "bomb_exploded" => BombKind::Exploded,
                    _ => return None,
                };
                Some(BombEvent { tick: e.tick, round: round_at(e.tick), player: f_steamid(e, "user_steamid"), player_name: f_str(e, "user_name"), kind })
            })
            .collect();

        // Players: roster + side at the first live kill/round.
        let roster = if out.player_md.is_empty() { &out.roster } else { &out.player_md };
        let first_round_end = rounds[0].end_tick;
        let mut start_side: HashMap<SteamId, Side> = HashMap::new();
        for k in kills.iter().filter(|k| k.tick <= first_round_end + 1) {
            if let (Some(id), Some(s)) = (k.killer, k.killer_side) {
                start_side.entry(id).or_insert(s);
            }
            if let Some(s) = k.victim_side {
                start_side.entry(k.victim).or_insert(s);
            }
        }
        let players: Vec<Player> = roster
            .iter()
            .filter_map(|p| {
                let id = p.steamid.filter(|v| *v != 0)?;
                let side = start_side.get(&id).copied().or_else(|| {
                    // Fallback: final team flipped by halftime parity is unreliable; use any kill side in round 1..12.
                    kills.iter().find(|k| k.round <= 12 && (k.killer == Some(id) || k.victim == id)).and_then(|k| if k.killer == Some(id) { k.killer_side } else { k.victim_side })
                });
                let mine = kills.iter().filter(|k| k.killer == Some(id) && k.victim != id && !k.is_team_kill());
                Some(Player {
                    steamid: id,
                    name: p.name.clone().unwrap_or_default(),
                    start_side: side,
                    kills: mine.clone().count() as u32,
                    deaths: kills.iter().filter(|k| k.victim == id).count() as u32,
                    headshot_kills: mine.filter(|k| k.headshot).count() as u32,
                })
            })
            .collect();

        let tick_rate = 64.0;
        let total_ticks = live.last().map(|e| e.tick).unwrap_or(0).max(rounds.last().map(|r| r.end_tick).unwrap_or(0));

        let slot_tick = rounds[0].freeze_end_tick + 64;
        let slots = read_slots(&mmap, &huf, &real_player, &names, slot_tick).unwrap_or_default();

        let (ct, t) = rounds.iter().fold((0, 0), |(c, t), r| match r.winner {
            Some(Side::Ct) if r.number <= 12 => (c + 1, t),
            Some(Side::T) if r.number <= 12 => (c, t + 1),
            Some(Side::Ct) => (c, t + 1),
            Some(Side::T) => (c + 1, t),
            None => (c, t),
        });

        // Clan names come from CCSTeam at round 1 (pro/FACEIT demos); otherwise "CT side" / "T side".
        let team_name = |side: Side| {
            players
                .iter()
                .filter(|p| p.start_side == Some(side))
                .find_map(|p| slots.iter().find(|s| s.steamid == p.steamid).and_then(|s| s.clan.clone()))
                .unwrap_or_else(|| if side == Side::Ct { "CT side".into() } else { "T side".into() })
        };

        Ok(ParsedDemo {
            team_a: team_name(Side::Ct),
            team_b: team_name(Side::T),
            score_ct_first_half_side: (ct, t),
            match_start_tick: match_start,
            data: MatchData { map, tick_rate, total_ticks, server_name, players, rounds, kills, damage, blinds, bomb },
            slots,
            parse_ms: t0.elapsed().as_millis(),
            version: PARSER_VERSION,
        })
    }
}

fn read_slots(
    mmap: &memmap2::Mmap,
    huf: &Vec<(u8, u8)>,
    real_player: &[String],
    names: &AHashMap<String, String>,
    tick: Tick,
) -> Option<Vec<PlayerSlot>> {
    let settings = ParserInputs {
        real_name_to_og_name: names.clone(),
        wanted_players: vec![],
        wanted_player_props: real_player.to_vec(),
        wanted_other_props: vec![],
        wanted_events: vec![],
        wanted_prop_states: AHashMap::default(),
        parse_ents: true,
        wanted_ticks: vec![tick],
        parse_projectiles: false,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        only_header: false,
        list_props: false,
        only_convars: false,
        huffman_lookup_table: huf,
        order_by_steamid: false,
        fallback_bytes: None,
    };
    let out = Parser::new(settings, ParsingMode::Normal).parse_demo(mmap).ok()?;
    let col = |friendly: &str| {
        let info = out.prop_controller.prop_infos.iter().find(|p| p.prop_friendly_name == friendly)?;
        out.df.get(&info.id).and_then(|c| c.data.clone())
    };
    let steamids = match col("steamid")? {
        VarVec::U64(v) => v,
        _ => return None,
    };
    let ints = |c: Option<VarVec>| -> Vec<Option<i32>> {
        match c {
            Some(VarVec::I32(v)) => v,
            Some(VarVec::U32(v)) => v.into_iter().map(|x| x.map(|x| x as i32)).collect(),
            _ => vec![],
        }
    };
    let entity = ints(col("entity_id"));
    let user = ints(col("user_id"));
    let clans: Vec<Option<String>> = match col("team_clan_name") {
        Some(VarVec::String(v)) => v,
        // Repeated strings come back dictionary-encoded.
        Some(VarVec::StrDict(d)) => d.codes.iter().map(|c| d.values.get(*c as usize).cloned()).collect(),
        _ => vec![],
    };
    let xhairs: Vec<Option<String>> = match col("crosshair_code") {
        Some(VarVec::String(v)) => v,
        Some(VarVec::StrDict(d)) => d.codes.iter().map(|c| d.values.get(*c as usize).cloned()).collect(),
        _ => vec![],
    };
    Some(
        steamids
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                Some(PlayerSlot {
                    steamid: s.filter(|v| *v != 0)?,
                    user_id: user.get(i).copied().flatten(),
                    entity_id: entity.get(i).copied().flatten(),
                    clan: clans.get(i).cloned().flatten().filter(|c| !c.trim().is_empty()),
                    crosshair: xhairs.get(i).cloned().flatten().filter(|c| c.starts_with("CSGO-")),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs against real demos when available (set CLIPFORGE_TEST_DEMOS to a folder of .dem files).
    #[test]
    fn parses_real_demos_if_present() {
        let Ok(dir) = std::env::var("CLIPFORGE_TEST_DEMOS") else { return };
        let mut n = 0;
        for entry in walk(Path::new(&dir)) {
            let d = DemoParser2.parse(&entry).unwrap_or_else(|e| panic!("{}: {e}", entry.display()));
            assert!(d.data.rounds.len() >= 13, "{}: rounds {}", entry.display(), d.data.rounds.len());
            assert_eq!(d.data.players.iter().filter(|p| p.start_side.is_some()).count(), 10, "{}", entry.display());
            assert!(d.data.kills.iter().all(|k| k.round >= 1));
            assert_eq!(d.slots.len(), 10, "{}: slots", entry.display());
            for s in &d.slots {
                println!("{} {:?} {:?}", s.steamid, d.data.players.iter().find(|p| p.steamid == s.steamid).map(|p| p.name.clone()), s.crosshair);
            }
            n += 1;
        }
        assert!(n > 0);
    }

    fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
        let mut v = vec![];
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walk(&p));
            } else if p.extension().is_some_and(|x| x == "dem") {
                v.push(p);
            }
        }
        v
    }

    #[test]
    fn rejects_non_demo() {
        let p = std::env::temp_dir().join("clipforge-not-a-demo.dem");
        std::fs::write(&p, b"hello world").unwrap();
        assert!(matches!(check_magic(&p), Err(DemoError::NotCs2)));
    }
}

#[cfg(test)]
mod clan_debug {
    /// `DEMO=<path> cargo test -p clipforge-demo -- --ignored print_clans`
    #[test]
    #[ignore]
    fn print_clans() {
        use super::*;
        let p = std::path::PathBuf::from(std::env::var("DEMO").unwrap());
        let d = DemoParser2.parse(&p).unwrap();
        eprintln!("TEAMS {} | {}", d.team_a, d.team_b);
    }
}

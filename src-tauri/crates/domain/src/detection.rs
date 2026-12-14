//! Deterministic kill grouping and event classification.

use crate::model::{Kill, MatchData, Side, SteamId, Tick};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    /// Read directly from demo event data.
    Confirmed,
    /// Computed by a documented heuristic.
    Inferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SequenceKind {
    Single,
    Double,
    Triple,
    Quad,
    Ace,
}

impl SequenceKind {
    pub fn from_count(n: usize) -> Self {
        match n {
            0 | 1 => Self::Single,
            2 => Self::Double,
            3 => Self::Triple,
            4 => Self::Quad,
            _ => Self::Ace,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "1K",
            Self::Double => "2K",
            Self::Triple => "3K",
            Self::Quad => "4K",
            Self::Ace => "ACE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Classification {
    pub tag: String,
    pub provenance: Provenance,
    /// Human-readable rule for inferred tags.
    pub rule: Option<String>,
}

impl Classification {
    fn confirmed(tag: &str) -> Self {
        Self { tag: tag.into(), provenance: Provenance::Confirmed, rule: None }
    }
    fn inferred(tag: &str, rule: &str) -> Self {
        Self { tag: tag.into(), provenance: Provenance::Inferred, rule: Some(rule.into()) }
    }
}

/// Consecutive kills by one player inside one round.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub id: String,
    #[serde(with = "crate::model::sid")]
    pub player: SteamId,
    pub round: u32,
    pub kind: SequenceKind,
    pub kills: Vec<Kill>,
    /// Tick at which the player died in this round, if any.
    pub player_death_tick: Option<Tick>,
    pub tags: Vec<Classification>,
}

impl Sequence {
    pub fn first_tick(&self) -> Tick {
        self.kills.first().map(|k| k.tick).unwrap_or_default()
    }
    pub fn last_tick(&self) -> Tick {
        self.kills.last().map(|k| k.tick).unwrap_or_default()
    }
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|c| c.tag == tag)
    }
}

/// Group `player`'s enemy kills into sequences.
///
/// Rule (deterministic): kills are sorted by tick; a new sequence starts when the
/// round changes or the gap to the previous kill exceeds `grouping_interval_s`.
/// Team kills are excluded. Every kill belongs to exactly one sequence.
pub fn detect_sequences(m: &MatchData, player: SteamId, grouping_interval_s: f64) -> Vec<Sequence> {
    let gap = m.seconds_to_ticks(grouping_interval_s);
    let mut own: Vec<&Kill> = m
        .kills
        .iter()
        .filter(|k| k.killer == Some(player) && k.victim != player && !k.is_team_kill())
        .collect();
    own.sort_by_key(|k| k.tick);

    let mut groups: Vec<Vec<Kill>> = Vec::new();
    for k in own {
        match groups.last_mut() {
            Some(g) if g.last().is_some_and(|p| p.round == k.round && k.tick - p.tick <= gap) => {
                g.push(k.clone())
            }
            _ => groups.push(vec![k.clone()]),
        }
    }

    let round_kill_totals = |round: u32| m.kills.iter().filter(|k| k.round == round && k.killer == Some(player) && !k.is_team_kill()).count();

    groups
        .into_iter()
        .map(|kills| {
            let round = kills[0].round;
            let death = m.kills.iter().find(|k| k.round == round && k.victim == player).map(|k| k.tick);
            let mut tags = classify(m, player, &kills);
            if round_kill_totals(round) >= 5 && kills.len() < 5 {
                tags.push(Classification::confirmed("round_ace_part"));
            }
            Sequence {
                id: format!("r{}-t{}-{}", round, kills[0].tick, player),
                player,
                round,
                kind: SequenceKind::from_count(kills.len()),
                kills,
                player_death_tick: death,
                tags,
            }
        })
        .collect()
}

fn classify(m: &MatchData, player: SteamId, kills: &[Kill]) -> Vec<Classification> {
    let mut tags = Vec::new();
    let round = kills[0].round;
    if kills.len() >= 2 {
        tags.push(Classification::confirmed("multi_kill"));
    }
    if kills.iter().all(|k| k.headshot) {
        tags.push(Classification::confirmed("headshot"));
    }
    if kills.iter().any(|k| k.penetrated > 0) {
        tags.push(Classification::confirmed("wallbang"));
    }
    if kills.iter().any(|k| k.noscope) {
        tags.push(Classification::confirmed("noscope"));
    }
    if kills.iter().any(|k| k.thru_smoke) {
        tags.push(Classification::confirmed("through_smoke"));
    }

    let round_kills: Vec<&Kill> = {
        let mut v: Vec<&Kill> = m.kills.iter().filter(|k| k.round == round).collect();
        v.sort_by_key(|k| k.tick);
        v
    };
    if round_kills.first().is_some_and(|k| k.killer == Some(player) && kills.iter().any(|o| o.tick == k.tick && o.victim == k.victim)) {
        tags.push(Classification::confirmed("opening_kill"));
    }

    // Trade: one of the victims killed a teammate of `player` within 5 s before.
    let trade_window = m.seconds_to_ticks(5.0);
    let side = kills[0].killer_side;
    if kills.iter().any(|k| {
        round_kills.iter().any(|p| {
            p.killer == Some(k.victim) && p.victim != player && p.victim_side == side && k.tick - p.tick >= 0 && k.tick - p.tick <= trade_window
        })
    }) {
        tags.push(Classification::inferred("trade_kill", "victim killed a teammate within 5 s before"));
    }

    // Clutch (1vN): at the first kill, player is the last alive on their side and N >= 2 enemies alive.
    if let Some(side) = side {
        let first = kills[0].tick;
        let alive = |s: Side| {
            let dead = round_kills.iter().filter(|k| k.tick < first && k.victim_side == Some(s)).count() as i32;
            5 - dead
        };
        let (mine, theirs) = (alive(side), alive(if side == Side::T { Side::Ct } else { Side::T }));
        if mine == 1 && theirs >= 2 {
            tags.push(Classification::inferred(&format!("clutch_1v{theirs}"), "player was last alive vs ≥2 enemies at first kill (assumes 5v5)"));
        }

        // Round-winning: last kill of the round, player's side won, player's kill ended it.
        if let (Some(r), Some(last)) = (m.round(round), round_kills.last()) {
            let mine_last = kills.iter().any(|k| k.tick == last.tick && k.victim == last.victim);
            if mine_last && r.winner == Some(side) && r.end_tick - last.tick <= m.seconds_to_ticks(1.0) {
                tags.push(Classification::inferred("round_winning", "final kill of a round the player's side won by elimination"));
            }
        }
    }
    tags
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::*;

    pub fn kill(tick: Tick, round: u32, killer: SteamId, victim: SteamId, hs: bool) -> Kill {
        let side = |id: SteamId| if id < 100 { Side::Ct } else { Side::T };
        Kill {
            tick,
            round,
            killer: Some(killer),
            killer_name: format!("p{killer}"),
            killer_side: Some(side(killer)),
            victim,
            victim_name: format!("p{victim}"),
            victim_side: Some(side(victim)),
            weapon: "ak47".into(),
            headshot: hs,
            penetrated: 0,
            thru_smoke: false,
            noscope: false,
            attacker_blind: false,
            in_air: false,
            assister: None,
            assisted_flash: false,
        }
    }

    pub fn fixture(kills: Vec<Kill>) -> MatchData {
        let players = (1..=5).chain(101..=105).map(|id| Player {
            steamid: id,
            name: format!("p{id}"),
            start_side: Some(if id < 100 { Side::Ct } else { Side::T }),
            kills: kills.iter().filter(|k| k.killer == Some(id)).count() as u32,
            deaths: kills.iter().filter(|k| k.victim == id).count() as u32,
            headshot_kills: 0,
        });
        MatchData {
            map: "de_mirage".into(),
            tick_rate: 64.0,
            total_ticks: 200_000,
            server_name: "test".into(),
            players: players.collect(),
            rounds: (1..=3)
                .map(|n| Round {
                    number: n,
                    start_tick: (n as i32 - 1) * 10_000,
                    freeze_end_tick: (n as i32 - 1) * 10_000 + 1_000,
                    end_tick: n as i32 * 10_000 - 500,
                    winner: Some(Side::Ct),
                    reason: None,
                })
                .collect(),
            kills,
            damage: vec![],
            blinds: vec![],
            bomb: vec![],
        }
    }

    #[test]
    fn groups_by_interval_and_round() {
        let m = fixture(vec![
            kill(2000, 1, 1, 101, true),
            kill(2000 + 64 * 3, 1, 1, 102, true),
            kill(2000 + 64 * 20, 1, 1, 103, false), // 17 s gap → new sequence
            kill(12_000, 2, 1, 104, false),
        ]);
        let s = detect_sequences(&m, 1, 8.0);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].kind, SequenceKind::Double);
        assert!(s[0].has_tag("headshot"));
        assert!(s[0].has_tag("opening_kill"));
        assert_eq!(s[1].kind, SequenceKind::Single);
        assert_eq!(s[2].round, 2);
    }

    #[test]
    fn exact_interval_boundary_is_inclusive() {
        let m = fixture(vec![kill(2000, 1, 1, 101, false), kill(2000 + 512, 1, 1, 102, false)]);
        assert_eq!(detect_sequences(&m, 1, 8.0).len(), 1);
        assert_eq!(detect_sequences(&m, 1, 7.9).len(), 2);
    }

    #[test]
    fn team_kills_and_other_players_are_excluded() {
        let m = fixture(vec![kill(2000, 1, 1, 2, false), kill(2100, 1, 3, 101, false)]);
        assert!(detect_sequences(&m, 1, 8.0).is_empty());
    }

    #[test]
    fn ace_and_round_winning() {
        let ks: Vec<Kill> = (0..5).map(|i| kill(3000 + i * 64, 1, 1, 101 + i as u64, false)).collect();
        let mut m = fixture(ks);
        m.rounds[0].end_tick = 3000 + 4 * 64 + 10;
        let s = detect_sequences(&m, 1, 8.0);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].kind, SequenceKind::Ace);
        assert!(s[0].has_tag("round_winning"));
    }

    #[test]
    fn clutch_and_trade_inferred() {
        let m = fixture(vec![
            kill(2000, 1, 101, 2, false),
            kill(2010, 1, 101, 3, false),
            kill(2020, 1, 102, 4, false),
            kill(2030, 1, 102, 5, false),
            kill(2100, 1, 1, 101, false),
        ]);
        let s = detect_sequences(&m, 1, 8.0);
        let clutch = s[0].tags.iter().find(|c| c.tag.starts_with("clutch")).unwrap();
        assert_eq!(clutch.tag, "clutch_1v5");
        assert_eq!(clutch.provenance, Provenance::Inferred);
        assert!(s[0].has_tag("trade_kill"));
    }

    #[test]
    fn records_player_death() {
        let m = fixture(vec![kill(2000, 1, 1, 101, false), kill(2300, 1, 102, 1, false)]);
        assert_eq!(detect_sequences(&m, 1, 8.0)[0].player_death_tick, Some(2300));
    }
}

//! Per-player match statistics computed from parsed events.
//!
//! Definitions follow common community conventions:
//! * ADR – damage to enemies (capped at remaining HP) per round.
//! * KAST – % of rounds with a Kill, Assist, Survival or being Traded (5 s window).
//! * Entry – first kill / first death of a round.
//! * Clutch – last alive of the team against ≥ 1 enemy, and the team wins the round.
//! * Rating – HLTV Rating 1.0 (public formula). Rating 2.0 is proprietary and is not imitated.

use crate::model::{BombKind, MatchData, Side, SteamId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerStats {
    #[serde(with = "crate::model::sid")]
    pub steamid: SteamId,
    pub name: String,
    pub start_side: Option<Side>,
    pub rounds: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub flash_assists: u32,
    pub headshot_kills: u32,
    pub hs_pct: f64,
    pub kd: f64,
    pub adr: f64,
    pub kast: f64,
    pub kpr: f64,
    pub entry_kills: u32,
    pub entry_deaths: u32,
    pub trade_kills: u32,
    pub multi: [u32; 5],
    pub clutches_won: u32,
    pub clutches_played: u32,
    pub utility_damage: u32,
    pub enemies_flashed: u32,
    pub flash_duration_s: f64,
    pub wallbang_kills: u32,
    pub awp_kills: u32,
    pub plants: u32,
    pub defuses: u32,
    pub rating: f64,
}

/// Side a player is on in round `n`, given the side they started on (MR12, 3-round OT halves,
/// first OT half keeps the second-half side).
pub fn side_in_round(start: Side, n: u32) -> Side {
    let flip = if n <= 12 {
        false
    } else if n <= 24 {
        true
    } else {
        (n - 25) / 3 % 2 == 0
    };
    if flip {
        start.other()
    } else {
        start
    }
}

const TRADE_WINDOW_S: f64 = 5.0;

pub fn compute(m: &MatchData) -> Vec<PlayerStats> {
    let trade = m.seconds_to_ticks(TRADE_WINDOW_S);
    let rounds_played = m.rounds.len() as u32;
    let roster: Vec<_> = m.players.iter().filter(|p| p.start_side.is_some()).collect();
    let mut by_id: HashMap<SteamId, PlayerStats> = roster
        .iter()
        .map(|p| (p.steamid, PlayerStats { steamid: p.steamid, name: p.name.clone(), start_side: p.start_side, rounds: rounds_played, ..Default::default() }))
        .collect();
    let side_of = |id: SteamId, round: u32| roster.iter().find(|p| p.steamid == id).and_then(|p| p.start_side).map(|s| side_in_round(s, round));

    for r in &m.rounds {
        let kills: Vec<_> = m.kills.iter().filter(|k| k.round == r.number && !k.is_team_kill() && k.killer != Some(k.victim)).collect();
        let mut kast: HashSet<SteamId> = HashSet::new();
        let mut round_kills: HashMap<SteamId, u32> = HashMap::new();
        let mut alive: HashMap<Side, HashSet<SteamId>> = HashMap::new();
        for p in &roster {
            if let Some(s) = side_of(p.steamid, r.number) {
                alive.entry(s).or_default().insert(p.steamid);
            }
        }
        let mut clutcher: HashMap<Side, SteamId> = HashMap::new();

        for (i, k) in kills.iter().enumerate() {
            if let Some(killer) = k.killer {
                *round_kills.entry(killer).or_default() += 1;
                kast.insert(killer);
                if let Some(s) = by_id.get_mut(&killer) {
                    if i == 0 {
                        s.entry_kills += 1;
                    }
                    if k.penetrated > 0 {
                        s.wallbang_kills += 1;
                    }
                    if k.weapon == "awp" {
                        s.awp_kills += 1;
                    }
                }
                // Trade: this victim killed a teammate of `killer` within the window.
                let traded = kills[..i].iter().rev().take_while(|p| k.tick - p.tick <= trade).find(|p| p.killer == Some(k.victim));
                if let Some(prev) = traded {
                    kast.insert(prev.victim);
                    if let Some(s) = by_id.get_mut(&killer) {
                        s.trade_kills += 1;
                    }
                }
            }
            if i == 0 {
                if let Some(s) = by_id.get_mut(&k.victim) {
                    s.entry_deaths += 1;
                }
            }
            if let Some(a) = k.assister {
                kast.insert(a);
                if let Some(s) = by_id.get_mut(&a) {
                    s.assists += 1;
                    s.flash_assists += u32::from(k.assisted_flash);
                }
            }
            if let Some(side) = side_of(k.victim, r.number) {
                let enemies = alive.get(&side.other()).map_or(0, |e| e.len());
                if let Some(set) = alive.get_mut(&side) {
                    set.remove(&k.victim);
                    if set.len() == 1 && enemies >= 1 && !clutcher.contains_key(&side) {
                        clutcher.insert(side, *set.iter().next().unwrap());
                    }
                }
            }
        }
        for set in alive.values() {
            kast.extend(set.iter().copied());
        }
        for (side, id) in clutcher {
            if let Some(s) = by_id.get_mut(&id) {
                s.clutches_played += 1;
                s.clutches_won += u32::from(r.winner == Some(side));
            }
        }
        for (id, n) in round_kills {
            if let Some(s) = by_id.get_mut(&id) {
                s.multi[(n.min(5) - 1) as usize] += 1;
            }
        }
        for id in kast {
            if let Some(s) = by_id.get_mut(&id) {
                s.kast += 1.0;
            }
        }
    }

    for d in m.damage.iter().filter(|d| !d.team_damage) {
        if let Some(s) = d.attacker.and_then(|a| by_id.get_mut(&a)) {
            s.adr += d.health as f64;
            if d.is_utility() {
                s.utility_damage += d.health;
            }
        }
    }
    let mut flashed: HashSet<(SteamId, SteamId, Tick)> = HashSet::new();
    for b in m.blinds.iter().filter(|b| !b.team_flash && b.duration_s >= 0.7) {
        if let Some(a) = b.attacker {
            if flashed.insert((a, b.victim, b.tick)) {
                if let Some(s) = by_id.get_mut(&a) {
                    s.enemies_flashed += 1;
                    s.flash_duration_s += b.duration_s;
                }
            }
        }
    }
    for e in &m.bomb {
        if let Some(s) = e.player.and_then(|p| by_id.get_mut(&p)) {
            match e.kind {
                BombKind::Planted => s.plants += 1,
                BombKind::Defused => s.defuses += 1,
                BombKind::Exploded => {}
            }
        }
    }

    let mut out: Vec<PlayerStats> = by_id
        .into_values()
        .map(|mut s| {
            let src = roster.iter().find(|p| p.steamid == s.steamid).unwrap();
            s.kills = src.kills;
            s.deaths = src.deaths;
            s.headshot_kills = src.headshot_kills;
            let r = s.rounds.max(1) as f64;
            s.hs_pct = if s.kills > 0 { s.headshot_kills as f64 * 100.0 / s.kills as f64 } else { 0.0 };
            s.kd = s.kills as f64 / (s.deaths.max(1) as f64);
            s.adr /= r;
            s.kast = s.kast * 100.0 / r;
            s.kpr = s.kills as f64 / r;
            let survival = (r - s.deaths as f64) / r;
            let mk = (s.multi[0] + 4 * s.multi[1] + 9 * s.multi[2] + 16 * s.multi[3] + 25 * s.multi[4]) as f64 / r;
            s.rating = (s.kpr / 0.679 + 0.7 * survival / 0.317 + mk / 1.277) / 2.7;
            s
        })
        .collect();
    out.sort_by(|a, b| b.rating.total_cmp(&a.rating));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::tests::{fixture, kill};

    #[test]
    fn sides_flip_at_half_and_overtime() {
        assert_eq!(side_in_round(Side::Ct, 1), Side::Ct);
        assert_eq!(side_in_round(Side::Ct, 13), Side::T);
        assert_eq!(side_in_round(Side::Ct, 25), Side::T);
        assert_eq!(side_in_round(Side::Ct, 28), Side::Ct);
    }

    #[test]
    fn entries_multikills_trades_and_rating() {
        // Round 1: p1 kills 101 (entry), 102 kills p1, p2 trades 102 within 2 s.
        let m = fixture(vec![kill(2000, 1, 1, 101, true), kill(2100, 1, 102, 1, false), kill(2228, 1, 2, 102, false), kill(12_000, 2, 1, 103, true), kill(12_050, 2, 1, 104, false)]);
        let s = compute(&m);
        let p1 = s.iter().find(|p| p.steamid == 1).unwrap();
        let p2 = s.iter().find(|p| p.steamid == 2).unwrap();
        assert_eq!(p1.entry_kills, 2);
        assert_eq!(p1.multi[1], 1, "one 2K round");
        assert_eq!(p2.trade_kills, 1);
        assert!(p1.kast > 99.0, "kill in every round");
        assert!(p1.rating > p2.rating);
        let v = s.iter().find(|p| p.steamid == 101).unwrap();
        assert_eq!(v.entry_deaths, 1);
    }
}

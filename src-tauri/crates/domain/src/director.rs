//! Broadcast director for full-match recording: decides whose POV the camera shows,
//! round by round, the way an e-sports observer would.
//!
//! Rules:
//! - Before every kill (and bomb plant/defuse) the camera moves to the acting player
//!   `lead_kill_s` early, so the action is seen building up.
//! - If shots are too close together, a cut never lands later than `lead_death_s` before the
//!   kill; when the watched player is the one who dies, that guarantees the camera is on the
//!   killer `lead_death_s` before the death.
//! - Shots last at least `min_shot_s` unless a kill would otherwise be missed.
//! - Only players alive at the cut moment are chosen.

use crate::model::{BombKind, MatchData, Round, SteamId, Tick};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DirectorCfg {
    pub lead_kill_s: f64,
    pub lead_death_s: f64,
    pub min_shot_s: f64,
}

impl Default for DirectorCfg {
    fn default() -> Self {
        Self { lead_kill_s: 2.0, lead_death_s: 0.7, min_shot_s: 1.2 }
    }
}

/// One camera change inside a round: from `tick` on, watch `target`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub tick: Tick,
    #[serde(with = "crate::model::sid")]
    pub target: SteamId,
    pub name: String,
}

struct Beat {
    tick: Tick,
    actor: SteamId,
    name: String,
}

/// Tick at which `p` dies in round `r` (None = survives).
fn death_tick(m: &MatchData, r: &Round, p: SteamId) -> Option<Tick> {
    m.kills.iter().filter(|k| k.round == r.number && k.victim == p).map(|k| k.tick).min()
}

/// Camera cuts for one round over `[start, end]`. The first cut is at `start`.
pub fn direct_round(m: &MatchData, r: &Round, start: Tick, end: Tick, cfg: &DirectorCfg) -> Vec<Cut> {
    let lead = m.seconds_to_ticks(cfg.lead_kill_s);
    let late = m.seconds_to_ticks(cfg.lead_death_s);
    let min_shot = m.seconds_to_ticks(cfg.min_shot_s);
    let mut beats: Vec<Beat> = m
        .kills
        .iter()
        .filter(|k| k.round == r.number && !k.is_team_kill() && k.tick >= start && k.tick <= end)
        .filter_map(|k| Some(Beat { tick: k.tick, actor: k.killer.filter(|&a| a != k.victim)?, name: k.killer_name.clone() }))
        .collect();
    beats.extend(
        m.bomb
            .iter()
            .filter(|b| b.round == r.number && b.kind != BombKind::Exploded && b.tick >= start && b.tick <= end)
            .filter_map(|b| Some(Beat { tick: b.tick, actor: b.player?, name: b.player_name.clone() })),
    );
    beats.sort_by_key(|b| b.tick);

    let alive = |p: SteamId, t: Tick| death_tick(m, r, p).is_none_or(|d| d > t);
    // Opening shot: whoever acts first; without any action, the first player alive.
    let first = beats.first().map(|b| (b.actor, b.name.clone())).or_else(|| {
        m.players.iter().filter(|p| p.start_side.is_some() && alive(p.steamid, start)).map(|p| (p.steamid, p.name.clone())).next()
    });
    let Some((first_id, first_name)) = first else { return vec![] };
    let mut cuts = vec![Cut { tick: start, target: first_id, name: first_name }];

    for b in &beats {
        let last = cuts.last().unwrap();
        if last.target == b.actor {
            continue;
        }
        // As early as the lead allows, but keep the current shot on screen for a moment…
        let mut t = (b.tick - lead).max(last.tick + min_shot).max(start);
        // …unless that would show the action too late.
        if t > b.tick - late {
            t = (b.tick - late).max(last.tick + 1);
        }
        if t >= b.tick || !alive(b.actor, t) {
            continue;
        }
        // The previous target may have only just been chosen; replace a cut at the same tick.
        if cuts.last().unwrap().tick == t {
            cuts.pop();
        }
        cuts.push(Cut { tick: t, target: b.actor, name: b.name.clone() });
    }

    // Never stay on a dead player: after an unexplained death (fall damage, bomb), move to
    // a living teammate of the side that is still in the round.
    let mut i = 0;
    while i < cuts.len() {
        let next = cuts.get(i + 1).map(|c| c.tick).unwrap_or(end);
        if let Some(d) = death_tick(m, r, cuts[i].target).filter(|&d| d < next) {
            let killer = m.kills.iter().find(|k| k.round == r.number && k.victim == cuts[i].target && k.tick == d).and_then(|k| k.killer.filter(|&a| a != k.victim).map(|a| (a, k.killer_name.clone())));
            let pick = killer.filter(|(a, _)| alive(*a, d + 1)).or_else(|| {
                m.players.iter().filter(|p| p.start_side.is_some() && alive(p.steamid, d + 1)).map(|p| (p.steamid, p.name.clone())).next()
            });
            if let Some((a, n)) = pick {
                let t = (d - late).max(cuts[i].tick + 1);
                if t < next {
                    cuts.insert(i + 1, Cut { tick: t, target: a, name: n });
                }
            }
        }
        i += 1;
    }
    cuts.dedup_by(|b, a| a.target == b.target);
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kill, Player, Side};

    fn kill(tick: Tick, killer: SteamId, victim: SteamId) -> Kill {
        Kill {
            tick,
            round: 1,
            killer: Some(killer),
            killer_name: format!("p{killer}"),
            killer_side: Some(if killer <= 5 { Side::Ct } else { Side::T }),
            victim,
            victim_name: format!("p{victim}"),
            victim_side: Some(if victim <= 5 { Side::Ct } else { Side::T }),
            ..Kill::default()
        }
    }

    fn data(kills: Vec<Kill>) -> MatchData {
        MatchData {
            tick_rate: 64.0,
            total_ticks: 100_000,
            players: (1..=10).map(|i| Player { steamid: i, name: format!("p{i}"), start_side: Some(if i <= 5 { Side::Ct } else { Side::T }), ..Player::default() }).collect(),
            rounds: vec![Round { number: 1, start_tick: 0, freeze_end_tick: 1000, end_tick: 9000, ..Round::default() }],
            kills,
            ..MatchData::default()
        }
    }

    #[test]
    fn cuts_to_the_killer_two_seconds_before_the_kill() {
        let m = data(vec![kill(3000, 1, 6), kill(6000, 7, 2)]);
        let c = direct_round(&m, &m.rounds[0], 1000, 9000, &DirectorCfg::default());
        assert_eq!(c[0].target, 1);
        assert_eq!(c[1].target, 7);
        assert_eq!(c[1].tick, 6000 - 128);
    }

    #[test]
    fn close_kills_still_reach_the_killer_before_the_kill() {
        // p7 kills p1 (the watched player) half a second after p1's own kill.
        let m = data(vec![kill(3000, 1, 6), kill(3032, 7, 1)]);
        let c = direct_round(&m, &m.rounds[0], 1000, 9000, &DirectorCfg::default());
        let to7 = c.iter().find(|x| x.target == 7).unwrap();
        assert!(to7.tick <= 3032 - 44, "cut at {}", to7.tick);
        assert!(to7.tick > 1000);
    }

    #[test]
    fn never_watches_a_dead_player() {
        let m = data(vec![kill(3000, 1, 6), kill(5000, 8, 1)]);
        let c = direct_round(&m, &m.rounds[0], 1000, 9000, &DirectorCfg::default());
        for (i, cut) in c.iter().enumerate() {
            let next = c.get(i + 1).map(|x| x.tick).unwrap_or(9000);
            let dead = m.kills.iter().any(|k| k.victim == cut.target && k.tick < next && k.tick < cut.tick);
            assert!(!dead, "{cut:?} is dead");
        }
        assert_eq!(c.last().unwrap().target, 8);
    }

    #[test]
    fn multi_kill_keeps_the_camera_on_the_killer() {
        let m = data(vec![kill(3000, 1, 6), kill(3100, 1, 7), kill(3300, 1, 8)]);
        let c = direct_round(&m, &m.rounds[0], 1000, 9000, &DirectorCfg::default());
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].target, 1);
    }

    #[test]
    fn cuts_stay_inside_the_round_and_respect_min_shot() {
        let m = data(vec![kill(2000, 1, 6), kill(2400, 7, 2), kill(2800, 3, 8), kill(5000, 9, 3)]);
        let c = direct_round(&m, &m.rounds[0], 1000, 9000, &DirectorCfg::default());
        assert!(c.iter().all(|x| (1000..=9000).contains(&x.tick)));
        for w in c.windows(2) {
            assert!(w[1].tick > w[0].tick);
        }
    }
}

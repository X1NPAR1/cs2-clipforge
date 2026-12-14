//! Clip planning: turns sequences into an exact list of outputs with tick ranges.

use crate::detection::{detect_sequences, Sequence, SequenceKind};
use crate::model::{Kill, MatchData, SteamId, Tick};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipMode {
    /// A: one clip per kill.
    AllKills,
    /// B: 2K and up.
    MultiKills,
    /// C: multi-kills, clutches, headshot sequences, wallbangs, round winners.
    BestMoments,
    /// D: rule builder.
    Custom,
    /// E: every qualifying kill and event, grouped where possible.
    EveryEligible,
    /// F: whole-match recap — every kill, plant and defuse of every player, dead time cut out.
    /// The chosen player is ignored; each segment uses the acting player's POV.
    MatchRecap,
    /// G: the whole match like a broadcast — every round from freeze end to round end, with
    /// the camera cutting between players (see `director`).
    FullMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    Individual,
    Grouped,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "victims")]
pub enum PovSelection {
    /// Every eliminated opponent.
    AllEnemies,
    /// Only the first victim of each sequence.
    FirstEliminated,
    /// Hand-picked victims (SteamIDs).
    Picked(#[serde(with = "crate::model::sid::vec")] Vec<SteamId>),
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomRules {
    pub min_kills: usize,
    pub headshot_only: bool,
    /// Lower-case weapon name fragments; empty = any.
    pub weapons: Vec<String>,
    pub rounds: Vec<u32>,
}

impl Default for CustomRules {
    fn default() -> Self {
        Self { min_kills: 1, headshot_only: false, weapons: vec![], rounds: vec![] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSettings {
    pub mode: ClipMode,
    pub grouping: Grouping,
    pub grouping_interval_s: f64,
    pub user_pov: bool,
    pub enemy_pov: PovSelection,
    pub user_pre_s: f64,
    pub user_post_s: f64,
    pub user_post_death_s: f64,
    pub enemy_pre_s: f64,
    pub enemy_post_s: f64,
    pub round_end_tail_s: f64,
    pub max_clips: Option<usize>,
    pub custom: CustomRules,
    /// Full-match camera timing.
    #[serde(default)]
    pub director: crate::director::DirectorCfg,
    /// Sequence ids the user unticked in the plan; they stay listed but produce no clips.
    #[serde(default)]
    pub excluded: Vec<String>,
}

impl Default for PlanSettings {
    fn default() -> Self {
        Self {
            mode: ClipMode::MultiKills,
            grouping: Grouping::Grouped,
            grouping_interval_s: 8.0,
            user_pov: true,
            enemy_pov: PovSelection::AllEnemies,
            user_pre_s: 7.0,
            user_post_s: 5.0,
            user_post_death_s: 2.0,
            enemy_pre_s: 4.0,
            enemy_post_s: 1.0,
            round_end_tail_s: 2.0,
            max_clips: None,
            custom: CustomRules::default(),
            director: crate::director::DirectorCfg::default(),
            excluded: vec![],
        }
    }
}

impl PlanSettings {
    /// Returns a list of validation problems; empty means valid.
    pub fn validate(&self) -> Vec<String> {
        let mut e = vec![];
        let ranges = [
            ("grouping_interval_s", self.grouping_interval_s, 0.5, 60.0),
            ("user_pre_s", self.user_pre_s, 0.0, 30.0),
            ("user_post_s", self.user_post_s, 0.0, 30.0),
            ("user_post_death_s", self.user_post_death_s, 0.0, 10.0),
            ("enemy_pre_s", self.enemy_pre_s, 0.5, 30.0),
            ("enemy_post_s", self.enemy_post_s, 0.0, 10.0),
            ("round_end_tail_s", self.round_end_tail_s, 0.0, 10.0),
        ];
        for (name, v, lo, hi) in ranges {
            if !(lo..=hi).contains(&v) || v.is_nan() {
                e.push(format!("{name} must be between {lo} and {hi} (got {v})"));
            }
        }
        if !self.user_pov && self.enemy_pov == PovSelection::None {
            e.push("select at least one POV".into());
        }
        e
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PovKind {
    User,
    Enemy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedClip {
    pub id: String,
    pub sequence_id: String,
    pub pov: PovKind,
    /// Whose first-person view is recorded.
    #[serde(with = "crate::model::sid")]
    pub pov_steamid: SteamId,
    pub pov_name: String,
    pub round: u32,
    pub start_tick: Tick,
    pub end_tick: Tick,
    pub duration_s: f64,
    pub category: String,
    pub weapon: String,
    pub kill_ticks: Vec<Tick>,
    pub tags: Vec<String>,
    /// For enemy POV: the death tick, so capture can stop safely if the camera switches.
    pub death_tick: Option<Tick>,
    /// Full match: camera cuts inside this clip (the first one is the opening shot).
    #[serde(default)]
    pub switches: Vec<crate::director::Cut>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipPlan {
    #[serde(with = "crate::model::sid")]
    pub player: SteamId,
    pub player_name: String,
    pub sequences: Vec<Sequence>,
    pub clips: Vec<PlannedClip>,
    pub total_duration_s: f64,
}

const RECAP_PRE_S: f64 = 3.0;
const RECAP_POST_S: f64 = 1.5;

/// One recap beat: who acts, when, and what happened.
struct Beat {
    tick: Tick,
    actor: SteamId,
    actor_name: String,
    label: String,
    tags: Vec<String>,
    weapon: String,
}

/// Match recap: per round, every kill (killer's POV) and bomb plant/defuse (planter's/defuser's
/// POV). Consecutive beats by the same player within the grouping interval share one segment;
/// segments never overlap, and nothing between beats is recorded, so empty time is skipped.
pub fn plan_recap(m: &MatchData, s: &PlanSettings) -> ClipPlan {
    use crate::model::BombKind;
    let gap = m.seconds_to_ticks(s.grouping_interval_s.min(5.0));
    let (pre, post) = (m.seconds_to_ticks(RECAP_PRE_S), m.seconds_to_ticks(RECAP_POST_S));
    let mut clips = vec![];
    for r in &m.rounds {
        let mut beats: Vec<Beat> = m
            .kills
            .iter()
            .filter(|k| k.round == r.number && !k.is_team_kill())
            .filter_map(|k| {
                let actor = k.killer.filter(|&a| a != k.victim)?;
                let mut tags = vec![];
                if k.headshot {
                    tags.push("headshot".to_string());
                }
                if k.penetrated > 0 {
                    tags.push("wallbang".into());
                }
                if k.noscope {
                    tags.push("noscope".into());
                }
                if k.thru_smoke {
                    tags.push("through_smoke".into());
                }
                Some(Beat { tick: k.tick, actor, actor_name: k.killer_name.clone(), label: "kill".into(), tags, weapon: k.weapon.clone() })
            })
            .collect();
        beats.extend(m.bomb.iter().filter(|b| b.round == r.number && b.kind != BombKind::Exploded).filter_map(|b| {
            Some(Beat {
                tick: b.tick,
                actor: b.player?,
                actor_name: b.player_name.clone(),
                label: if b.kind == BombKind::Planted { "plant".into() } else { "defuse".into() },
                tags: vec![if b.kind == BombKind::Planted { "plant".into() } else { "defuse".into() }],
                weapon: "c4".into(),
            })
        }));
        beats.sort_by_key(|b| b.tick);

        let floor = r.freeze_end_tick.max(0);
        let ceil = (r.end_tick + m.seconds_to_ticks(s.round_end_tail_s)).min(m.total_ticks);
        let mut groups: Vec<Vec<&Beat>> = vec![];
        for b in &beats {
            match groups.last_mut() {
                Some(g) if g[0].actor == b.actor && b.tick - g.last().unwrap().tick <= gap => g.push(b),
                _ => groups.push(vec![b]),
            }
        }
        let mut prev_end = floor;
        for (i, g) in groups.iter().enumerate() {
            let first = g[0].tick;
            let last = g.last().unwrap().tick;
            // Do not reach back before the previous segment's end, but always keep 1 s of lead-in.
            let start = (first - pre).max(prev_end).max(floor).min(first - m.seconds_to_ticks(1.0));
            let end = (last + post).min(ceil).max(last + 1);
            prev_end = end;
            let kills = g.iter().filter(|b| b.label == "kill").count();
            let mut tags: Vec<String> = g.iter().flat_map(|b| b.tags.clone()).collect();
            tags.sort();
            tags.dedup();
            clips.push(PlannedClip {
                id: format!("recap-r{}-{i}", r.number),
                sequence_id: format!("recap-r{}", r.number),
                pov: PovKind::User,
                pov_steamid: g[0].actor,
                pov_name: g[0].actor_name.clone(),
                round: r.number,
                start_tick: start,
                end_tick: end,
                duration_s: m.ticks_to_seconds(end - start),
                category: if kills > 1 { format!("{kills}K") } else if kills == 1 { "1K".into() } else { g[0].label.clone() },
                weapon: g.last().unwrap().weapon.clone(),
                kill_ticks: g.iter().map(|b| b.tick).collect(),
                tags,
                death_tick: None,
                switches: vec![],
            });
        }
    }
    if let Some(n) = s.max_clips {
        clips.truncate(n);
    }
    let total_duration_s = clips.iter().map(|c| c.duration_s).sum();
    ClipPlan { player: 0, player_name: "Match recap".into(), sequences: vec![], clips, total_duration_s }
}

/// Full match: one clip per round (freeze end → round end + tail) with director cuts.
pub fn plan_full_match(m: &MatchData, s: &PlanSettings) -> ClipPlan {
    let cfg = s.director;
    let mut clips = vec![];
    for r in &m.rounds {
        let start = r.freeze_end_tick.max(0);
        let end = (r.end_tick + m.seconds_to_ticks(s.round_end_tail_s)).min(m.total_ticks);
        if end - start < m.seconds_to_ticks(2.0) {
            continue;
        }
        let cuts = crate::director::direct_round(m, r, start, end, &cfg);
        let Some(first) = cuts.first().cloned() else { continue };
        let kills = m.kills.iter().filter(|k| k.round == r.number).count();
        clips.push(PlannedClip {
            id: format!("full-r{}", r.number),
            sequence_id: format!("full-r{}", r.number),
            pov: PovKind::User,
            pov_steamid: first.target,
            pov_name: first.name.clone(),
            round: r.number,
            start_tick: start,
            end_tick: end,
            duration_s: m.ticks_to_seconds(end - start),
            category: format!("R{}", r.number),
            weapon: String::new(),
            kill_ticks: vec![],
            tags: vec!["full_match".into(), format!("{kills} kills")],
            death_tick: None,
            switches: cuts,
        });
    }
    if let Some(n) = s.max_clips {
        clips.truncate(n);
    }
    let total_duration_s = clips.iter().map(|c| c.duration_s).sum();
    ClipPlan { player: 0, player_name: "Full match".into(), sequences: vec![], clips, total_duration_s }
}

fn qualifies(seq: &Sequence, s: &PlanSettings) -> bool {
    match s.mode {
        ClipMode::MatchRecap | ClipMode::FullMatch => false,
        ClipMode::AllKills | ClipMode::EveryEligible => true,
        ClipMode::MultiKills => seq.kills.len() >= 2,
        ClipMode::BestMoments => {
            seq.kills.len() >= 2
                || seq.tags.iter().any(|t| {
                    t.tag.starts_with("clutch") || matches!(t.tag.as_str(), "wallbang" | "round_winning" | "noscope" | "through_smoke")
                })
        }
        ClipMode::Custom => {
            let c = &s.custom;
            seq.kills.len() >= c.min_kills
                && (!c.headshot_only || seq.kills.iter().all(|k| k.headshot))
                && (c.weapons.is_empty() || seq.kills.iter().any(|k| c.weapons.iter().any(|w| k.weapon.to_lowercase().contains(w))))
                && (c.rounds.is_empty() || c.rounds.contains(&seq.round))
        }
    }
}

fn single(seq: &Sequence, k: &Kill) -> Sequence {
    Sequence {
        id: format!("{}-k{}", seq.id, k.tick),
        kind: SequenceKind::Single,
        kills: vec![k.clone()],
        ..seq.clone()
    }
}

/// Build the clip plan for `player`.
///
/// De-duplication rule: each kill is in at most one grouped clip and one individual clip;
/// in `Both` mode a single-kill sequence produces only one user clip. Enemy POV clips are
/// keyed by (victim, death tick) so a victim is never rendered twice for the same death.
pub fn plan_clips(m: &MatchData, player: SteamId, s: &PlanSettings) -> ClipPlan {
    if s.mode == ClipMode::MatchRecap {
        return plan_recap(m, s);
    }
    if s.mode == ClipMode::FullMatch {
        return plan_full_match(m, s);
    }
    let all = detect_sequences(m, player, s.grouping_interval_s);
    let qualifying: Vec<Sequence> = all.into_iter().filter(|q| qualifies(q, s)).collect();

    let grouping = if s.mode == ClipMode::AllKills { Grouping::Individual } else { s.grouping };
    let mut units: Vec<Sequence> = vec![];
    for q in qualifying.iter().filter(|q| !s.excluded.contains(&q.id)) {
        let grouped = matches!(grouping, Grouping::Grouped | Grouping::Both);
        let indiv = matches!(grouping, Grouping::Individual | Grouping::Both);
        if grouped || q.kills.len() == 1 {
            units.push(q.clone());
        }
        if indiv && q.kills.len() > 1 {
            units.extend(q.kills.iter().map(|k| single(q, k)));
        }
    }

    let mut clips = vec![];
    let mut enemy_seen = std::collections::HashSet::new();
    let pname = |id: SteamId| m.player(id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_string());

    for u in &units {
        let round = m.round(u.round);
        let floor = round.map(|r| r.freeze_end_tick).unwrap_or(0).max(0);
        let ceil = round
            .map(|r| r.end_tick + m.seconds_to_ticks(s.round_end_tail_s))
            .unwrap_or(m.total_ticks)
            .min(m.total_ticks);
        let category = u.kind.label().to_string();
        let tags: Vec<String> = u.tags.iter().map(|t| t.tag.clone()).collect();
        let weapon = u.kills.last().map(|k| k.weapon.clone()).unwrap_or_default();

        if s.user_pov {
            let start = (u.first_tick() - m.seconds_to_ticks(s.user_pre_s)).max(floor);
            let survive_end = u.last_tick() + m.seconds_to_ticks(s.user_post_s);
            let end = match u.player_death_tick {
                Some(d) if d >= u.last_tick() && d < survive_end => d + m.seconds_to_ticks(s.user_post_death_s),
                _ => survive_end,
            }
            .min(ceil);
            clips.push(PlannedClip {
                id: format!("{}-user", u.id),
                sequence_id: u.id.clone(),
                pov: PovKind::User,
                pov_steamid: player,
                pov_name: pname(player),
                round: u.round,
                start_tick: start,
                end_tick: end,
                duration_s: m.ticks_to_seconds(end - start),
                category: category.clone(),
                weapon: weapon.clone(),
                kill_ticks: u.kills.iter().map(|k| k.tick).collect(),
                tags: tags.clone(),
                death_tick: None,
                switches: vec![],
            });
        }

        let victims: Vec<&Kill> = match &s.enemy_pov {
            PovSelection::None => vec![],
            PovSelection::AllEnemies => u.kills.iter().collect(),
            PovSelection::FirstEliminated => u.kills.iter().take(1).collect(),
            PovSelection::Picked(ids) => u.kills.iter().filter(|k| ids.contains(&k.victim)).collect(),
        };
        for k in victims {
            if k.victim == 0 || !enemy_seen.insert((k.victim, k.tick)) {
                continue;
            }
            let start = (k.tick - m.seconds_to_ticks(s.enemy_pre_s)).max(floor);
            let end = (k.tick + m.seconds_to_ticks(s.enemy_post_s)).min(ceil);
            clips.push(PlannedClip {
                id: format!("{}-enemy-{}", u.id, k.victim),
                sequence_id: u.id.clone(),
                pov: PovKind::Enemy,
                pov_steamid: k.victim,
                pov_name: k.victim_name.clone(),
                round: u.round,
                start_tick: start,
                end_tick: end,
                duration_s: m.ticks_to_seconds(end - start),
                category: category.clone(),
                weapon: k.weapon.clone(),
                kill_ticks: vec![k.tick],
                tags: tags.clone(),
                death_tick: Some(k.tick),
                switches: vec![],
            });
        }
    }

    let mut clips = merge_overlapping(clips, m);
    if let Some(max) = s.max_clips {
        clips.truncate(max);
    }
    let total = clips.iter().map(|c| c.duration_s).sum();
    ClipPlan { player, player_name: pname(player), sequences: qualifying, clips, total_duration_s: total }
}

/// The same POV recorded twice over the same seconds is one scene: kills seconds apart
/// (e.g. "every kill its own clip") would otherwise produce a 14 s and a 17 s copy of it.
/// Overlapping clips of the same POV in the same round become one clip covering both.
fn merge_overlapping(clips: Vec<PlannedClip>, m: &MatchData) -> Vec<PlannedClip> {
    let mut out: Vec<PlannedClip> = Vec::with_capacity(clips.len());
    for c in clips {
        let hit = out.iter_mut().find(|o| o.pov == c.pov && o.pov_steamid == c.pov_steamid && o.round == c.round && c.start_tick < o.end_tick && o.start_tick < c.end_tick);
        match hit {
            Some(o) => {
                o.start_tick = o.start_tick.min(c.start_tick);
                o.end_tick = o.end_tick.max(c.end_tick);
                o.duration_s = m.ticks_to_seconds(o.end_tick - o.start_tick);
                for k in c.kill_ticks {
                    if !o.kill_ticks.contains(&k) {
                        o.kill_ticks.push(k);
                    }
                }
                o.kill_ticks.sort_unstable();
                for t in c.tags {
                    if !o.tags.contains(&t) {
                        o.tags.push(t);
                    }
                }
                // Keep the label of the bigger moment (3K over 1K).
            }
            None => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::tests::{fixture, kill};

    fn triple() -> MatchData {
        fixture(vec![
            kill(5000, 1, 1, 101, true),
            kill(5000 + 128, 1, 1, 102, false),
            kill(5000 + 256, 1, 1, 103, true),
            kill(15_000, 2, 1, 104, false),
        ])
    }

    #[test]
    fn every_kill_mode_does_not_record_the_same_scene_twice() {
        let mut st = PlanSettings::default();
        st.mode = ClipMode::AllKills;
        let p = plan_clips(&triple(), 1, &st);
        let users: Vec<_> = p.clips.iter().filter(|c| c.pov == PovKind::User).collect();
        // Three kills two seconds apart: one user clip with all three kills, plus round 2.
        assert_eq!(users.len(), 2, "{:?}", users.iter().map(|c| (c.start_tick, c.end_tick)).collect::<Vec<_>>());
        assert_eq!(users[0].kill_ticks.len(), 3);
        for w in p.clips.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            assert!(!(a.pov_steamid == b.pov_steamid && a.round == b.round && a.start_tick < b.end_tick && b.start_tick < a.end_tick));
        }
    }

    #[test]
    fn three_k_produces_user_plus_three_enemies() {
        let p = plan_clips(&triple(), 1, &PlanSettings::default());
        assert_eq!(p.sequences.len(), 1);
        let users: Vec<_> = p.clips.iter().filter(|c| c.pov == PovKind::User).collect();
        let enemies: Vec<_> = p.clips.iter().filter(|c| c.pov == PovKind::Enemy).collect();
        assert_eq!(users.len(), 1);
        assert_eq!(enemies.len(), 3);
        assert_eq!(users[0].start_tick, 5000 - 7 * 64);
        assert_eq!(users[0].end_tick, 5256 + 5 * 64);
        assert_eq!(enemies[0].start_tick, 5000 - 4 * 64);
        assert_eq!(enemies[0].end_tick, 5000 + 64);
        assert_eq!(enemies.iter().map(|c| c.pov_steamid).collect::<Vec<_>>(), vec![101, 102, 103]);
    }

    #[test]
    fn user_end_uses_death_rule() {
        let mut m = triple();
        m.kills.push(kill(5256 + 64, 1, 105, 1, false));
        let p = plan_clips(&m, 1, &PlanSettings::default());
        assert_eq!(p.clips[0].end_tick, 5256 + 64 + 2 * 64);
    }

    #[test]
    fn start_clamps_to_freeze_end() {
        let m = fixture(vec![kill(1100, 1, 1, 101, false), kill(1200, 1, 1, 102, false)]);
        let p = plan_clips(&m, 1, &PlanSettings::default());
        assert!(p.clips.iter().all(|c| c.start_tick >= 1000));
    }

    #[test]
    fn end_clamps_to_round_end_plus_tail() {
        let mut m = triple();
        m.rounds[0].end_tick = 5300;
        let p = plan_clips(&m, 1, &PlanSettings::default());
        assert_eq!(p.clips[0].end_tick, 5300 + 128);
    }

    #[test]
    fn all_kills_mode_is_individual() {
        let s = PlanSettings { mode: ClipMode::AllKills, enemy_pov: PovSelection::None, ..Default::default() };
        let p = plan_clips(&triple(), 1, &s);
        // Round 1's three kills are 2 s apart, so their windows overlap and form one clip.
        assert_eq!(p.clips.len(), 2);
    }

    #[test]
    fn both_grouping_dedups_enemies() {
        let s = PlanSettings { grouping: Grouping::Both, ..Default::default() };
        let p = plan_clips(&triple(), 1, &s);
        // The group and its single-kill cuts cover the same seconds: recorded once.
        assert_eq!(p.clips.iter().filter(|c| c.pov == PovKind::User).count(), 1);
        assert_eq!(p.clips.iter().filter(|c| c.pov == PovKind::Enemy).count(), 3);
    }

    #[test]
    fn picked_and_first_enemy_selection() {
        let s = PlanSettings { enemy_pov: PovSelection::Picked(vec![102]), ..Default::default() };
        let p = plan_clips(&triple(), 1, &s);
        assert_eq!(p.clips.iter().filter(|c| c.pov == PovKind::Enemy).map(|c| c.pov_steamid).collect::<Vec<_>>(), vec![102]);
        let s = PlanSettings { enemy_pov: PovSelection::FirstEliminated, ..Default::default() };
        assert_eq!(plan_clips(&triple(), 1, &s).clips.len(), 2);
    }

    #[test]
    fn other_player_can_be_selected() {
        let m = fixture(vec![kill(5000, 1, 102, 1, false), kill(5100, 1, 102, 2, false)]);
        let p = plan_clips(&m, 102, &PlanSettings::default());
        assert_eq!(p.clips[0].pov_steamid, 102);
        assert_eq!(p.clips.iter().filter(|c| c.pov == PovKind::Enemy).map(|c| c.pov_steamid).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn custom_rules_filter() {
        let s = PlanSettings {
            mode: ClipMode::Custom,
            custom: CustomRules { min_kills: 1, headshot_only: true, ..Default::default() },
            ..Default::default()
        };
        assert!(plan_clips(&triple(), 1, &s).clips.is_empty());
    }

    #[test]
    fn unticked_moments_produce_no_clips() {
        let base = plan_clips(&triple(), 1, &PlanSettings::default());
        let id = base.sequences[0].id.clone();
        let s = PlanSettings { excluded: vec![id], ..Default::default() };
        let p = plan_clips(&triple(), 1, &s);
        assert_eq!(p.sequences.len(), base.sequences.len(), "still listed");
        assert!(p.clips.is_empty());
    }

    #[test]
    fn recap_covers_every_player_and_skips_dead_time() {
        let mut m = fixture(vec![kill(5000, 1, 1, 101, true), kill(5100, 1, 1, 102, false), kill(8000, 1, 103, 2, false), kill(15_000, 2, 104, 3, true)]);
        m.bomb.push(crate::model::BombEvent { tick: 9000, round: 1, player: Some(104), player_name: "p104".into(), kind: crate::model::BombKind::Planted });
        let p = plan_clips(&m, 1, &PlanSettings { mode: ClipMode::MatchRecap, ..Default::default() });
        let povs: Vec<_> = p.clips.iter().map(|c| (c.round, c.pov_steamid, c.category.as_str())).collect();
        assert_eq!(povs, vec![(1, 1, "2K"), (1, 103, "1K"), (1, 104, "plant"), (2, 104, "1K")]);
        for w in p.clips.windows(2).filter(|w| w[0].round == w[1].round) {
            assert!(w[0].end_tick <= w[1].start_tick, "segments never overlap");
        }
        assert!(p.total_duration_s < 30.0, "only action is recorded");
    }

    #[test]
    fn max_clips_and_validation() {
        let s = PlanSettings { max_clips: Some(2), ..Default::default() };
        assert_eq!(plan_clips(&triple(), 1, &s).clips.len(), 2);
        let bad = PlanSettings { user_pre_s: -1.0, user_pov: false, enemy_pov: PovSelection::None, ..Default::default() };
        assert_eq!(bad.validate().len(), 2);
        assert!(PlanSettings::default().validate().is_empty());
    }

    #[test]
    fn default_player_falls_back_to_top_fragger() {
        let m = triple();
        assert_eq!(m.default_player(Some(103)), Some((103, true)));
        assert_eq!(m.default_player(Some(999)), Some((1, false)));
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;

    #[test]
    fn steamids_cross_ipc_as_strings() {
        let s = PlanSettings { enemy_pov: PovSelection::Picked(vec![76561198053126645]), ..Default::default() };
        let j = serde_json::to_string(&s).unwrap();
        assert!(j.contains(r#"{"type":"picked","victims":["76561198053126645"]}"#), "{j}");
        let back: PlanSettings = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
    }
}

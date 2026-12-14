//! Per-tick player state for the broadcast HUD: position, health, money, weapons.
//! Sampled every `step` ticks; the HUD interpolates positions between samples.

use crate::DemoError;
use ahash::AHashMap;
use clipforge_domain::{SteamId, Tick};
use parser::first_pass::parser_settings::{create_mmap, rm_user_friendly_names, ParserInputs};
use parser::parse_demo::{Parser, ParsingMode};
use parser::second_pass::parser_settings::create_huffman_lookup_table;
use parser::second_pass::variants::VarVec;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PState {
    pub steamid: SteamId,
    pub team: u8,
    pub alive: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub hp: i32,
    pub armor: i32,
    pub helmet: bool,
    pub kit: bool,
    pub money: i32,
    pub weapon: String,
    pub ammo: i32,
    pub reserve: i32,
    pub inventory: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TickTrack {
    pub step: i32,
    /// (tick, players at that tick), ascending.
    pub frames: Vec<(Tick, Vec<PState>)>,
}

impl TickTrack {
    /// The sample at or just before `t` and the following one with the blend factor.
    pub fn at(&self, t: Tick) -> Option<(&[PState], &[PState], f32)> {
        if self.frames.is_empty() {
            return None;
        }
        let i = self.frames.partition_point(|(k, _)| *k <= t).saturating_sub(1);
        let (ta, a) = &self.frames[i];
        let (tb, b) = self.frames.get(i + 1).unwrap_or(&self.frames[i]);
        let f = if tb > ta { ((t - ta) as f32 / (tb - ta) as f32).clamp(0.0, 1.0) } else { 0.0 };
        Some((a, b, f))
    }
}

const PROPS: [&str; 14] = [
    "team_num", "is_alive", "X", "Y", "Z", "health", "armor_value", "has_helmet", "has_defuser", "balance",
    "active_weapon_name", "active_weapon_ammo", "total_ammo_left", "inventory",
];

pub fn parse_ticks(path: &Path, from: Tick, to: Tick, step: i32) -> Result<TickTrack, DemoError> {
    let mmap = create_mmap(path).map_err(|e| DemoError::Io(format!("{e:?}")))?;
    let huf = create_huffman_lookup_table();
    let friendly: Vec<String> = PROPS.iter().map(|s| s.to_string()).collect();
    let real = rm_user_friendly_names(&friendly).map_err(|e| DemoError::Parse(format!("{e:?}")))?;
    let names: AHashMap<String, String> = real.iter().cloned().zip(friendly.iter().cloned()).collect();
    let step = step.max(1);
    let settings = ParserInputs {
        real_name_to_og_name: names,
        wanted_players: vec![],
        wanted_player_props: real,
        wanted_other_props: vec![],
        wanted_events: vec![],
        wanted_prop_states: AHashMap::default(),
        parse_ents: true,
        wanted_ticks: (from.max(0)..=to).step_by(step as usize).collect(),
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
    let out = Parser::new(settings, ParsingMode::Normal).parse_demo(&mmap).map_err(|e| DemoError::Parse(format!("{e:?}")))?;
    let col = |friendly: &str| {
        let info = out.prop_controller.prop_infos.iter().find(|p| p.prop_friendly_name == friendly)?;
        out.df.get(&info.id).and_then(|c| c.data.clone())
    };
    let ints = |c: Option<VarVec>| -> Vec<i32> {
        match c {
            Some(VarVec::I32(v)) => v.into_iter().map(|x| x.unwrap_or(0)).collect(),
            Some(VarVec::U32(v)) => v.into_iter().map(|x| x.unwrap_or(0) as i32).collect(),
            Some(VarVec::U64(v)) => v.into_iter().map(|x| x.unwrap_or(0) as i32).collect(),
            Some(VarVec::F32(v)) => v.into_iter().map(|x| x.unwrap_or(0.0) as i32).collect(),
            _ => vec![],
        }
    };
    let floats = |c: Option<VarVec>| -> Vec<f32> {
        match c {
            Some(VarVec::F32(v)) => v.into_iter().map(|x| x.unwrap_or(0.0)).collect(),
            _ => vec![],
        }
    };
    let bools = |c: Option<VarVec>| -> Vec<bool> {
        match c {
            Some(VarVec::Bool(v)) => v.into_iter().map(|x| x.unwrap_or(false)).collect(),
            _ => vec![],
        }
    };
    let strs = |c: Option<VarVec>| -> Vec<String> {
        match c {
            Some(VarVec::String(v)) => v.into_iter().map(|x| x.unwrap_or_default()).collect(),
            Some(VarVec::StrDict(d)) => d.codes.iter().map(|c| d.values.get(*c as usize).cloned().unwrap_or_default()).collect(),
            _ => vec![],
        }
    };
    let steamids: Vec<u64> = match col("steamid") {
        Some(VarVec::U64(v)) => v.into_iter().map(|x| x.unwrap_or(0)).collect(),
        _ => return Ok(TickTrack { step, frames: vec![] }),
    };
    let ticks = ints(col("tick"));
    let (team, alive, x, y, z) = (ints(col("team_num")), bools(col("is_alive")), floats(col("X")), floats(col("Y")), floats(col("Z")));
    let (hp, armor, helmet, kit, money) = (ints(col("health")), ints(col("armor_value")), bools(col("has_helmet")), bools(col("has_defuser")), ints(col("balance")));
    let (weapon, ammo, reserve) = (strs(col("active_weapon_name")), ints(col("active_weapon_ammo")), ints(col("total_ammo_left")));
    let inv: Vec<Vec<String>> = match col("inventory") {
        Some(VarVec::StringVec(v)) => v,
        _ => vec![],
    };
    let g = |v: &Vec<i32>, i: usize| v.get(i).copied().unwrap_or(0);
    let mut frames: Vec<(Tick, Vec<PState>)> = vec![];
    for (i, sid) in steamids.iter().enumerate() {
        if *sid == 0 {
            continue;
        }
        let t = g(&ticks, i);
        let team = g(&team, i) as u8;
        if team != 2 && team != 3 {
            continue;
        }
        let s = PState {
            steamid: *sid,
            team,
            alive: alive.get(i).copied().unwrap_or(false),
            x: x.get(i).copied().unwrap_or(0.0),
            y: y.get(i).copied().unwrap_or(0.0),
            z: z.get(i).copied().unwrap_or(0.0),
            hp: g(&hp, i),
            armor: g(&armor, i),
            helmet: helmet.get(i).copied().unwrap_or(false),
            kit: kit.get(i).copied().unwrap_or(false),
            money: g(&money, i),
            weapon: weapon.get(i).cloned().unwrap_or_default(),
            ammo: g(&ammo, i),
            reserve: g(&reserve, i),
            inventory: inv.get(i).cloned().unwrap_or_default(),
        };
        match frames.last_mut() {
            Some((lt, v)) if *lt == t => v.push(s),
            _ => frames.push((t, vec![s])),
        }
    }
    frames.sort_by_key(|f| f.0);
    Ok(TickTrack { step, frames })
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn ticks_live() {
        let p = std::env::var("TICK_DEMO").unwrap();
        let t = super::parse_ticks(std::path::Path::new(&p), 20000, 20640, 32).unwrap();
        println!("frames {}", t.frames.len());
        for s in &t.frames[0].1 {
            println!("{s:?}");
        }
    }
}

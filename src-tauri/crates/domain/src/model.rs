use serde::{Deserialize, Serialize};

/// SteamID64. Bots have no SteamID and are represented by `0` from the parser,
/// so a bot is never a valid POV target.
pub type SteamId = u64;
pub type Tick = i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    T,
    Ct,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::T => Side::Ct,
            Side::Ct => Side::T,
        }
    }

    /// CS2 team numbers: 2 = Terrorist, 3 = Counter-Terrorist.
    pub fn from_team_num(n: i64) -> Option<Self> {
        match n {
            2 => Some(Side::T),
            3 => Some(Side::Ct),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Player {
    #[serde(with = "sid")]
    pub steamid: SteamId,
    pub name: String,
    /// Side the player started the match on (`None` for spectators/casters).
    pub start_side: Option<Side>,
    pub kills: u32,
    pub deaths: u32,
    pub headshot_kills: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub number: u32,
    pub start_tick: Tick,
    pub freeze_end_tick: Tick,
    pub end_tick: Tick,
    pub winner: Option<Side>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kill {
    pub tick: Tick,
    pub round: u32,
    #[serde(with = "sid::opt")]
    pub killer: Option<SteamId>,
    pub killer_name: String,
    pub killer_side: Option<Side>,
    #[serde(with = "sid")]
    pub victim: SteamId,
    pub victim_name: String,
    pub victim_side: Option<Side>,
    pub weapon: String,
    pub headshot: bool,
    /// Number of surfaces penetrated (> 0 means wallbang).
    pub penetrated: u32,
    pub thru_smoke: bool,
    pub noscope: bool,
    pub attacker_blind: bool,
    /// The killer was in the air.
    #[serde(default)]
    pub in_air: bool,
    #[serde(default, with = "sid::opt")]
    pub assister: Option<SteamId>,
    /// The assist came from a flashbang.
    #[serde(default)]
    pub assisted_flash: bool,
}

impl Kill {
    pub fn is_team_kill(&self) -> bool {
        matches!((self.killer_side, self.victim_side), (Some(a), Some(b)) if a == b)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchData {
    pub map: String,
    pub tick_rate: f64,
    pub total_ticks: Tick,
    pub server_name: String,
    pub players: Vec<Player>,
    pub rounds: Vec<Round>,
    pub kills: Vec<Kill>,
    #[serde(default)]
    pub damage: Vec<Damage>,
    #[serde(default)]
    pub blinds: Vec<Blind>,
    #[serde(default)]
    pub bomb: Vec<BombEvent>,
}

/// One `player_hurt`; `health` is capped at the victim's remaining HP (real damage dealt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Damage {
    pub tick: Tick,
    pub round: u32,
    #[serde(with = "sid::opt")]
    pub attacker: Option<SteamId>,
    #[serde(with = "sid")]
    pub victim: SteamId,
    pub health: u32,
    pub weapon: String,
    pub team_damage: bool,
}

impl Damage {
    pub fn is_utility(&self) -> bool {
        matches!(self.weapon.as_str(), "hegrenade" | "inferno" | "molotov" | "incgrenade" | "flashbang" | "smokegrenade" | "decoy")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blind {
    pub tick: Tick,
    #[serde(with = "sid::opt")]
    pub attacker: Option<SteamId>,
    #[serde(with = "sid")]
    pub victim: SteamId,
    pub duration_s: f64,
    pub team_flash: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BombKind {
    Planted,
    Defused,
    Exploded,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BombEvent {
    pub tick: Tick,
    pub round: u32,
    #[serde(with = "sid::opt")]
    pub player: Option<SteamId>,
    pub player_name: String,
    pub kind: BombKind,
}

impl MatchData {
    pub fn seconds_to_ticks(&self, s: f64) -> Tick {
        (s * self.tick_rate).round() as Tick
    }

    pub fn ticks_to_seconds(&self, t: Tick) -> f64 {
        t as f64 / self.tick_rate
    }

    pub fn round(&self, number: u32) -> Option<&Round> {
        self.rounds.iter().find(|r| r.number == number)
    }

    pub fn player(&self, id: SteamId) -> Option<&Player> {
        self.players.iter().find(|p| p.steamid == id)
    }

    /// Default POV target: the preferred SteamID if they played this match,
    /// otherwise the player with the most kills. Returns whether the preferred id matched.
    pub fn default_player(&self, preferred: Option<SteamId>) -> Option<(SteamId, bool)> {
        if let Some(id) = preferred {
            if self.players.iter().any(|p| p.steamid == id) {
                return Some((id, true));
            }
        }
        self.players
            .iter()
            .filter(|p| p.steamid != 0 && p.start_side.is_some())
            .max_by_key(|p| (p.kills, std::cmp::Reverse(p.deaths)))
            .map(|p| (p.steamid, false))
    }
}

/// Serialises SteamID64 as a decimal string: it exceeds JavaScript's 2^53 safe integer range.
pub mod sid {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.to_string())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum N {
            S(String),
            N(u64),
        }
        match N::deserialize(d)? {
            N::S(s) => s.parse().map_err(serde::de::Error::custom),
            N::N(n) => Ok(n),
        }
    }

    pub mod opt {
        use serde::{Deserialize, Deserializer, Serializer};
        pub fn serialize<S: Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
            match v {
                Some(v) => s.serialize_str(&v.to_string()),
                None => s.serialize_none(),
            }
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
            Option::<String>::deserialize(d)?.map(|s| s.parse().map_err(serde::de::Error::custom)).transpose()
        }
    }

    pub mod vec {
        use serde::{Deserialize, Deserializer, Serializer};
        pub fn serialize<S: Serializer>(v: &[u64], s: S) -> Result<S::Ok, S::Error> {
            s.collect_seq(v.iter().map(|x| x.to_string()))
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u64>, D::Error> {
            Vec::<String>::deserialize(d)?.into_iter().map(|s| s.parse().map_err(serde::de::Error::custom)).collect()
        }
    }
}

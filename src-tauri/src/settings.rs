use clipforge_domain::PlanSettings;
use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    H264,
    H265,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Encoder {
    Auto,
    Nvenc,
    Amf,
    Qsv,
    Software,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub codec: Codec,
    pub encoder: Encoder,
    pub crf: u32,
    pub audio: bool,
    /// Record with CS2 behind other windows and muted on the speakers.
    #[serde(default = "yes")]
    pub background: bool,
    pub show_hud: bool,
    /// Draw ClipForge's own broadcast HUD (minimap, score bar, team panels) over the footage.
    #[serde(default)]
    pub broadcast_hud: bool,
    /// Spectator X-ray while recording.
    #[serde(default)]
    pub xray: bool,
    #[serde(default = "default_killfeed")]
    pub killfeed: clipforge_cs2::Killfeed,
    /// Kill feed lists only the highlighted player's kills.
    #[serde(default = "yes")]
    pub killfeed_player_only: bool,
    pub crosshair_code: Option<String>,
    /// "default" (ClipForge's crosshair), "own" (`crosshair_code`) or "pov" (the recorded player's own).
    #[serde(default = "default_xhair_mode")]
    pub crosshair_mode: String,
    pub output_dir: String,
    /// Where editor output (montages, trims) is saved; empty = "<output_dir>\Edits".
    #[serde(default)]
    pub edits_dir: String,
    /// Slow motion from 2 s before each kill to 1 s after it, applied while recording.
    #[serde(default)]
    pub kill_slowmo: bool,
    /// Speed inside the slow-motion window (0.25 … 0.75).
    #[serde(default = "half")]
    pub slowmo_speed: f64,
    pub filename_template: String,
}

pub const DEFAULT_CROSSHAIR: &str = "CSGO-o3bqw-waWsq-7HsDB-9FwfM-sPcAB";

fn default_xhair_mode() -> String {
    "default".into()
}

impl RenderSettings {
    /// The fixed crosshair to force in recordings; `None` = each POV player's own.
    pub fn crosshair(&self) -> Option<String> {
        match self.crosshair_mode.as_str() {
            "pov" => None,
            "own" => self.crosshair_code.clone().filter(|c| !c.trim().is_empty()),
            _ => Some(DEFAULT_CROSSHAIR.to_string()),
        }
    }
}

/// Colour stored in a `CSGO-…` share code (red, green, blue).
pub fn crosshair_rgb(code: &str) -> Option<(u8, u8, u8)> {
    const D: &str = "ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";
    let chars: String = code.strip_prefix("CSGO-")?.chars().filter(|c| *c != '-').collect();
    if chars.len() != 25 {
        return None;
    }
    let mut b = [0u8; 18];
    for ch in chars.chars().rev() {
        let mut carry = D.find(ch)? as u32;
        for x in b.iter_mut().rev() {
            let v = *x as u32 * 57 + carry;
            *x = v as u8;
            carry = v >> 8;
        }
    }
    (b[0] as u32 == b[1..].iter().map(|x| *x as u32).sum::<u32>() % 256).then_some((b[3], b[4], b[5]))
}

fn default_language() -> String {
    "en".into()
}
fn default_killfeed() -> clipforge_cs2::Killfeed {
    clipforge_cs2::Killfeed::Persistent
}
fn yes() -> bool {
    true
}

pub const FPS: [u32; 6] = [30, 60, 120, 144, 165, 240];

impl RenderSettings {
    /// CS2 renders at no less than 1280×720 (tiny windows break its UI scaling); smaller
    /// outputs are captured at 720p-class size and downscaled when encoding.
    pub fn capture_size(&self) -> (u32, u32) {
        if self.width >= 1280 {
            return (self.width, self.height);
        }
        let h = (1280 * self.height / self.width.max(1)) & !1;
        (1280, h.max(720))
    }

    pub fn validate(&self) -> AppResult<()> {
        if !(256..=3840).contains(&self.width) || !(144..=2160).contains(&self.height) {
            return Err(AppError::user("Resolution must be between 144p and 4K (3840×2160)."));
        }
        if !FPS.contains(&self.fps) {
            return Err(AppError::user("FPS must be 30, 60, 120, 144, 165 or 240."));
        }
        if !(12..=35).contains(&self.crf) {
            return Err(AppError::user("Quality (CRF) must be between 12 and 35."));
        }
        if let Some(code) = &self.crosshair_code {
            if !crate::crosshair::is_share_code(code) {
                return Err(AppError::user("Crosshair code must look like CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx."));
            }
        }
        if !(0.2..=0.8).contains(&self.slowmo_speed) {
            return Err(AppError::user("Slow-motion speed must be between 0.25× and 0.75×."));
        }
        if self.output_dir.trim().is_empty() {
            return Err(AppError::user("Choose an output folder."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub theme: String,
    /// UI language: "en" or "tr". Missing in older settings → English.
    #[serde(default = "default_language")]
    pub language: String,
    pub steam_id: Option<String>,
    pub plan: PlanSettings,
    pub render: RenderSettings,
    pub check_updates: bool,
    /// Install updates found at launch without asking.
    #[serde(default)]
    pub auto_update: bool,
}

impl AppSettings {
    pub fn defaults(videos_dir: &str) -> Self {
        Self {
            theme: "dark".into(),
            language: default_language(),
            steam_id: None,
            plan: PlanSettings::default(),
            render: RenderSettings {
                width: 1920,
                height: 1080,
                fps: 60,
                codec: Codec::H264,
                encoder: Encoder::Auto,
                crf: 18,
                audio: true,
                background: true,
                show_hud: true,
                broadcast_hud: false,
                xray: false,
                killfeed: default_killfeed(),
                killfeed_player_only: true,
                crosshair_code: None,
                crosshair_mode: default_xhair_mode(),
                output_dir: format!("{videos_dir}\\CS2 ClipForge"),
                edits_dir: String::new(),
                kill_slowmo: false,
                slowmo_speed: 0.5,
                filename_template: "{date}_{map}_R{round}_{category}_{pov}_{player}".into(),
            },
            check_updates: true,
            auto_update: false,
        }
    }

    pub fn load(db: &Db, videos_dir: &str) -> AppResult<Self> {
        match db.get_json("SELECT json FROM settings WHERE id = ?1", "1")? {
            // Unknown/older shapes fall back to defaults instead of failing startup.
            Some(j) => Ok(serde_json::from_str(&j).unwrap_or_else(|_| Self::defaults(videos_dir))),
            None => Ok(Self::defaults(videos_dir)),
        }
    }

    pub fn save(&self, db: &Db) -> AppResult<()> {
        if self.theme != "dark" && self.theme != "light" {
            return Err(AppError::user("Unknown theme"));
        }
        if self.language != "en" && self.language != "tr" {
            return Err(AppError::user("Unknown language"));
        }
        if let Some(id) = &self.steam_id {
            if id.len() != 17 || !id.starts_with("7656119") || !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(AppError::user("SteamID64 must be 17 digits starting with 7656119."));
            }
        }
        db.conn().execute("INSERT INTO settings (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = excluded.json", [serde_json::to_string(self)?])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_validation() {
        let db = Db::memory().unwrap();
        let mut s = AppSettings::defaults("C:\\Videos");
        assert_eq!(AppSettings::load(&db, "C:\\Videos").unwrap(), s);
        s.theme = "light".into();
        s.steam_id = Some("76561198053126645".into());
        s.save(&db).unwrap();
        assert_eq!(AppSettings::load(&db, "x").unwrap(), s);
        s.steam_id = Some("123".into());
        assert!(s.save(&db).is_err());
        assert!(AppSettings::defaults("x").render.validate().is_ok());
    }
}

impl RenderSettings {
    /// Folder for editor output (montages and trims); empty setting = "<output_dir>\Edits".
    pub fn edits_dir(&self) -> std::path::PathBuf {
        if self.edits_dir.trim().is_empty() {
            std::path::Path::new(&self.output_dir).join("Edits")
        } else {
            std::path::PathBuf::from(self.edits_dir.trim())
        }
    }
}

fn half() -> f64 {
    0.5
}

//! Broadcast HUD drawn over recorded footage, e-sports style: minimap, score bar with round
//! timer / bomb timer and "round won" banner, players alive, both team panels and the watched
//! player box. Drawn at 1920×1080 per frame from the per-tick track and piped into FFmpeg.

use crate::mapimg::Radar;
use clipforge_demo::ticks::{PState, TickTrack};
use clipforge_domain::{BombKind, MatchData, Side, SteamId, Tick};
use resvg::tiny_skia::{self, Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};
use std::collections::HashMap;

pub const W: u32 = 1920;
pub const H: u32 = 1080;
pub const FPS: u32 = 30;

const CT: (u8, u8, u8) = (58, 160, 235);
const T: (u8, u8, u8) = (234, 166, 50);
const PANEL: (u8, u8, u8, u8) = (14, 16, 20, 225);
const PANEL2: (u8, u8, u8, u8) = (24, 27, 33, 215);
const ROUND_S: f64 = 115.0;
const BOMB_S: f64 = 40.0;

/// Everything the HUD shows that does not come from the per-tick track.
pub struct HudInfo {
    /// Name of the team that started on CT, and on T.
    pub team_ct_start: String,
    pub team_t_start: String,
    /// Display names (FACEIT / HLTV nick) by steamid; falls back to the demo name.
    pub names: HashMap<SteamId, String>,
    /// Two-letter country codes (lower case) by steamid; no entry = no flag.
    pub countries: HashMap<SteamId, String>,
    /// Team logos (RGBA, square) keyed by team name.
    pub logos: HashMap<String, (Vec<u8>, u32)>,
    /// Player photos (RGBA, square) by steamid; the watched box falls back to the team logo.
    pub photos: HashMap<SteamId, (Vec<u8>, u32)>,
    /// Flag images (RGBA, w, h) keyed by country code.
    pub flags: HashMap<String, (Vec<u8>, u32, u32)>,
    pub lang_tr: bool,
}

struct Fonts {
    bold: fontdue::Font,
    num: fontdue::Font,
}

fn load_font(names: &[&str]) -> Option<fontdue::Font> {
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    names.iter().find_map(|n| {
        let b = std::fs::read(dir.join(n)).ok()?;
        fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).ok()
    })
}

pub struct Hud<'a> {
    m: &'a MatchData,
    track: &'a TickTrack,
    info: HudInfo,
    fonts: Fonts,
    radar: Option<Pixmap>,
    radar_meta: Option<(f32, f32, f32, Option<f32>)>,
    radar_lower: Option<Pixmap>,
    /// Square (x, y, side) of the radar image that holds the map, in radar pixels.
    radar_crop: (f32, f32, f32),
    icons: HashMap<String, String>,
    icon_cache: HashMap<(String, u32), Option<Pixmap>>,
    glyphs: HashMap<(bool, char, u32), (fontdue::Metrics, Vec<u8>)>,
    /// Output canvas: matches the video's aspect ratio (1080 high when wider than 16:9,
    /// 1920 wide when narrower); each HUD block is anchored to its own edge/corner.
    pub cw: u32,
    pub ch: u32,
    /// steamids of the team that started CT, for score keeping across the side switch.
    team_a: Vec<SteamId>,
}

fn rgba_pixmap(rgba: &[u8], w: u32, h: u32) -> Option<Pixmap> {
    let mut p = Pixmap::new(w, h)?;
    for (d, s) in p.data_mut().chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        let a = s[3] as u16;
        d[0] = (s[0] as u16 * a / 255) as u8;
        d[1] = (s[1] as u16 * a / 255) as u8;
        d[2] = (s[2] as u16 * a / 255) as u8;
        d[3] = s[3];
    }
    Some(p)
}

fn col(c: (u8, u8, u8), a: f32) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn ease(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    (1.0 - (1.0 - x).powi(3)) as f32
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Weapon display name (as the demo reports it) → CS2 equipment icon name.
pub fn icon_key(name: &str) -> String {
    let n = name.to_lowercase();
    let k = match n.as_str() {
        "ak-47" => "ak47",
        "m4a4" => "m4a1",
        "m4a1-s" => "m4a1_silencer",
        "awp" => "awp",
        "usp-s" => "usp_silencer",
        "glock-18" => "glock",
        "p2000" => "hkp2000",
        "p250" => "p250",
        "desert eagle" => "deagle",
        "five-seven" => "fiveseven",
        "tec-9" => "tec9",
        "cz75-auto" => "cz75a",
        "dual berettas" => "elite",
        "r8 revolver" => "revolver",
        "famas" => "famas",
        "galil ar" => "galilar",
        "sg 553" => "sg556",
        "aug" => "aug",
        "ssg 08" => "ssg08",
        "scar-20" => "scar20",
        "g3sg1" => "g3sg1",
        "mac-10" => "mac10",
        "mp9" => "mp9",
        "mp7" => "mp7",
        "mp5-sd" => "mp5sd",
        "ump-45" => "ump45",
        "p90" => "p90",
        "pp-bizon" => "bizon",
        "nova" => "nova",
        "xm1014" => "xm1014",
        "mag-7" => "mag7",
        "sawed-off" => "sawedoff",
        "m249" => "m249",
        "negev" => "negev",
        "zeus x27" => "taser",
        "high explosive grenade" => "hegrenade",
        "flashbang" => "flashbang",
        "smoke grenade" => "smokegrenade",
        "molotov" => "molotov",
        "incendiary grenade" => "incgrenade",
        "decoy grenade" => "decoy",
        "c4 explosive" => "c4",
        "defuser" => "defuser",
        "karambit" => "knife_karambit",
        "m9 bayonet" => "knife_m9_bayonet",
        "bayonet" => "bayonet",
        "butterfly knife" => "knife_butterfly",
        "bowie knife" => "knife_survival_bowie",
        "falchion knife" => "knife_falchion",
        "flip knife" => "knife_flip",
        "gut knife" => "knife_gut",
        "huntsman knife" => "knife_tactical",
        "navaja knife" => "knife_gypsy_jackknife",
        "shadow daggers" => "knife_push",
        "stiletto knife" => "knife_stiletto",
        "talon knife" => "knife_widowmaker",
        "ursus knife" => "knife_ursus",
        "classic knife" => "knife_css",
        "paracord knife" => "knife_cord",
        "survival knife" => "knife_canis",
        "nomad knife" => "knife_outdoor",
        "skeleton knife" => "knife_skeleton",
        "kukri knife" => "knife_kukri",
        "flashbang_assist" => "flashbang_assist",
        "icon_headshot" | "blind_kill" | "inairkill" | "noscope" | "penetrate" | "smoke_kill" | "icon_suicide" => return n,
        _ => "knife",
    };
    k.to_string()
}

#[derive(PartialEq)]
enum Kind {
    Primary,
    Secondary,
    Grenade,
    Bomb,
    Knife,
}

fn kind(name: &str) -> Kind {
    let key = icon_key(name);
    if key.starts_with("knife") || key == "bayonet" {
        return Kind::Knife;
    }
    match key.as_str() {
        "usp_silencer" | "glock" | "hkp2000" | "p250" | "deagle" | "fiveseven" | "tec9" | "cz75a" | "elite" | "revolver" => Kind::Secondary,
        "hegrenade" | "flashbang" | "smokegrenade" | "molotov" | "incgrenade" | "decoy" => Kind::Grenade,
        "c4" => Kind::Bomb,
        "knife" | "taser" => Kind::Knife,
        _ => Kind::Primary,
    }
}

/// Magazine size, for the "ammo / magazine" readout.
fn mag(name: &str) -> Option<i32> {
    Some(match icon_key(name).as_str() {
        "ak47" | "m4a1" | "galilar" | "sg556" | "aug" | "mp7" | "mp5sd" | "mp9" | "mac10" | "tec9" => {
            if icon_key(name) == "galilar" { 35 } else if icon_key(name) == "tec9" { 18 } else { 30 }
        }
        "m4a1_silencer" => 20,
        "famas" => 25,
        "awp" | "ssg08" => if icon_key(name) == "awp" { 5 } else { 10 },
        "scar20" | "g3sg1" => 20,
        "ump45" => 25,
        "p90" => 50,
        "bizon" => 64,
        "nova" => 8,
        "xm1014" => 7,
        "mag7" => 5,
        "sawedoff" => 7,
        "m249" => 100,
        "negev" => 150,
        "usp_silencer" => 12,
        "glock" => 20,
        "hkp2000" => 13,
        "p250" => 13,
        "deagle" => 7,
        "fiveseven" => 20,
        "cz75a" => 12,
        "elite" => 30,
        "revolver" => 8,
        _ => return None,
    })
}

/// Per-player numbers accumulated up to a tick.
#[derive(Default, Clone, Copy)]
struct Stat {
    k: u32,
    a: u32,
    d: u32,
    dmg: u32,
    round_kills: u32,
}

impl<'a> Hud<'a> {
    pub fn new(m: &'a MatchData, track: &'a TickTrack, info: HudInfo, radar: Option<Radar>, icons: HashMap<String, String>, out: (u32, u32)) -> Option<Self> {
        let aspect = out.0.max(1) as f64 / out.1.max(1) as f64;
        let (cw, ch) = if aspect >= 16.0 / 9.0 { (((1080.0 * aspect).round() as u32).max(W), H) } else { (W, ((1920.0 / aspect).round() as u32).max(H)) };
        // Bundled Barlow Condensed (OFL): the bold, narrow broadcast look, same on every PC.
        let fonts = Fonts {
            bold: fontdue::Font::from_bytes(&include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf")[..], fontdue::FontSettings::default())
                .ok()
                .or_else(|| load_font(&["segoeuib.ttf", "arialbd.ttf"]))?,
            num: fontdue::Font::from_bytes(&include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf")[..], fontdue::FontSettings::default())
                .ok()
                .or_else(|| load_font(&["arialbd.ttf"]))?,
        };
        let (radar_px, radar_meta, radar_lower) = match radar {
            Some(r) => {
                let lower = r.lower.as_ref().and_then(|(p, _)| rgba_pixmap(p, r.size, r.size));
                (rgba_pixmap(&r.rgba, r.size, r.size), Some((r.pos_x, r.pos_y, r.scale, r.lower.as_ref().map(|l| l.1))), lower)
            }
            None => (None, None, None),
        };
        let radar_crop = radar_px.as_ref().map(|p| {
            let (w, h) = (p.width() as usize, p.height() as usize);
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
            for (i, px) in p.data().chunks_exact(4).enumerate() {
                if px[3] > 16 {
                    let (x, y) = (i % w, i / w);
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
            if x1 <= x0 || y1 <= y0 {
                return (0.0, 0.0, w as f32);
            }
            let side = ((x1 - x0).max(y1 - y0) as f32 + 24.0).min(w as f32);
            let cx = (x0 + x1) as f32 / 2.0;
            let cy = (y0 + y1) as f32 / 2.0;
            ((cx - side / 2.0).clamp(0.0, w as f32 - side), (cy - side / 2.0).clamp(0.0, h as f32 - side), side)
        }).unwrap_or((0.0, 0.0, 1024.0));
        let team_a = m.players.iter().filter(|p| p.start_side == Some(Side::Ct)).map(|p| p.steamid).collect();
        Some(Self { m, track, info, fonts, radar: radar_px, radar_meta, radar_lower, radar_crop, cw, ch, icons, icon_cache: HashMap::new(), glyphs: HashMap::new(), team_a })
    }

    // ---------- drawing primitives ----------

    fn rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.5), h.max(0.5)) {
            let mut p = Paint::default();
            p.set_color(c);
            p.anti_alias = true;
            pm.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    /// Horizontal gradient rect (e-sports panel sheen).
    fn grad(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, a: Color, b: Color) {
        let Some(r) = Rect::from_xywh(x, y, w.max(0.5), h.max(0.5)) else { return };
        let mut p = Paint::default();
        p.anti_alias = true;
        p.shader = tiny_skia::LinearGradient::new(
            tiny_skia::Point::from_xy(x, y),
            tiny_skia::Point::from_xy(x + w, y),
            vec![tiny_skia::GradientStop::new(0.0, a), tiny_skia::GradientStop::new(1.0, b)],
            tiny_skia::SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(tiny_skia::Shader::SolidColor(a));
        pm.fill_rect(r, &p, Transform::identity(), None);
    }

    fn circle(pm: &mut Pixmap, x: f32, y: f32, r: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            let mut p = Paint::default();
            p.set_color(c);
            p.anti_alias = true;
            pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
    }

    fn glyph(&mut self, num: bool, ch: char, px: u32) -> &(fontdue::Metrics, Vec<u8>) {
        let f = if num { &self.fonts.num } else { &self.fonts.bold };
        self.glyphs.entry((num, ch, px)).or_insert_with(|| f.rasterize(ch, px as f32 * 1.18))
    }

    fn text_width(&mut self, s: &str, px: u32, num: bool) -> f32 {
        s.chars().map(|c| self.glyph(num, c, px).0.advance_width).sum()
    }

    /// Draws `s` with its baseline at `y`. Returns the drawn width.
    fn text(&mut self, pm: &mut Pixmap, s: &str, x: f32, y: f32, px: u32, c: Color, align: Align, num: bool) -> f32 {
        let w = self.text_width(s, px, num);
        let mut cx = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let (cr, cg, cb, ca) = (c.red(), c.green(), c.blue(), c.alpha());
        let pw = pm.width() as i32;
        let ph = pm.height() as i32;
        for ch in s.chars() {
            let (m, bmp) = self.glyph(num, ch, px).clone();
            let gx = (cx + m.xmin as f32).round() as i32;
            let gy = (y - m.height as f32 - m.ymin as f32).round() as i32;
            let data = pm.data_mut();
            for row in 0..m.height as i32 {
                let py = gy + row;
                if py < 0 || py >= ph {
                    continue;
                }
                for colx in 0..m.width as i32 {
                    let pxl = gx + colx;
                    if pxl < 0 || pxl >= pw {
                        continue;
                    }
                    let cov = bmp[(row * m.width as i32 + colx) as usize] as f32 / 255.0 * ca;
                    if cov <= 0.0 {
                        continue;
                    }
                    let i = ((py * pw + pxl) * 4) as usize;
                    let inv = 1.0 - cov;
                    data[i] = (cr * 255.0 * cov + data[i] as f32 * inv) as u8;
                    data[i + 1] = (cg * 255.0 * cov + data[i + 1] as f32 * inv) as u8;
                    data[i + 2] = (cb * 255.0 * cov + data[i + 2] as f32 * inv) as u8;
                    data[i + 3] = (255.0 * cov + data[i + 3] as f32 * inv) as u8;
                }
            }
            cx += m.advance_width;
        }
        w
    }

    /// Equipment icon at height `h`, white, optionally mirrored; returns its width.
    fn icon(&mut self, pm: &mut Pixmap, name: &str, x: f32, y: f32, h: u32, alpha: f32, mirror: bool, align: Align) -> f32 {
        // Kill events use icon names already ("ak47"); inventories use display names ("AK-47").
        let bare = name.trim_start_matches("weapon_").to_lowercase();
        let key = (if self.icons.contains_key(&bare) { bare } else { icon_key(name) }, h);
        if !self.icon_cache.contains_key(&key) {
            let px = self.icons.get(&key.0).and_then(|svg| {
                let svg = svg.replace("fill=\"#", "data-f=\"#");
                let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default()).ok()?;
                let s = tree.size();
                let scale = h as f32 / s.height();
                let w = (s.width() * scale).ceil() as u32;
                let mut p = Pixmap::new(w.max(1), h)?;
                resvg::render(&tree, Transform::from_scale(scale, scale), &mut p.as_mut());
                // Tint to white, keep alpha.
                for c in p.data_mut().chunks_exact_mut(4) {
                    c[0] = c[3];
                    c[1] = c[3];
                    c[2] = c[3];
                }
                Some(p)
            });
            self.icon_cache.insert(key.clone(), px);
        }
        let Some(Some(img)) = self.icon_cache.get(&key) else {
            return 0.0;
        };
        let w = img.width() as f32;
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let paint = PixmapPaint { opacity: alpha, ..PixmapPaint::default() };
        let tf = if mirror { Transform::from_row(-1.0, 0.0, 0.0, 1.0, x0 + w, y) } else { Transform::from_translate(x0, y) };
        pm.draw_pixmap(0, 0, img.as_ref(), &paint, tf, None);
        w
    }

    fn skull(pm: &mut Pixmap, x: f32, y: f32, s: f32, c: Color) {
        // Cranium, jaw and eye sockets.
        Self::circle(pm, x, y - s * 0.12, s * 0.5, c);
        Self::rect(pm, x - s * 0.3, y + s * 0.1, s * 0.6, s * 0.38, c);
        let hole = Color::from_rgba8(14, 16, 20, 255);
        Self::circle(pm, x - s * 0.19, y - s * 0.05, s * 0.14, hole);
        Self::circle(pm, x + s * 0.19, y - s * 0.05, s * 0.14, hole);
        Self::rect(pm, x - s * 0.04, y + s * 0.25, s * 0.08, s * 0.22, hole);
    }

    fn shield(pm: &mut Pixmap, x: f32, y: f32, s: f32, helmet: bool, c: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(x - s * 0.5, y - s * 0.5);
        pb.line_to(x + s * 0.5, y - s * 0.5);
        pb.line_to(x + s * 0.5, y);
        pb.quad_to(x + s * 0.4, y + s * 0.45, x, y + s * 0.6);
        pb.quad_to(x - s * 0.4, y + s * 0.45, x - s * 0.5, y);
        pb.close();
        if let Some(path) = pb.finish() {
            let mut p = Paint::default();
            p.set_color(c);
            p.anti_alias = true;
            pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
        if helmet {
            Self::rect(pm, x - s * 0.5, y - s * 0.75, s, s * 0.16, c);
        }
    }

    fn has_logo(&self, team: &str) -> bool {
        self.info.logos.contains_key(team)
    }

    /// Team logo on a dark tile. Teams without a logo (FACEIT pugs) get no logo slot at all.
    fn logo(&mut self, pm: &mut Pixmap, team: &str, x: f32, y: f32, s: f32, _side: (u8, u8, u8), a: f32) {
        let Some((rgba, size)) = self.info.logos.get(team).cloned() else { return };
        Self::rect(pm, x, y, s, s, Color::from_rgba8(22, 25, 31, (a * 240.0) as u8));
        if let Some(img) = rgba_pixmap(&rgba, size, size) {
            let sc = (s - 10.0) / size as f32;
            let paint = PixmapPaint { opacity: a, quality: tiny_skia::FilterQuality::Bicubic, ..PixmapPaint::default() };
            pm.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(sc, 0.0, 0.0, sc, x + 5.0, y + 5.0), None);
        }
    }

    fn flag(&mut self, pm: &mut Pixmap, sid: SteamId, x: f32, y: f32, h: f32, a: f32) -> f32 {
        let Some(cc) = self.info.countries.get(&sid).cloned() else { return 0.0 };
        let Some((rgba, w, hh)) = self.info.flags.get(&cc).cloned() else { return 0.0 };
        let Some(img) = rgba_pixmap(&rgba, w, hh) else { return 0.0 };
        let sc = h / hh as f32;
        let paint = PixmapPaint { opacity: a, quality: tiny_skia::FilterQuality::Bicubic, ..PixmapPaint::default() };
        pm.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(sc, 0.0, 0.0, sc, x, y), None);
        w as f32 * sc
    }

    // ---------- match state ----------

    fn name(&self, sid: SteamId) -> String {
        self.info.names.get(&sid).cloned().or_else(|| self.m.players.iter().find(|p| p.steamid == sid).map(|p| p.name.clone())).unwrap_or_default()
    }

    fn round_at(&self, t: Tick) -> Option<&clipforge_domain::Round> {
        // The round whose window contains t; between rounds, the one that just ended.
        self.m.rounds.iter().rev().find(|r| r.start_tick <= t).or(self.m.rounds.first())
    }

    /// Side of the team that started CT in round `n` (MR12, overtime MR3).
    fn side_a(n: u32) -> Side {
        let swapped = if n <= 12 {
            false
        } else if n <= 24 {
            true
        } else {
            ((n - 25) / 3) % 2 == 0
        };
        if swapped { Side::T } else { Side::Ct }
    }

    /// (team A wins, team B wins) from rounds finished before `t`.
    fn score(&self, t: Tick) -> (u32, u32) {
        let mut s = (0, 0);
        for r in &self.m.rounds {
            if r.end_tick > t {
                continue;
            }
            match r.winner {
                Some(w) if w == Self::side_a(r.number) => s.0 += 1,
                Some(_) => s.1 += 1,
                None => {}
            }
        }
        s
    }

    fn stats(&self, t: Tick, round: u32) -> HashMap<SteamId, Stat> {
        let mut st: HashMap<SteamId, Stat> = HashMap::new();
        for k in self.m.kills.iter().filter(|k| k.tick <= t) {
            if let Some(a) = k.killer.filter(|a| *a != k.victim && !k.is_team_kill()) {
                let e = st.entry(a).or_default();
                e.k += 1;
                if k.round == round {
                    e.round_kills += 1;
                }
            }
            if let Some(a) = k.assister {
                st.entry(a).or_default().a += 1;
            }
            st.entry(k.victim).or_default().d += 1;
        }
        for d in self.m.damage.iter().filter(|d| d.tick <= t && !d.team_damage) {
            if let Some(a) = d.attacker {
                st.entry(a).or_default().dmg += d.health;
            }
        }
        st
    }

    // ---------- frame ----------

    /// Draws one frame. `since_start` drives the entrance animation, `watched` the POV.
    pub fn frame(&mut self, t: Tick, watched: Option<SteamId>, since_start: f64) -> Pixmap {
        let mut out = Pixmap::new(self.cw, self.ch).expect("pixmap");
        let mut pm = Pixmap::new(W, H).expect("pixmap");
        let (dx, dy) = ((self.cw - W) as i32, (self.ch - H) as i32);
        // Draws one block into the 1920×1080 layout, then moves it to its anchor.
        macro_rules! block {
            ($ox:expr, $oy:expr, $body:expr) => {{
                pm.fill(Color::TRANSPARENT);
                $body;
                out.draw_pixmap($ox, $oy, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }};
        }
        let Some((a, b, f)) = self.track.at(t) else { return out };
        let players: Vec<PState> = a
            .iter()
            .map(|s| {
                let mut s = s.clone();
                if let Some(n) = b.iter().find(|n| n.steamid == s.steamid) {
                    if n.alive && s.alive {
                        s.x += (n.x - s.x) * f;
                        s.y += (n.y - s.y) * f;
                        s.hp = (s.hp as f32 + (n.hp - s.hp) as f32 * f).round() as i32;
                    }
                }
                s
            })
            .collect();
        let Some(round) = self.round_at(t).cloned() else { return out };
        let tr = self.m.tick_rate;
        let intro = ease(since_start / 0.6);
        let stats = self.stats(t, round.number);
        let (sa, sb) = self.score(t);
        let side_a = Self::side_a(round.number);
        // Left = CT, right = T (as in broadcasts); which team that is flips at half time.
        let (left_team, right_team, left_score, right_score) = if side_a == Side::Ct {
            (self.info.team_ct_start.clone(), self.info.team_t_start.clone(), sa, sb)
        } else {
            (self.info.team_t_start.clone(), self.info.team_ct_start.clone(), sb, sa)
        };
        let mut ct: Vec<&PState> = players.iter().filter(|p| p.team == 3).collect();
        let mut tt: Vec<&PState> = players.iter().filter(|p| p.team == 2).collect();
        ct.sort_by_key(|p| p.steamid);
        tt.sort_by_key(|p| p.steamid);
        let number: HashMap<SteamId, usize> = ct.iter().enumerate().map(|(i, p)| (p.steamid, i + 1)).chain(tt.iter().enumerate().map(|(i, p)| (p.steamid, i + 6))).collect();

        block!(0, 0, self.minimap(&mut pm, &players, &number, watched, intro));
        block!(dx / 2, 0, self.scorebar(&mut pm, t, &round, &left_team, &right_team, left_score, right_score, tr, intro));
        block!(dx, 0, {
            self.alive_box(&mut pm, &ct, &tt, intro);
            self.killfeed(&mut pm, t, tr);
        });
        block!(0, dy, self.team_panel(&mut pm, &ct, &stats, &number, watched, true, &left_team, intro));
        block!(dx, dy, self.team_panel(&mut pm, &tt, &stats, &number, watched, false, &right_team, intro));
        if let Some(w) = watched.and_then(|w| players.iter().find(|p| p.steamid == w && p.alive)) {
            let team = if w.team == 3 { left_team.clone() } else { right_team.clone() };
            let rounds_played = self.m.rounds.iter().filter(|r| r.end_tick <= t).count().max(1);
            let st = stats.get(&w.steamid).copied().unwrap_or_default();
            block!(dx / 2, dy, self.watched_box(&mut pm, w, st, rounds_played, &team, intro));
        }
        out
    }

    fn minimap(&mut self, pm: &mut Pixmap, players: &[PState], number: &HashMap<SteamId, usize>, watched: Option<SteamId>, a: f32) {
        let (x0, y0, s) = (40.0 - (1.0 - a) * 420.0, 20.0, 350.0);
        Self::rect(pm, x0, y0, s, s + 30.0, Color::from_rgba8(PANEL.0, PANEL.1, PANEL.2, (PANEL.3 as f32 * a) as u8));
        let Some((px, py, sc, lower_z)) = self.radar_meta else { return };
        let (cx, cy, side) = self.radar_crop;
        let k = (s + 10.0) / side;
        let ox = x0 - 5.0 - cx * k;
        let oy = y0 + 10.0 - cy * k;
        if let Some(r) = &self.radar {
            let paint = PixmapPaint { opacity: 0.92 * a, quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() };
            let clip = {
                let mut m = tiny_skia::Mask::new(W, H).expect("mask");
                if let Some(rect) = Rect::from_xywh(x0, y0, s, s + 30.0) {
                    m.fill_path(&PathBuilder::from_rect(rect), FillRule::Winding, false, Transform::identity());
                }
                m
            };
            pm.draw_pixmap(0, 0, r.as_ref(), &paint, Transform::from_row(k, 0.0, 0.0, k, ox, oy), Some(&clip));
        }
        let _ = &self.radar_lower;
        let to = |p: &PState| -> (f32, f32) { (ox + (p.x - px) / sc * k, oy + (py - p.y) / sc * k) };
        let mut order: Vec<&PState> = players.iter().collect();
        order.sort_by_key(|p| (p.alive, Some(p.steamid) == watched));
        for p in order {
            let (x, y) = to(p);
            if !(x0..x0 + s).contains(&x) || !(y0..y0 + s + 30.0).contains(&y) {
                continue;
            }
            let c = if p.team == 3 { CT } else { T };
            let below = lower_z.is_some_and(|z| p.z < z);
            let alpha = if below { 0.55 } else { 1.0 } * a;
            if !p.alive {
                // ✕ where the player died.
                for (dx, dy) in [(1.0, 1.0), (1.0, -1.0)] {
                    let mut pb = PathBuilder::new();
                    pb.move_to(x - 5.0 * dx, y - 5.0 * dy);
                    pb.line_to(x + 5.0 * dx, y + 5.0 * dy);
                    if let Some(path) = pb.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(col(c, 0.8 * alpha));
                        paint.anti_alias = true;
                        pm.stroke_path(&path, &paint, &tiny_skia::Stroke { width: 2.5, ..Default::default() }, Transform::identity(), None);
                    }
                }
                continue;
            }
            if Some(p.steamid) == watched {
                Self::circle(pm, x, y, 13.0, Color::from_rgba8(255, 255, 255, (230.0 * alpha) as u8));
            }
            Self::circle(pm, x, y, 10.5, Color::from_rgba8(255, 255, 255, (255.0 * alpha) as u8));
            Self::circle(pm, x, y, 9.0, col(c, alpha));
            if p.inventory.iter().any(|i| i == "C4 Explosive") {
                Self::circle(pm, x + 8.0, y - 8.0, 4.5, Color::from_rgba8(230, 40, 40, (255.0 * alpha) as u8));
            }
            let n = number.get(&p.steamid).map(|n| (n % 10).to_string()).unwrap_or_default();
            self.text(pm, &n, x, y + 5.5, 15, Color::from_rgba8(255, 255, 255, (255.0 * alpha) as u8), Align::Center, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scorebar(&mut self, pm: &mut Pixmap, t: Tick, round: &clipforge_domain::Round, lt: &str, rt: &str, ls: u32, rs: u32, tr: f64, a: f32) {
        let y = 20.0 - (1.0 - a) * 110.0;
        let h = 70.0;
        let panel = Color::from_rgba8(PANEL.0, PANEL.1, PANEL.2, PANEL.3);
        // Team plates.
        let (lx, lw) = if self.has_logo(lt) { (490.0, 325.0) } else { (420.0, 395.0) };
        let rw = if self.has_logo(rt) { 325.0 } else { 395.0 };
        Self::grad(pm, lx, y, lw, h, Color::from_rgba8(30, 34, 42, 235), Color::from_rgba8(18, 20, 25, 235));
        Self::grad(pm, 1105.0, y, rw, h, Color::from_rgba8(18, 20, 25, 235), Color::from_rgba8(30, 34, 42, 235));
        Self::rect(pm, lx, y + h - 4.0, lw, 4.0, col(CT, 1.0));
        Self::rect(pm, 1105.0, y + h - 4.0, rw, 4.0, col(T, 1.0));
        self.logo(pm, lt, 420.0, y, h, CT, 1.0);
        self.logo(pm, rt, 1430.0, y, h, T, 1.0);
        self.text(pm, lt, lx + lw / 2.0, y + 47.0, 34, col(CT, 1.0), Align::Center, false);
        self.text(pm, rt, 1105.0 + rw / 2.0, y + 47.0, 34, col(T, 1.0), Align::Center, false);
        // Scores.
        Self::rect(pm, 815.0, y, 70.0, h, panel);
        Self::rect(pm, 1035.0, y, 70.0, h, panel);
        self.text(pm, &ls.to_string(), 850.0, y + 52.0, 44, col(CT, 1.0), Align::Center, true);
        self.text(pm, &rs.to_string(), 1070.0, y + 52.0, 44, col(T, 1.0), Align::Center, true);
        // Timer: round clock, bomb clock after a plant, frozen during freeze time.
        Self::rect(pm, 885.0, y, 150.0, h, Color::from_rgba8(8, 9, 12, 240));
        let plant = self.m.bomb.iter().find(|b| b.round == round.number && b.kind == BombKind::Planted && b.tick <= t).map(|b| b.tick);
        let defused = self.m.bomb.iter().any(|b| b.round == round.number && b.kind != BombKind::Planted && b.tick <= t);
        let after_end = t >= round.end_tick;
        let (clock, bomb) = if let Some(p) = plant.filter(|_| !defused && !after_end) {
            ((BOMB_S - (t - p) as f64 / tr).max(0.0), true)
        } else if t < round.freeze_end_tick {
            (((round.freeze_end_tick - t) as f64 / tr).max(0.0), false)
        } else {
            let end = if after_end { round.end_tick } else { t };
            ((ROUND_S - (end - round.freeze_end_tick) as f64 / tr).max(0.0), false)
        };
        let secs = clock.ceil() as i64;
        let label = format!("{}:{:02}", secs / 60, secs % 60);
        let blink = bomb && ((t as f64 / tr * 2.0) as i64) % 2 == 0;
        let cc = if bomb { Color::from_rgba8(235, 60, 50, if blink { 255 } else { 190 }) } else { Color::WHITE };
        if !bomb {
            self.text(pm, &label, 960.0, y + 40.0, 38, cc, Align::Center, true);
        }
        let total = if round.number > 24 { 24 + (round.number - 25) / 6 * 6 + 6 } else { 24 };
        let rl = format!("Round {}/{}", round.number, total);
        if !bomb {
            self.text(pm, &rl, 960.0, y + 62.0, 17, Color::from_rgba8(225, 228, 235, 255), Align::Center, false);
        }
        if bomb {
            // Planted: the clock becomes a blinking red C4 (no seconds), faster as time runs out.
            let rate = if clock < 10.0 { 4.0 } else { 1.5 };
            let pulse = (((t as f64 / tr) * rate * std::f64::consts::TAU).sin() * 0.5 + 0.5) as f32;
            Self::circle(pm, 960.0, y + 30.0, 21.0, Color::from_rgba8(200, 25, 25, (90.0 + 165.0 * pulse) as u8));
            self.icon(pm, "C4 Explosive", 960.0, y + 19.0, 22, 0.75 + 0.25 * pulse, false, Align::Center);
            let frac = (clock / BOMB_S) as f32;
            let t_w = if self.has_logo(rt) { 325.0 } else { 395.0 };
            Self::rect(pm, 1105.0, y + h, t_w, 6.0, Color::from_rgba8(40, 10, 10, 220));
            Self::rect(pm, 1105.0, y + h, t_w * frac, 6.0, Color::from_rgba8(235, 45, 40, 255));
            // Defuse: blue bar under the CT plate, running down over the defuse time (5 s with a
            // kit, 10 s without), ending on the defuse tick.
            if let Some(d) = self.m.bomb.iter().find(|b| b.round == round.number && b.kind == BombKind::Defused) {
                let kit = d.player.and_then(|p| self.track.at(d.tick).and_then(|(a, _, _)| a.iter().find(|s| s.steamid == p).map(|s| s.kit))).unwrap_or(false);
                let len = if kit { 5.0 } else { 10.0 };
                let start = d.tick - (len * tr) as Tick;
                if t >= start && t < d.tick {
                    // Defusing: a blue ring around the C4 that runs down to the defuse.
                    let left = ((d.tick - t) as f64 / tr / len) as f32;
                    let (cx, cy, rad) = (960.0f32, y + 30.0, 26.0f32);
                    let mut pb = PathBuilder::new();
                    let steps = 64;
                    let sweep = std::f32::consts::TAU * left;
                    for i in 0..=steps {
                        let ang = -std::f32::consts::FRAC_PI_2 + sweep * i as f32 / steps as f32;
                        let (px, py) = (cx + rad * ang.cos(), cy + rad * ang.sin());
                        if i == 0 {
                            pb.move_to(px, py)
                        } else {
                            pb.line_to(px, py)
                        }
                    }
                    if let Some(path) = pb.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(col(CT, 1.0));
                        paint.anti_alias = true;
                        pm.stroke_path(&path, &paint, &tiny_skia::Stroke { width: 5.0, line_cap: tiny_skia::LineCap::Round, ..Default::default() }, Transform::identity(), None);
                    }
                }
            }
        }
        // Round-won banner, slides down from under the clock until the next round starts.
        if after_end {
            if let Some(w) = round.winner {
                let since = (t - round.end_tick) as f64 / tr;
                let e = ease(since / 0.35);
                let team = if w == Self::side_a(round.number) { &self.info.team_ct_start } else { &self.info.team_t_start };
                let c = if w == Side::Ct { CT } else { T };
                let msg = if self.info.lang_tr { format!("{} ROUNDU KAZANDI", team.to_uppercase()) } else { format!("{} WIN THE ROUND", team.to_uppercase()) };
                let bw = (self.text_width(&msg, 24, false) + 60.0).max(300.0);
                let by = y + h + 4.0 - (1.0 - e) * 30.0;
                Self::rect(pm, 960.0 - bw / 2.0, by, bw, 38.0, col(c, 0.95 * e));
                Self::rect(pm, 960.0 - bw / 2.0, by + 34.0, bw * e, 4.0, Color::from_rgba8(255, 255, 255, (200.0 * e) as u8));
                self.text(pm, &msg, 960.0, by + 27.0, 24, Color::from_rgba8(255, 255, 255, (255.0 * e) as u8), Align::Center, false);
                return;
            }
        }
    }

    /// Kill feed under "players alive": each kill slides in from the right, stays ~5 s, slides out.
    fn killfeed(&mut self, pm: &mut Pixmap, t: Tick, tr: f64) {
        const SHOW_S: f64 = 5.0;
        let recent: Vec<clipforge_domain::Kill> = self
            .m
            .kills
            .iter()
            .filter(|k| k.tick <= t && (t - k.tick) as f64 / tr < SHOW_S + 0.4)
            .cloned()
            .collect();
        let recent: Vec<_> = recent.into_iter().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
        let mut y = 112.0;
        for k in &recent {
            let age = (t - k.tick) as f64 / tr;
            let ein = ease(age / 0.25);
            let eout = if age > SHOW_S { 1.0 - ease((age - SHOW_S) / 0.4) } else { 1.0 };
            let a = ein.min(eout);
            if a <= 0.01 {
                continue;
            }
            let side_c = |s: Option<Side>| if s == Some(Side::Ct) { CT } else { T };
            let killer = k.killer.map(|s| self.name(s)).filter(|n| !n.is_empty()).unwrap_or_else(|| k.killer_name.clone());
            let victim = { let n = self.name(k.victim); if n.is_empty() { k.victim_name.clone() } else { n } };
            let px = 21u32;
            let gap = 6.0;
            let white = Color::from_rgba8(255, 255, 255, (255.0 * a) as u8);
            // CS order: [blind] killer [+ (flash) assister] [in air] weapon [noscope] [smoke] [wallbang] [HS] victim.
            enum Part {
                Text(String, (u8, u8, u8)),
                Icon(String, u32),
                Plus,
            }
            let mut parts: Vec<Part> = vec![];
            if k.attacker_blind {
                parts.push(Part::Icon("blind_kill".into(), 20));
            }
            if k.killer.is_some() {
                parts.push(Part::Text(killer.clone(), side_c(k.killer_side)));
            }
            if let Some(asid) = k.assister {
                parts.push(Part::Plus);
                if k.assisted_flash {
                    parts.push(Part::Icon("flashbang_assist".into(), 20));
                }
                let an = self.name(asid);
                let aside = self.m.kills.iter().find(|x| x.killer == Some(asid)).and_then(|x| x.killer_side).or(k.killer_side);
                parts.push(Part::Text(an, side_c(aside)));
            }
            if k.in_air {
                parts.push(Part::Icon("inairkill".into(), 20));
            }
            // Generic "knife" kills show the knife the killer actually carries (Karambit, M9 …).
            let weapon = if matches!(k.weapon.as_str(), "knife" | "knife_t" | "knife_ct" | "weapon_knife") {
                k.killer
                    .and_then(|ks| self.track.at(k.tick).and_then(|(a, _, _)| a.iter().find(|s| s.steamid == ks).cloned()))
                    .and_then(|s| s.inventory.into_iter().find(|i| kind(i) == Kind::Knife && icon_key(i) != "taser"))
                    .unwrap_or_else(|| k.weapon.clone())
            } else {
                k.weapon.clone()
            };
            parts.push(Part::Icon(if k.killer.is_none() || k.killer == Some(k.victim) { "icon_suicide".into() } else { weapon }, 22));
            if k.noscope {
                parts.push(Part::Icon("noscope".into(), 20));
            }
            if k.thru_smoke {
                parts.push(Part::Icon("smoke_kill".into(), 20));
            }
            if k.penetrated > 0 {
                parts.push(Part::Icon("penetrate".into(), 20));
            }
            if k.headshot {
                parts.push(Part::Icon("icon_headshot".into(), 20));
            }
            parts.push(Part::Text(victim.clone(), side_c(k.victim_side)));
            // Measure, then draw right-aligned.
            let mut scratch = Pixmap::new(1, 1).expect("px");
            let mut widths = vec![];
            for p in &parts {
                widths.push(match p {
                    Part::Text(t, _) => self.text_width(t, px, false),
                    Part::Icon(n, h) => self.icon(&mut scratch, n, 0.0, -100.0, *h, 0.0, false, Align::Left).max(*h as f32 * 0.6),
                    Part::Plus => self.text_width("+", px, false),
                });
            }
            let w = 28.0 + widths.iter().sum::<f32>() + gap * (parts.len() as f32 - 1.0);
            let x = 1880.0 - w + (1.0 - ein) * 60.0;
            Self::rect(pm, x, y, w, 34.0, Color::from_rgba8(12, 14, 18, (215.0 * a) as u8));
            let mut cx = x + 14.0;
            for (p, pw) in parts.iter().zip(&widths) {
                match p {
                    Part::Text(t, c) => {
                        self.text(pm, t, cx, y + 25.0, px, col(*c, a), Align::Left, false);
                    }
                    Part::Icon(n, h) => {
                        self.icon(pm, n, cx, y + (34.0 - *h as f32) / 2.0, *h, a, false, Align::Left);
                    }
                    Part::Plus => {
                        self.text(pm, "+", cx, y + 25.0, px, white, Align::Left, false);
                    }
                }
                cx += pw + gap;
            }
            y += 40.0 * eout.max(0.0);
        }
    }

    fn alive_box(&mut self, pm: &mut Pixmap, ct: &[&PState], tt: &[&PState], a: f32) {
        let x = 1665.0 + (1.0 - a) * 300.0;
        let y = 20.0;
        let title = if self.info.lang_tr { "HAYATTA OLANLAR" } else { "PLAYERS ALIVE" };
        self.text(pm, title, x + 107.0, y + 15.0, 16, Color::WHITE, Align::Center, false);
        Self::rect(pm, x, y + 20.0, 215.0, 2.0, Color::from_rgba8(120, 200, 80, 255));
        let ca = ct.iter().filter(|p| p.alive).count();
        let ta = tt.iter().filter(|p| p.alive).count();
        self.text(pm, &ca.to_string(), x + 35.0, y + 65.0, 38, col(CT, 1.0), Align::Center, true);
        self.text(pm, "VS", x + 107.0, y + 60.0, 26, Color::WHITE, Align::Center, false);
        self.text(pm, &ta.to_string(), x + 180.0, y + 65.0, 38, col(T, 1.0), Align::Center, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn team_panel(&mut self, pm: &mut Pixmap, ps: &[&PState], stats: &HashMap<SteamId, Stat>, number: &HashMap<SteamId, usize>, watched: Option<SteamId>, left: bool, team: &str, a: f32) {
        let w = 350.0;
        let slide = (1.0 - a) * 420.0;
        let x0 = if left { 40.0 - slide } else { 1530.0 + slide };
        let c = if left { CT } else { T };
        let y_head = 636.0;
        // Team header (in place of the league banner): accent wedge + team name.
        Self::grad(pm, x0, y_head, w, 68.0, Color::from_rgba8(26, 30, 38, 235), Color::from_rgba8(14, 16, 20, 235));
        if left {
            Self::rect(pm, x0, y_head, 8.0, 68.0, col(c, 1.0));
        } else {
            Self::rect(pm, x0 + w - 8.0, y_head, 8.0, 68.0, col(c, 1.0));
        }
        self.logo(pm, team, if left { x0 + 16.0 } else { x0 + w - 68.0 }, y_head + 8.0, 52.0, c, 1.0);
        let inset = if self.has_logo(team) { 80.0 } else { 22.0 };
        let tx = if left { x0 + inset } else { x0 + w - inset };
        self.text(pm, &team.to_uppercase(), tx, y_head + 44.0, 28, col(c, 1.0), if left { Align::Left } else { Align::Right }, false);

        for (i, p) in ps.iter().take(5).enumerate() {
            let y = 708.0 + i as f32 * 68.0;
            let st = stats.get(&p.steamid).copied().unwrap_or_default();
            let num = number.get(&p.steamid).copied().unwrap_or(0) % 10;
            let name = format!("{}| {}", num, self.name(p.steamid));
            let al = if left { Align::Left } else { Align::Right };
            let ar = if left { Align::Right } else { Align::Left };
            let near = |d: f32| if left { x0 + d } else { x0 + w - d };
            let far = |d: f32| if left { x0 + w - d } else { x0 + d };
            if !p.alive {
                Self::rect(pm, x0, y, w, 66.0, Color::from_rgba8(PANEL.0, PANEL.1, PANEL.2, 200));
                Self::skull(pm, near(28.0), y + 32.0, 34.0, Color::from_rgba8(240, 240, 240, 255));
                self.text(pm, &name, near(56.0), y + 26.0, 19, Color::from_rgba8(200, 200, 205, 255), al, false);
                self.text(pm, &format!("${}", p.money), near(56.0), y + 56.0, 20, Color::from_rgba8(130, 210, 110, 255), al, true);
                for (j, (lbl, v)) in [("K", st.k), ("A", st.a), ("D", st.d)].iter().enumerate() {
                    let cx = if left { x0 + 245.0 + j as f32 * 30.0 } else { x0 + 45.0 + j as f32 * 30.0 };
                    self.text(pm, lbl, cx, y + 24.0, 16, Color::from_rgba8(200, 200, 205, 255), Align::Center, false);
                    self.text(pm, &v.to_string(), cx, y + 54.0, 20, Color::WHITE, Align::Center, true);
                }
                if st.round_kills > 0 {
                    Self::skull(pm, near(190.0), y + 47.0, 14.0, Color::WHITE);
                    self.text(pm, &st.round_kills.to_string(), near(202.0), y + 55.0, 14, Color::WHITE, al, true);
                }
                continue;
            }
            // Top row: health bar in team colour.
            let hpw = w * (p.hp.clamp(0, 100) as f32 / 100.0);
            Self::rect(pm, x0, y, w, 32.0, Color::from_rgba8(PANEL2.0, PANEL2.1, PANEL2.2, PANEL2.3));
            let hx = if left { x0 } else { x0 + w - hpw };
            Self::rect(pm, hx, y, hpw, 32.0, col(c, 0.92));
            let hpc = if p.hp <= 20 { Color::from_rgba8(255, 90, 80, 255) } else { Color::WHITE };
            self.text(pm, &p.hp.to_string(), near(8.0), y + 24.0, 22, hpc, al, true);
            self.text(pm, &name, near(56.0), y + 23.0, 19, Color::WHITE, al, false);
            if st.round_kills > 0 {
                let nw = self.text_width(&name, 19, false);
                let sx = if left { x0 + 70.0 + nw } else { x0 + w - 70.0 - nw };
                Self::skull(pm, sx, y + 15.0, 14.0, Color::WHITE);
                let kx = if left { sx + 10.0 } else { sx - 10.0 };
                self.text(pm, &st.round_kills.to_string(), kx, y + 24.0, 13, Color::WHITE, al, true);
            }
            let primary = p.inventory.iter().find(|i| kind(i) == Kind::Primary).cloned();
            let secondary = p.inventory.iter().find(|i| kind(i) == Kind::Secondary).cloned();
            let main = primary.clone().or(secondary.clone()).unwrap_or_else(|| "knife".into());
            let active_main = p.weapon == main;
            self.icon(pm, &main, far(8.0), y + 4.0, 24, if active_main { 1.0 } else { 0.65 }, !left, ar);
            if Some(p.steamid) == watched {
                let bx = if left { x0 + w } else { x0 - 4.0 };
                Self::rect(pm, bx, y, 4.0, 66.0, Color::from_rgba8(120, 220, 90, 255));
            }
            // Bottom row: armour, money, utility, secondary.
            Self::rect(pm, x0, y + 34.0, w, 32.0, Color::from_rgba8(PANEL.0, PANEL.1, PANEL.2, PANEL.3));
            if p.armor > 0 {
                Self::shield(pm, near(22.0), y + 50.0, 16.0, p.helmet, Color::from_rgba8(235, 235, 235, 255));
            }
            let mut mx = near(48.0);
            if p.kit {
                // Defuse kit: small pliers glyph.
                self.icon(pm, "defuser", mx, y + 40.0, 18, 1.0, false, al);
                mx = if left { mx + 22.0 } else { mx - 22.0 };
            }
            self.text(pm, &format!("${}", p.money), mx, y + 58.0, 20, Color::from_rgba8(130, 210, 110, 255), al, true);
            // Utility in the middle.
            let mut gx = if left { x0 + 230.0 } else { x0 + 120.0 };
            for g in p.inventory.iter().filter(|i| kind(i) == Kind::Grenade || kind(i) == Kind::Bomb) {
                let iw = self.icon(pm, g, gx, y + 39.0, 20, if *g == p.weapon { 1.0 } else { 0.75 }, false, Align::Right);
                gx -= iw + 4.0;
                let _ = gx;
            }
            if let (Some(_), Some(sec)) = (&primary, &secondary) {
                self.icon(pm, sec, far(8.0), y + 39.0, 20, if *sec == p.weapon { 1.0 } else { 0.65 }, !left, ar);
            }
        }
    }

    fn watched_box(&mut self, pm: &mut Pixmap, p: &PState, st: Stat, rounds: usize, team: &str, a: f32) {
        let y = 968.0 + (1.0 - a) * 140.0;
        let c = if p.team == 3 { CT } else { T };
        // Photo (HLTV) or, without one, the team logo, above the HP block.
        let pic = self.info.photos.get(&p.steamid).cloned().or_else(|| self.info.logos.get(team).cloned());
        if let Some((rgba, size)) = pic {
            if let Some(img) = rgba_pixmap(&rgba, size, size) {
                let side = 150.0;
                let (px, py) = (695.0 - side / 2.0, y + 50.0 - side);
                Self::grad(pm, 605.0, py + 20.0, 180.0, side - 20.0, Color::from_rgba8(30, 34, 42, 200), Color::from_rgba8(14, 16, 20, 200));
                let sc = side / size as f32;
                let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..PixmapPaint::default() };
                pm.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(sc, 0.0, 0.0, sc, px, py), None);
            }
        }
        // Name plate.
        self.logo(pm, team, 785.0, y, 50.0, c, 1.0);
        if !self.has_logo(team) {
            Self::rect(pm, 785.0, y, 50.0, 50.0, Color::from_rgba8(30, 34, 42, 240));
        }
        Self::grad(pm, 835.0, y, 300.0, 50.0, Color::from_rgba8(30, 34, 42, 240), Color::from_rgba8(14, 16, 20, 240));
        let name = self.name(p.steamid);
        let nw = self.text_width(&name, 30, false);
        self.text(pm, &name, 975.0, y + 36.0, 30, col(c, 1.0), Align::Center, false);
        self.flag(pm, p.steamid, 975.0 + nw / 2.0 + 14.0, y + 13.0, 26.0, 1.0);
        // HP / armour block.
        Self::rect(pm, 605.0, y + 50.0, 180.0, 50.0, col(c, 0.95));
        Self::rect(pm, 618.0, y + 70.0, 18.0, 6.0, Color::WHITE);
        Self::rect(pm, 624.0, y + 64.0, 6.0, 18.0, Color::WHITE);
        self.text(pm, &p.hp.to_string(), 642.0, y + 88.0, 32, Color::WHITE, Align::Left, true);
        Self::shield(pm, 714.0, y + 74.0, 18.0, p.helmet, Color::WHITE);
        self.text(pm, &p.armor.to_string(), 728.0, y + 88.0, 32, Color::WHITE, Align::Left, true);
        // K A D ADR.
        Self::rect(pm, 785.0, y + 50.0, 350.0, 50.0, Color::from_rgba8(PANEL.0, PANEL.1, PANEL.2, 235));
        let adr = st.dmg as f64 / rounds as f64;
        for (i, (l, v)) in [("K", st.k.to_string()), ("A", st.a.to_string()), ("D", st.d.to_string()), ("ADR", format!("{adr:.0}"))].iter().enumerate() {
            let cx = 882.0 + i as f32 * 50.0 + if i == 3 { 20.0 } else { 0.0 };
            self.text(pm, l, cx, y + 66.0, 14, col(c, 1.0), Align::Center, false);
            self.text(pm, v, cx, y + 94.0, 26, Color::WHITE, Align::Center, true);
        }
        // Weapon + ammo.
        Self::rect(pm, 1135.0, y + 50.0, 180.0, 50.0, Color::from_rgba8(PANEL2.0, PANEL2.1, PANEL2.2, 235));
        if !p.weapon.is_empty() {
            self.icon(pm, &p.weapon, 1145.0, y + 60.0, 28, 1.0, false, Align::Left);
        }
        if let Some(mg) = mag(&p.weapon) {
            let lbl = format!("/{mg}");
            let rw = self.text_width(&lbl, 16, true);
            self.text(pm, &lbl, 1305.0, y + 88.0, 16, Color::from_rgba8(190, 190, 195, 255), Align::Right, true);
            self.text(pm, &p.ammo.to_string(), 1301.0 - rw, y + 90.0, 30, Color::WHITE, Align::Right, true);
        }
    }
}

/// Which player the camera shows at `t`, from `(tick, steamid)` cuts sorted by tick.
pub fn watched_at(cuts: &[(Tick, SteamId)], t: Tick) -> Option<SteamId> {
    cuts.iter().rev().find(|c| c.0 <= t).or(cuts.first()).map(|c| c.1)
}

/// Builds the full HUD frame stream for `[start, start + duration]` as raw RGBA.
pub fn frames<'h>(hud: &'h mut Hud<'_>, start: Tick, duration_s: f64, cuts: &'h [(Tick, SteamId)]) -> impl Iterator<Item = Vec<u8>> + 'h {
    let tr = hud.m.tick_rate;
    let n = (duration_s * FPS as f64).ceil() as usize;
    (0..n).map(move |i| {
        let s = i as f64 / FPS as f64;
        let t = start + (s * tr).round() as Tick;
        let w = watched_at(cuts, t);
        let pm = hud.frame(t, w, s);
        // Pixmap is premultiplied; FFmpeg's overlay expects straight alpha.
        let mut d = pm.take();
        for px in d.chunks_exact_mut(4) {
            let a = px[3] as u16;
            if a > 0 && a < 255 {
                px[0] = (px[0] as u16 * 255 / a).min(255) as u8;
                px[1] = (px[1] as u16 * 255 / a).min(255) as u8;
                px[2] = (px[2] as u16 * 255 / a).min(255) as u8;
            }
        }
        d
    })
}

#[cfg(test)]
mod preview {
    use super::*;
    use clipforge_demo::DemoParser;

    /// HUD_DEMO=<.dem> HUD_OUT=<dir>: renders a few frames of the demo to PNG.
    #[test]
    #[ignore]
    fn hud_preview() {
        let demo = std::path::PathBuf::from(std::env::var("HUD_DEMO").unwrap());
        let out = std::path::PathBuf::from(std::env::var("HUD_OUT").unwrap());
        let parsed = clipforge_demo::DemoParser2.parse(&demo).unwrap();
        // Show every kill feed modifier on the round's kills.
        let mut data = parsed.data.clone();
        let rn = data.rounds[8].number;
        let mut n = 0;
        let base = data.kills.iter().filter(|k| k.round == rn).nth(3).map(|k| k.tick).unwrap_or(0);
        let mates: Vec<u64> = data.players.iter().map(|p| p.steamid).collect();
        for k in data.kills.iter_mut().filter(|k| k.round == rn) {
            match n {
                0 => { k.headshot = true; k.thru_smoke = true; k.penetrated = 1; }
                1 => { k.noscope = true; k.in_air = true; k.headshot = true; }
                2 => { k.attacker_blind = true; k.assister = mates.iter().copied().find(|s| Some(*s) != k.killer && *s != k.victim); k.assisted_flash = true; }
                _ => { k.assister = mates.iter().copied().find(|s| Some(*s) != k.killer && *s != k.victim); }
            }
            k.tick = base - (3 - n.min(3)) * 40;
            n += 1;
        }
        data.kills.sort_by_key(|k| k.tick);
        let m = &data;
        let r = &m.rounds[8];
        let kill = m.kills.iter().find(|k| k.round == r.number).unwrap();
        let plant = m.bomb.iter().find(|b| b.round == r.number && b.kind == BombKind::Planted).map(|b| b.tick);
        let track = clipforge_demo::ticks::parse_ticks(&demo, r.start_tick, r.end_tick + 64 * 6, 8).unwrap();
        let cs2 = std::path::Path::new("D:/SteamLibrary/steamapps/common/Counter-Strike Global Offensive");
        let info = HudInfo {
            team_ct_start: parsed.team_a.clone(),
            team_t_start: parsed.team_b.clone(),
            names: HashMap::new(),
            countries: m.players.iter().map(|p| (p.steamid, "tr".to_string())).collect(),
            logos: HashMap::new(),
            flags: crate::meta::flags(),
            photos: HashMap::new(),
            lang_tr: true,
        };
        let mut hud = Hud::new(m, &track, info, crate::mapimg::radar(cs2, &m.map), crate::mapimg::equipment_icons(cs2), (std::env::var("HUD_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1920), std::env::var("HUD_H").ok().and_then(|v| v.parse().ok()).unwrap_or(1080))).unwrap();
        let watched = kill.killer;
        let feed_t = m.kills.iter().filter(|k| k.round == r.number).nth(3).map(|k| k.tick + 16).unwrap_or(kill.tick);
        let mut shots = vec![("a_live", kill.tick - 64, 5.0), ("b_kill", kill.tick + 8, 5.0), ("e_feed", feed_t, 5.0), ("d_end", r.end_tick + 64, 1.0), ("a0_intro", r.freeze_end_tick, 0.25)];
        if let Some(p) = plant {
            shots.push(("c_bomb", p + 64 * 5, 5.0));
        }
        for (name, t, since) in shots {
            let t0 = std::time::Instant::now();
            let pm = hud.frame(t, watched, since);
            println!("{name} {:?}", t0.elapsed());
            pm.save_png(out.join(format!("hud_{name}.png"))).unwrap();
        }
        // Full pipeline: a 4 s grey "take" with the HUD overlaid by finalize_with_hud.
        let take = out.join("take");
        std::fs::create_dir_all(&take).unwrap();
        let ff = std::path::Path::new("F:/clipforge/tools/ffmpeg/bin/ffmpeg.exe");
        let mut r = crate::settings::AppSettings::defaults("x").render;
        r.width = std::env::var("HUD_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1920);
        r.height = std::env::var("HUD_H").ok().and_then(|v| v.parse().ok()).unwrap_or(1080);
        r.audio = false;
        std::process::Command::new(ff).args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc2=s={}x{}:r=60:d=4", r.width, r.height)]).arg(take.join("video.mp4")).status().unwrap();
        let cuts = vec![(kill.tick - 64 * 3, watched.unwrap())];
        let t0 = std::time::Instant::now();
        let (cw, ch) = (hud.cw, hud.ch);
        let mut fr = frames(&mut hud, kill.tick - 64 * 3, 4.0, &cuts);
        crate::media::finalize_with_hud(ff, &take, &out.join("overlay.mp4"), &r, "libx264", Some((&mut fr, cw, ch))).unwrap();
        println!("overlay {:?}", t0.elapsed());
    }
}

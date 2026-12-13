//! Montage / frag-movie renderer.
//!
//! A montage is an ordered list of library clips, each with in/out points, speed and the
//! transition into it, plus an optional music track, colour look, fades and a title card.
//! Everything is rendered in one FFmpeg `filter_complex` pass (xfade/acrossfade chain), so the
//! graph builder below is a pure function and unit-tested.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const TRANSITIONS: &[&str] = &[
    "cut", "fade", "fadeblack", "fadewhite", "dissolve", "wipeleft", "wiperight", "slideleft", "slideright", "circleopen", "circleclose", "radial", "zoomin", "pixelize", "hblur", "smoothleft",
];
pub const LOOKS: &[&str] = &["none", "vivid", "cinematic", "teal_orange", "warm", "cold", "bw", "contrast"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MontageItem {
    pub clip_id: String,
    pub in_s: f64,
    pub out_s: f64,
    /// 0.25 … 2.0; < 1 is slow motion.
    pub speed: f64,
    /// Transition from the previous item into this one (ignored for the first item).
    pub transition: String,
    pub transition_s: f64,
    /// Slow motion from 2 s before to 1 s after each kill in `kill_times` (clip seconds).
    #[serde(default)]
    pub kill_slowmo: bool,
    #[serde(default)]
    pub kill_times: Vec<f64>,
    /// Last `tail_slow_s` source seconds play at 0.5× (slow-motion outro before the ending).
    #[serde(default)]
    pub tail_slow_s: f64,
}

impl MontageItem {
    fn segments(&self, slow: f64) -> Vec<(f64, f64, f64)> {
        let kills: &[f64] = if self.kill_slowmo { &self.kill_times } else { &[] };
        let segs = crate::media::speed_segments(self.in_s, self.out_s, kills, slow);
        let tail = self.tail_slow_s.min((self.out_s - self.in_s) / 2.0);
        if tail <= 0.05 {
            return segs;
        }
        let cut = self.out_s - tail;
        let mut out = vec![];
        for (a, b, sp) in segs {
            if b <= cut {
                out.push((a, b, sp));
            } else if a >= cut {
                out.push((a, b, sp.min(0.5)));
            } else {
                out.push((a, cut, sp));
                out.push((cut, b, sp.min(0.5)));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Montage {
    pub title: String,
    pub items: Vec<MontageItem>,
    pub music: Option<String>,
    pub music_start_s: f64,
    /// End of the music range (e.g. 2:31–4:54 of a 5 min song); `None` = until the song ends.
    #[serde(default)]
    pub music_end_s: Option<f64>,
    #[serde(default)]
    pub music_fade_in_s: f64,
    #[serde(default = "default_music_fade_out")]
    pub music_fade_out_s: f64,
    /// Manual grade on top of the look: temperature −100 (cold) … 100 (warm),
    /// saturation/contrast 0…2 (1 = unchanged), brightness −0.3…0.3.
    #[serde(default)]
    pub temperature: f64,
    #[serde(default = "one")]
    pub saturation: f64,
    #[serde(default = "one")]
    pub contrast: f64,
    #[serde(default)]
    pub brightness: f64,
    /// 0 … 2 (1 = original level).
    pub music_volume: f64,
    pub game_volume: f64,
    pub look: String,
    pub letterbox: bool,
    /// "wide" (default): a real wide frame between the bars; "bars": 16:9 with black bars drawn.
    #[serde(default)]
    pub letterbox_mode: String,
    pub fade_in_s: f64,
    pub fade_out_s: f64,
    /// Title card text drawn over the first seconds; empty = none.
    pub intro_text: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Speed inside kill slow-motion windows.
    #[serde(default = "half")]
    pub slowmo_speed: f64,
    /// Scoreboard images (one per map, in montage order) shown after the clips.
    #[serde(default)]
    pub scoreboards: Vec<String>,
    /// Seconds each scoreboard stays on screen (3 … 10).
    #[serde(default = "five")]
    pub scoreboard_s: f64,
    /// Montage time where the music starts (the song range begins here).
    #[serde(default)]
    pub music_offset_s: f64,
    /// Text layers drawn over the gameplay.
    #[serde(default)]
    pub texts: Vec<TextLayer>,
    /// Footage from outside the clip library, referenced by items whose `clip_id` is the media id.
    #[serde(default)]
    pub media: Vec<ExtMedia>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextLayer {
    pub text: String,
    pub start_s: f64,
    pub dur_s: f64,
    /// Centre of the text, 0 … 1 of the frame.
    pub x: f64,
    pub y: f64,
    /// Font height as a fraction of the frame height.
    pub size: f64,
    /// "#rrggbb".
    pub color: String,
    /// Image layer: picture shown instead of text (`size` is then its height fraction).
    #[serde(default)]
    pub image: Option<String>,
    /// Custom fade in / out (s); `None` = automatic short fade.
    #[serde(default)]
    pub fade_in_s: Option<f64>,
    #[serde(default)]
    pub fade_out_s: Option<f64>,
}

impl TextLayer {
    /// Fade-in and fade-out lengths, never overlapping.
    fn fades(&self) -> (f64, f64) {
        let auto = (self.dur_s / 4.0).min(0.4);
        let half = self.dur_s / 2.0;
        (self.fade_in_s.unwrap_or(auto).clamp(0.0, half), self.fade_out_s.unwrap_or(auto).clamp(0.0, half))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtMedia {
    pub id: String,
    pub path: String,
    /// "video" or "image".
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub duration_s: f64,
}

fn five() -> f64 {
    5.0
}

/// Crossfade into and between scoreboards.
const BOARD_FADE_S: f64 = 0.6;

fn half() -> f64 {
    0.5
}

fn one() -> f64 {
    1.0
}
fn default_music_fade_out() -> f64 {
    2.0
}

/// Resolved input: the clip file plus whether it carries audio.
pub struct Input {
    pub path: PathBuf,
    pub has_audio: bool,
    /// Still image: looped for the item's length.
    pub image: bool,
}

pub fn validate(m: &Montage) -> Result<(), String> {
    if m.items.is_empty() {
        return Err("Add at least one clip to the montage.".into());
    }
    if m.items.len() > 200 {
        return Err("A montage can hold at most 200 clips.".into());
    }
    if !(144..=3840).contains(&m.width) || !(144..=3840).contains(&m.height) || ![24, 30, 60, 120, 144, 165, 240].contains(&m.fps) {
        return Err("Unsupported resolution or frame rate.".into());
    }
    for (i, it) in m.items.iter().enumerate() {
        if !(0.25..=2.0).contains(&it.speed) {
            return Err(format!("Clip {}: speed must be between 0.25× and 2×.", i + 1));
        }
        if it.out_s - it.in_s < 0.5 {
            return Err(format!("Clip {}: keep at least 0.5 s.", i + 1));
        }
        if !TRANSITIONS.contains(&it.transition.as_str()) {
            return Err(format!("Clip {}: unknown transition.", i + 1));
        }
    }
    if !LOOKS.contains(&m.look.as_str()) {
        return Err("Unknown colour look.".into());
    }
    if let Some(end) = m.music_end_s {
        if end <= m.music_start_s + 1.0 {
            return Err("The music range must be at least 1 second long.".into());
        }
    }
    if !(-100.0..=100.0).contains(&m.temperature) || !(0.0..=2.0).contains(&m.saturation) || !(0.0..=2.0).contains(&m.contrast) || !(-0.3..=0.3).contains(&m.brightness) {
        return Err("Colour adjustments are out of range.".into());
    }
    if !m.scoreboards.is_empty() && !(3.0..=10.0).contains(&m.scoreboard_s) {
        return Err("Each scoreboard must stay 3 to 10 seconds.".into());
    }
    if m.scoreboards.len() > 10 {
        return Err("At most 10 scoreboards.".into());
    }
    if m.texts.len() > 50 || m.media.len() > 200 {
        return Err("Too many text layers or media files.".into());
    }
    for t in &m.texts {
        let hex = t.color.len() == 7 && t.color.starts_with('#') && t.color[1..].chars().all(|c| c.is_ascii_hexdigit());
        let max_size = if t.image.is_some() { 1.0 } else { 0.3 };
        let fades_ok = [t.fade_in_s, t.fade_out_s].iter().flatten().all(|f| (0.0..=10.0).contains(f));
        if t.text.chars().count() > 200 || t.dur_s < 0.2 || t.start_s < 0.0 || !(0.0..=1.0).contains(&t.x) || !(0.0..=1.0).contains(&t.y) || !(0.02..=max_size).contains(&t.size) || !hex || !fades_ok {
            return Err("A text layer has invalid settings.".into());
        }
        if let Some(img) = &t.image {
            let ext = Path::new(img).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) || !Path::new(img).is_file() {
                return Err("An image layer file is missing or not an image.".into());
            }
        }
    }
    if !(0.0..=600.0).contains(&m.music_offset_s) {
        return Err("Music position is out of range.".into());
    }
    if !(0.2..=0.8).contains(&m.slowmo_speed) {
        return Err("Slow-motion speed must be between 0.25× and 0.75×.".into());
    }
    if !(0.0..=2.0).contains(&m.music_volume) || !(0.0..=2.0).contains(&m.game_volume) {
        return Err("Volumes must be between 0 and 200 %.".into());
    }
    Ok(())
}

use crate::media::atempo;

fn look_filter(look: &str) -> Option<&'static str> {
    Some(match look {
        "vivid" => "eq=saturation=1.35:contrast=1.08",
        "cinematic" => "eq=contrast=1.12:saturation=0.85:gamma=0.97,colorbalance=rs=0.04:bs=-0.04:rh=0.03:bh=-0.05",
        "teal_orange" => "colorbalance=rs=-0.08:gs=-0.02:bs=0.12:rh=0.12:gh=0.03:bh=-0.10,eq=saturation=1.15:contrast=1.06",
        "warm" => "colorbalance=rs=0.08:rm=0.05:bs=-0.06,eq=saturation=1.1",
        "cold" => "colorbalance=bs=0.10:bm=0.05:rs=-0.05,eq=saturation=0.95",
        "bw" => "hue=s=0,eq=contrast=1.15",
        "contrast" => "eq=contrast=1.25:saturation=1.1:brightness=-0.02",
        _ => return None,
    })
}

/// Escapes text for FFmpeg's drawtext (inside a single-quoted filter argument).
fn drawtext_escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(80)
        .map(|c| match c {
            '\'' => "\u{2019}".to_string(),
            ':' => "\\:".to_string(),
            '\\' => "\\\\".to_string(),
            '%' => "\\%".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// Output length of each item and of the whole montage after transitions overlap.
/// Length of the clip part only (before scoreboards).
pub fn clips_length(m: &Montage) -> f64 {
    timeline_clips(m).1
}

/// Item lengths and the full montage length, scoreboards included.
pub fn timeline(m: &Montage) -> (Vec<f64>, f64) {
    let (lens, clips) = timeline_clips(m);
    let boards = m.scoreboards.len() as f64 * (m.scoreboard_s - BOARD_FADE_S);
    (lens, clips + boards.max(0.0))
}

fn timeline_clips(m: &Montage) -> (Vec<f64>, f64) {
    let lens: Vec<f64> = m.items.iter().map(|i| crate::media::segments_len(&i.segments(m.slowmo_speed)) / i.speed).collect();
    let mut total = 0.0;
    for (i, l) in lens.iter().enumerate() {
        total += l;
        if i > 0 {
            total -= overlap(&m.items[i], lens[i - 1].min(*l));
        }
    }
    (lens, total)
}

fn overlap(it: &MontageItem, max: f64) -> f64 {
    if it.transition == "cut" {
        0.0
    } else {
        it.transition_s.clamp(0.1, 2.0).min(max / 2.0)
    }
}

/// Builds the FFmpeg argument list (everything after the binary).
pub fn ffmpeg_args(m: &Montage, inputs: &[Input], music: Option<&Path>, font: Option<&Path>, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = vec!["-y".into(), "-v".into(), "error".into(), "-progress".into(), "pipe:1".into(), "-nostats".into()];
    for (k, i) in inputs.iter().enumerate() {
        if i.image {
            let len = m.items.get(k).map(|it| it.out_s + 1.0).unwrap_or(5.0);
            a.extend(["-loop".into(), "1".into(), "-framerate".into(), m.fps.to_string(), "-t".into(), format!("{len:.3}")]);
        }
        a.extend(["-i".into(), i.path.display().to_string()]);
    }
    for b in &m.scoreboards {
        if !b.to_ascii_lowercase().ends_with(".webm") {
            a.extend(["-loop".into(), "1".into(), "-framerate".into(), m.fps.to_string(), "-t".into(), format!("{:.3}", m.scoreboard_s)]);
        }
        a.extend(["-i".into(), b.clone()]);
    }
    if let Some(mu) = music {
        a.extend(["-ss".into(), format!("{:.3}", m.music_start_s.max(0.0))]);
        if let Some(end) = m.music_end_s {
            a.extend(["-to".into(), format!("{:.3}", end)]);
        }
        a.extend(["-i".into(), mu.display().to_string()]);
    }
    // Image layers: looped stills, after all other inputs.
    let img_base = inputs.len() + m.scoreboards.len() + usize::from(music.is_some());
    let images: Vec<&TextLayer> = m.texts.iter().filter(|t| t.image.is_some()).collect();
    for l in &images {
        a.extend(["-loop".into(), "1".into(), "-framerate".into(), m.fps.to_string(), "-t".into(), format!("{:.3}", l.start_s + l.dur_s + 0.1)]);
        a.extend(["-i".into(), l.image.clone().unwrap_or_default()]);
    }
    let (lens, total) = timeline(m);
    let (w, h, fps) = (m.width, m.height, m.fps);
    let mut g: Vec<String> = vec![];
    for (i, it) in m.items.iter().enumerate() {
        // Fill the frame (no side bars for 16:10/4:3 recordings): scale to cover, crop the overflow.
        let fit = format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}");
        let post = format!(",{fit},setsar=1,fps={fps},format=yuv420p,settb=AVTB");
        let segs = it.segments(m.slowmo_speed);
        if segs.len() > 1 {
            g.extend(crate::media::ramp_graph(i, &segs, it.speed, inputs[i].has_audio, &post, &format!("v{i}"), &format!("a{i}")));
            continue;
        }
        g.push(format!("[{i}:v]trim=start={:.3}:end={:.3},setpts=(PTS-STARTPTS)/{:.4}{post}[v{i}]", it.in_s, it.out_s, it.speed));
        if inputs[i].has_audio {
            g.push(format!(
                "[{i}:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,{},aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}]",
                it.in_s,
                it.out_s,
                atempo(it.speed)
            ));
        } else {
            g.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={:.3},aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}]", lens[i]));
        }
    }
    // Chain transitions.
    let (mut vlab, mut alab) = ("v0".to_string(), "a0".to_string());
    let mut acc = lens[0];
    for i in 1..m.items.len() {
        let it = &m.items[i];
        let d = overlap(it, lens[i - 1].min(lens[i]));
        let (nv, na) = (format!("vx{i}"), format!("ax{i}"));
        if d == 0.0 {
            g.push(format!("[{vlab}][v{i}]concat=n=2:v=1:a=0[{nv}]"));
            g.push(format!("[{alab}][a{i}]concat=n=2:v=0:a=1[{na}]"));
        } else {
            g.push(format!("[{vlab}][v{i}]xfade=transition={}:duration={d:.3}:offset={:.3}[{nv}]", it.transition, acc - d));
            g.push(format!("[{alab}][a{i}]acrossfade=d={d:.3}:c1=tri:c2=tri[{na}]"));
        }
        acc += lens[i] - d;
        vlab = nv;
        alab = na;
    }
    // Look, letterbox, title card, fades.
    let mut vf: Vec<String> = vec![];
    if let Some(l) = look_filter(&m.look) {
        vf.push(l.to_string());
    }
    if m.temperature.abs() >= 1.0 {
        // Lower Kelvin renders warmer; ±100 maps to 3500 K … 9500 K around neutral 6500 K.
        vf.push(format!("colortemperature=temperature={:.0}", 6500.0 - m.temperature * 30.0));
    }
    if (m.saturation - 1.0).abs() > 0.005 || (m.contrast - 1.0).abs() > 0.005 || m.brightness.abs() > 0.005 {
        vf.push(format!("eq=saturation={:.3}:contrast={:.3}:brightness={:.3}", m.saturation, m.contrast, m.brightness));
    }
    // Wide (cinematic) frames are already cropped; bars are only drawn on 16:9-like outputs.
    if m.letterbox && (w as f64 / h as f64) <= 1.9 {
        let bar = (h as f64 * 0.11).round() as u32;
        vf.push(format!("drawbox=x=0:y=0:w=iw:h={bar}:color=black:t=fill,drawbox=x=0:y=ih-{bar}:w=iw:h={bar}:color=black:t=fill"));
    }
    if !m.intro_text.trim().is_empty() {
        let font = font.map(|f| format!("fontfile='{}':", f.display().to_string().replace('\\', "/").replace(':', "\\:"))).unwrap_or_default();
        vf.push(format!(
            "drawtext={font}text='{}':fontsize={}:fontcolor=white:borderw=3:bordercolor=black@0.6:x=(w-text_w)/2:y=(h-text_h)/2:alpha='if(lt(t,0.4),t/0.4,if(lt(t,2.6),1,max(0,(3.2-t)/0.6)))':enable='lt(t,3.2)'",
            drawtext_escape(m.intro_text.trim()),
            (h / 12).max(24)
        ));
    }
    for tl in m.texts.iter().filter(|t| t.image.is_none() && !t.text.trim().is_empty()) {
        let font = font.map(|f| format!("fontfile='{}':", f.display().to_string().replace('\\', "/").replace(':', "\\:"))).unwrap_or_default();
        let (st, en) = (tl.start_s, tl.start_s + tl.dur_s);
        let (fi, fo) = tl.fades();
        let (fi, fo) = (fi.max(0.001), fo.max(0.001));
        vf.push(format!(
            "drawtext={font}text='{}':fontsize={}:fontcolor=0x{}:borderw=3:bordercolor=black@0.6:x=w*{:.4}-text_w/2:y=h*{:.4}-text_h/2:alpha='if(lt(t,{st:.3}+{fi:.3}),(t-{st:.3})/{fi:.3},if(gt(t,{en:.3}-{fo:.3}),({en:.3}-t)/{fo:.3},1))':enable='between(t,{st:.3},{en:.3})'",
            drawtext_escape(tl.text.trim()),
            ((h as f64) * tl.size).round().max(10.0) as u32,
            &tl.color[1..],
            tl.x,
            tl.y
        ));
    }
    // With an ending, the gameplay fades to black before the scenes fade in.
    let clips_len = clips_length(m);
    let ending = !m.scoreboards.is_empty();
    let fo_clips = m.fade_out_s.clamp(0.0, 10.0).min(clips_len / 3.0);
    if ending && fo_clips > 0.0 {
        vf.push(format!("fade=t=out:st={:.3}:d={fo_clips:.3}", clips_len - fo_clips));
    }
    // Grade, bars and title apply to the gameplay only; scoreboards stay clean.
    vf.push("settb=AVTB".into());
    g.push(format!("[{vlab}]{}[vgraded0]", vf.join(",")));
    // Image layers on top of the graded gameplay, with their own fades.
    let mut glab = "vgraded0".to_string();
    for (k, l) in images.iter().enumerate() {
        let (st, en) = (l.start_s, l.start_s + l.dur_s);
        let (fi, fo) = l.fades();
        let mut f = vec![format!("scale=-2:{}", ((h as f64) * l.size).round().max(2.0) as u32), "format=rgba".to_string()];
        if fi > 0.0 {
            f.push(format!("fade=t=in:st={st:.3}:d={fi:.3}:alpha=1"));
        }
        if fo > 0.0 {
            f.push(format!("fade=t=out:st={:.3}:d={fo:.3}:alpha=1", en - fo));
        }
        g.push(format!("[{}:v]{}[im{k}]", img_base + k, f.join(",")));
        g.push(format!(
            "[{glab}][im{k}]overlay=x=W*{:.4}-w/2:y=H*{:.4}-h/2:eof_action=pass:enable='between(t,{st:.3},{en:.3})',format=yuv420p[ov{k}]",
            l.x, l.y
        ));
        glab = format!("ov{k}");
    }
    g.push(format!("[{glab}]settb=AVTB[vgraded]"));
    let (mut vlab, mut alab) = ("vgraded".to_string(), alab);
    let mut acc = clips_length(m);
    for (j, _) in m.scoreboards.iter().enumerate() {
        let bi = inputs.len() + j;
        let d = BOARD_FADE_S;
        g.push(format!(
            "[{bi}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p,tpad=stop_mode=clone:stop_duration={:.3},trim=duration={:.3},setpts=PTS-STARTPTS,settb=AVTB[bv{j}]",
            m.scoreboard_s,
            m.scoreboard_s
        ));
        g.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={:.3},aformat=sample_fmts=fltp:channel_layouts=stereo[ba{j}]", m.scoreboard_s));
        g.push(format!("[{vlab}][bv{j}]xfade=transition=fade:duration={d:.3}:offset={:.3}[bx{j}]", acc - d));
        g.push(format!("[{alab}][ba{j}]acrossfade=d={d:.3}:c1=tri:c2=tri[bax{j}]"));
        acc += m.scoreboard_s - d;
        vlab = format!("bx{j}");
        alab = format!("bax{j}");
    }
    let fi = m.fade_in_s.clamp(0.0, 10.0).min(total / 3.0);
    let fo = if ending { m.fade_out_s.clamp(0.0, 1.0) } else { m.fade_out_s.clamp(0.0, 10.0).min(total / 3.0) };
    let mut fades: Vec<String> = vec![];
    if fi > 0.0 {
        fades.push(format!("fade=t=in:st=0:d={fi:.3}"));
    }
    if fo > 0.0 {
        fades.push(format!("fade=t=out:st={:.3}:d={fo:.3}", total - fo));
    }
    g.push(format!("[{vlab}]{}[vout]", if fades.is_empty() { "null".to_string() } else { fades.join(",") }));

    let mut af = vec![format!("volume={:.3}", m.game_volume)];
    if fi > 0.0 {
        af.push(format!("afade=t=in:st=0:d={fi:.3}"));
    }
    if fo > 0.0 {
        if ending {
            af.push(format!("afade=t=out:st={:.3}:d={:.3}", clips_len - fo_clips.max(0.3), fo_clips.max(0.3)));
        } else {
            af.push(format!("afade=t=out:st={:.3}:d={fo:.3}", total - fo));
        }
    }
    if music.is_some() {
        let mi = inputs.len() + m.scoreboards.len();
        g.push(format!("[{alab}]{}[game]", af.join(",")));
        // The chosen range may be shorter than the montage; then the music simply ends (faded).
        let off = m.music_offset_s.max(0.0).min((total - 0.5).max(0.0));
        // With an ending (scoreboards), the music is fully faded out when the clips end.
        let music_end = if m.scoreboards.is_empty() { total } else { clips_length(m) };
        let music_len = m.music_end_s.map(|e| (e - m.music_start_s).max(0.0)).unwrap_or(f64::MAX).min((music_end - off).max(0.5));
        let mut mf = vec![
            format!("atrim=duration={music_len:.3}"),
            "asetpts=PTS-STARTPTS".into(),
            "aresample=48000".into(),
            "aformat=sample_fmts=fltp:channel_layouts=stereo".into(),
            format!("volume={:.3}", m.music_volume),
        ];
        let mfi = m.music_fade_in_s.clamp(0.0, 10.0).min(music_len / 2.0);
        let mfo = m.music_fade_out_s.clamp(0.0, 10.0).min(music_len / 2.0);
        if mfi > 0.0 {
            mf.push(format!("afade=t=in:st=0:d={mfi:.3}"));
        }
        if mfo > 0.0 {
            mf.push(format!("afade=t=out:st={:.3}:d={mfo:.3}", music_len - mfo));
        }
        if off > 0.0 {
            let ms = (off * 1000.0).round() as u64;
            mf.push(format!("adelay={ms}|{ms}"));
        }
        g.push(format!("[{mi}:a]{}[mus]", mf.join(",")));
        g.push("[game][mus]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.95[aout]".into());
    } else {
        g.push(format!("[{alab}]{}[aout]", af.join(",")));
    }

    a.extend(["-filter_complex".into(), g.join(";")]);
    a.extend(
        ["-map", "[vout]", "-map", "[aout]", "-c:v", "libx264", "-preset", "medium", "-crf", "17", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart"]
            .map(String::from),
    );
    a.extend(["-t".into(), format!("{total:.3}")]);
    a.push(out.display().to_string());
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(tr: &str, speed: f64) -> MontageItem {
        MontageItem { clip_id: "c".into(), in_s: 1.0, out_s: 7.0, speed, transition: tr.into(), transition_s: 0.5, kill_slowmo: false, kill_times: vec![], tail_slow_s: 0.0 }
    }

    fn montage(items: Vec<MontageItem>) -> Montage {
        Montage {
            title: "t".into(),
            items,
            music: None,
            music_start_s: 0.0,
            music_end_s: None,
            music_fade_in_s: 1.0,
            music_fade_out_s: 2.0,
            temperature: 40.0,
            saturation: 1.2,
            contrast: 1.0,
            brightness: 0.0,
            music_volume: 0.8,
            game_volume: 1.0,
            look: "cinematic".into(),
            letterbox: true,
            letterbox_mode: String::new(),
            fade_in_s: 0.5,
            fade_out_s: 1.0,
            intro_text: "ACE: it's 100%".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            slowmo_speed: 0.5,
            scoreboards: vec![],
            scoreboard_s: 5.0,
            music_offset_s: 0.0,
            texts: vec![],
            media: vec![],
        }
    }

    #[test]
    fn timeline_accounts_for_speed_and_transitions() {
        let m = montage(vec![item("cut", 1.0), item("fade", 0.5), item("cut", 2.0)]);
        let (lens, total) = timeline(&m);
        assert_eq!(lens, vec![6.0, 12.0, 3.0]);
        assert!((total - (6.0 + 12.0 - 0.5 + 3.0)).abs() < 1e-9);
    }

    #[test]
    fn graph_chains_xfade_music_and_escapes_text() {
        let m = montage(vec![item("cut", 1.0), item("wipeleft", 0.5)]);
        let inputs = [Input { path: "a.mp4".into(), has_audio: true, image: false }, Input { path: "b.mp4".into(), has_audio: false, image: false }];
        let a = ffmpeg_args(&m, &inputs, Some(Path::new("m.mp3")), None, Path::new("o.mp4"));
        let g = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(g.contains("xfade=transition=wipeleft:duration=0.500:offset=5.500"));
        assert!(g.contains("setpts=(PTS-STARTPTS)/0.5000"), "slow motion on video");
        assert!(g.contains("anullsrc"), "silent input gets generated audio");
        assert!(g.contains("[2:a]"), "music is the input after the clips");
        assert!(g.contains("it\u{2019}s 100\\%"));
        assert_eq!(atempo(0.25), "atempo=0.5,atempo=0.5000");
        assert!(g.contains("colortemperature=temperature=5300"));
        assert!(g.contains("eq=saturation=1.200"));
        assert!(g.contains("afade=t=in:st=0:d=1.000"), "music fades in");
    }

    #[test]
    fn music_range_is_cut_and_faded() {
        let mut m = montage(vec![item("cut", 1.0)]);
        m.music_start_s = 151.0;
        m.music_end_s = Some(154.0);
        let a = ffmpeg_args(&m, &[Input { path: "a.mp4".into(), has_audio: true, image: false }], Some(Path::new("m.mp3")), None, Path::new("o.mp4"));
        assert!(a.windows(4).any(|w| w == ["-ss", "151.000", "-to", "154.000"]));
        let g = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(g.contains("atrim=duration=3.000"), "3 s of music for a 6 s montage");
        assert!(g.contains("afade=t=out:st=1.500:d=1.500"));
    }

    #[test]
    fn kill_slowmo_lengthens_the_item_and_splits_the_input() {
        let mut it = item("cut", 1.0);
        it.kill_slowmo = true;
        it.kill_times = vec![4.0];
        let m = montage(vec![it]);
        let (lens, _) = timeline(&m);
        // 1–2 normal, 2–5 at 0.5× (6 s), 5–7 normal: 1 + 6 + 2.
        assert!((lens[0] - 9.0).abs() < 1e-9);
        let a = ffmpeg_args(&m, &[Input { path: "a.mp4".into(), has_audio: true, image: false }], None, None, Path::new("o.mp4"));
        let g = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(g.contains("[0:v]split=3") && g.contains("concat=n=3:v=1:a=1[v0][a0]"));
    }

    #[test]
    fn scoreboards_follow_the_clips_and_shift_the_music_input() {
        let mut m = montage(vec![item("cut", 1.0), item("fade", 1.0)]);
        m.scoreboards = vec!["s1.png".into(), "s2.png".into()];
        m.scoreboard_s = 4.0;
        let (_, total) = timeline(&m);
        let clips = clips_length(&m);
        assert!((total - (clips + 2.0 * (4.0 - BOARD_FADE_S))).abs() < 1e-9);
        let inputs = [Input { path: "a.mp4".into(), has_audio: true, image: false }, Input { path: "b.mp4".into(), has_audio: true, image: false }];
        let a = ffmpeg_args(&m, &inputs, Some(Path::new("m.mp3")), None, Path::new("o.mp4"));
        assert!(a.windows(2).any(|w| w == ["-i", "s1.png"]));
        let g = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(g.contains("[2:v]scale") && g.contains("[3:v]scale"), "boards are inputs 2 and 3");
        assert!(g.contains("[4:a]"), "music comes after the boards");
        assert!(g.contains(&format!("offset={:.3}", clips - BOARD_FADE_S)));
        m.scoreboard_s = 12.0;
        assert!(validate(&m).is_err());
    }

    #[test]
    fn text_layers_music_offset_and_images() {
        let mut m = montage(vec![item("cut", 1.0), item("cut", 1.0)]);
        m.texts = vec![TextLayer { text: "XANTARES".into(), start_s: 1.0, dur_s: 2.0, x: 0.5, y: 0.8, size: 0.08, color: "#ffcc00".into(), image: None, fade_in_s: None, fade_out_s: None }];
        m.music_offset_s = 2.5;
        let inputs = [Input { path: "a.png".into(), has_audio: false, image: true }, Input { path: "b.mp4".into(), has_audio: true, image: false }];
        let a = ffmpeg_args(&m, &inputs, Some(Path::new("m.mp3")), None, Path::new("o.mp4"));
        assert_eq!(a[a.iter().position(|x| x == "a.png").unwrap() - 7], "-loop");
        let g = &a[a.iter().position(|x| x == "-filter_complex").unwrap() + 1];
        assert!(g.contains("text='XANTARES'") && g.contains("fontcolor=0xffcc00") && g.contains("between(t,1.000,3.000)"));
        assert!(g.contains("adelay=2500|2500"));
        assert!(validate(&m).is_ok());
        m.texts[0].color = "red".into();
        assert!(validate(&m).is_err());
    }

    #[test]
    fn validation_rejects_bad_input() {
        assert!(validate(&montage(vec![])).is_err());
        assert!(validate(&montage(vec![item("cut", 4.0)])).is_err());
        assert!(validate(&montage(vec![item("explode", 1.0)])).is_err());
        assert!(validate(&montage(vec![item("fade", 1.0)])).is_ok());
    }
}

static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Items rendered per FFmpeg pass. Every open input costs decoder memory, so long montages
/// are rendered in batches first and then joined (with their transitions) in a final pass.
const BATCH: usize = 6;

/// Same timeline with all items, rendered with bounded memory. `music`/`font` as in `ffmpeg_args`.
pub fn render_montage(ffmpeg: &Path, m: &Montage, inputs: &[Input], music: Option<&Path>, font: Option<&Path>, out: &Path, on_progress: &dyn Fn(f64)) -> Result<(), String> {
    let (_, total) = timeline(m);
    if m.items.len() <= BATCH + 2 {
        return render(ffmpeg, &ffmpeg_args(m, inputs, music, font, out), total, out, on_progress);
    }
    let (lens, _) = timeline_clips(m);
    let groups: Vec<std::ops::Range<usize>> = (0..m.items.len()).step_by(BATCH).map(|a| a..(a + BATCH).min(m.items.len())).collect();
    let passes = groups.len() as f64 + 1.0;
    let mut parts: Vec<PathBuf> = vec![];
    let cleanup = |parts: &[PathBuf]| parts.iter().for_each(|p| drop(std::fs::remove_file(p)));
    let mut final_items = vec![];
    for (k, g) in groups.iter().enumerate() {
        // Plain gameplay with its own transitions; grade, text, music and fades come in the final pass.
        let sub = Montage {
            items: m.items[g.clone()].to_vec(),
            music: None,
            look: "none".into(),
            saturation: 1.0,
            contrast: 1.0,
            brightness: 0.0,
            temperature: 0.0,
            letterbox: false,
            fade_in_s: 0.0,
            fade_out_s: 0.0,
            game_volume: 1.0,
            intro_text: String::new(),
            texts: vec![],
            scoreboards: vec![],
            ..m.clone()
        };
        let part = out.with_extension(format!("part{k}.mp4"));
        let mut args = ffmpeg_args(&sub, &inputs[g.clone()], None, None, &part);
        intermediate_quality(&mut args);
        let sub_len = timeline_clips(&sub).1;
        if let Err(e) = render(ffmpeg, &args, sub_len, &part, &|p| on_progress((k as f64 + p) / passes)) {
            cleanup(&parts);
            return Err(e);
        }
        parts.push(part);
        let first = &m.items[g.start];
        // Keep the exact transition length the full timeline would use at this boundary.
        let d = if g.start == 0 { 0.0 } else { overlap(first, lens[g.start - 1].min(lens[g.start])) };
        final_items.push(MontageItem {
            clip_id: format!("part{k}"),
            in_s: 0.0,
            out_s: sub_len,
            speed: 1.0,
            transition: if d == 0.0 { "cut".into() } else { first.transition.clone() },
            transition_s: d.max(0.1),
            kill_slowmo: false,
            kill_times: vec![],
            tail_slow_s: 0.0,
        });
    }
    let fm = Montage { items: final_items, ..m.clone() };
    let fin: Vec<Input> = parts.iter().map(|p| Input { path: p.clone(), has_audio: true, image: false }).collect();
    let res = render(ffmpeg, &ffmpeg_args(&fm, &fin, music, font, out), total, out, &|p| on_progress(((passes - 1.0) + p) / passes));
    cleanup(&parts);
    res
}

/// Near-lossless, fast settings for batch files that are encoded again.
fn intermediate_quality(args: &mut [String]) {
    for i in 1..args.len() {
        match (args[i - 1].as_str(), args[i].as_str()) {
            ("-preset", _) => args[i] = "veryfast".into(),
            ("-crf", _) => args[i] = "10".into(),
            ("-b:a", _) => args[i] = "320k".into(),
            _ => {}
        }
    }
}

/// Runs FFmpeg, reporting progress 0…1 from `-progress` output. Removes partial output on failure.
pub fn render(ffmpeg: &Path, args: &[String], total_s: f64, out: &Path, on_progress: &dyn Fn(f64)) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    let mut c = Command::new(ffmpeg);
    c.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| format!("could not start FFmpeg: {e}"))?;
    let stderr = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = std::io::Read::read_to_string(&mut e, &mut s);
        }
        s
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if CANCEL.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = child.kill();
                break;
            }
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                on_progress((us / 1e6 / total_s.max(0.1)).clamp(0.0, 0.99));
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    if CANCEL.load(std::sync::atomic::Ordering::SeqCst) {
        let _ = std::fs::remove_file(out);
        return Err("Export cancelled.".into());
    }
    if !status.success() || !out.is_file() {
        let _ = std::fs::remove_file(out);
        return Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("FFmpeg failed").to_string());
    }
    on_progress(1.0);
    Ok(())
}

#[cfg(test)]
mod render_check {
    use super::*;

    /// `cargo test -- --ignored print_args`: prints a real graph for manual FFmpeg checks.
    #[test]
    #[ignore]
    fn print_args() {
        let dir = std::env::var("MONTAGE_DIR").unwrap();
        let d = Path::new(&dir);
        let it = |tr: &str| MontageItem { clip_id: "c".into(), in_s: 0.0, out_s: 6.0, speed: 1.0, transition: tr.into(), transition_s: 0.6, kill_slowmo: true, kill_times: vec![3.0], tail_slow_s: 0.0 };
        let mut m = tests_support::montage(vec![it("cut"), it("fadeblack")]);
        m.fade_in_s = 1.0;
        m.fade_out_s = 2.0;
        m.music_fade_in_s = 2.0;
        m.music_fade_out_s = 3.0;
        m.scoreboards = vec![d.join("s.webm").display().to_string()];
        m.scoreboard_s = 4.0;
        m.music_offset_s = 1.5;
        m.texts = vec![TextLayer { text: "XANTARES - Mirage".into(), start_s: 0.5, dur_s: 3.0, x: 0.5, y: 0.8, size: 0.07, color: "#ffd400".into(), image: None, fade_in_s: None, fade_out_s: None }];
        let mut items = m.items.clone();
        items.push(MontageItem { clip_id: "img".into(), in_s: 0.0, out_s: 2.0, speed: 1.0, transition: "fade".into(), transition_s: 0.4, kill_slowmo: false, kill_times: vec![], tail_slow_s: 0.0 });
        m.items = items;
        let inputs = [
            Input { path: d.join("a.mp4"), has_audio: true, image: false },
            Input { path: d.join("b.mp4"), has_audio: true, image: false },
            Input { path: d.join("s.png"), has_audio: false, image: true },
        ];
        for a in ffmpeg_args(&m, &inputs, Some(&d.join("m.wav")), None, &d.join("out.mp4")) {
            println!("ARG\t{a}");
        }
    }
}

#[cfg(test)]
mod tests_support {
    use super::*;
    pub fn montage(items: Vec<MontageItem>) -> Montage {
        Montage {
            title: "t".into(), items, music: None, music_start_s: 0.0, music_end_s: None, music_fade_in_s: 0.0, music_fade_out_s: 0.0,
            temperature: 0.0, saturation: 1.0, contrast: 1.0, brightness: 0.0, music_volume: 0.8, game_volume: 1.0, look: "none".into(),
            letterbox: false, letterbox_mode: String::new(), fade_in_s: 0.0, fade_out_s: 0.0, intro_text: String::new(), width: 1280, height: 720, fps: 60, slowmo_speed: 0.5, scoreboards: vec![], scoreboard_s: 5.0, music_offset_s: 0.0, texts: vec![], media: vec![],
        }
    }
}

#[cfg(test)]
mod batch_check {
    use super::*;

    /// `MONTAGE_DIR=<dir with c.mp4, b.webm> FFMPEG=<ffmpeg.exe> cargo test -- --ignored batched`
    #[test]
    #[ignore]
    fn batched_render_matches_timeline() {
        let dir = PathBuf::from(std::env::var("MONTAGE_DIR").unwrap());
        let ff = PathBuf::from(std::env::var("FFMPEG").unwrap());
        let it = |tr: &str| MontageItem { clip_id: "c".into(), in_s: 1.0, out_s: 9.0, speed: 1.0, transition: tr.into(), transition_s: 0.5, kill_slowmo: true, kill_times: vec![5.0], tail_slow_s: 0.0 };
        let items: Vec<MontageItem> = (0..14).map(|i| it(["cut", "fade", "fadeblack", "zoomin"][i % 4])).collect();
        let mut m = tests_support::montage(items);
        m.items.last_mut().unwrap().tail_slow_s = 1.0;
        m.fade_in_s = 1.0;
        m.fade_out_s = 2.0;
        m.letterbox = true;
        m.scoreboards = vec![dir.join("b.webm").display().to_string()];
        m.texts = vec![TextLayer { text: String::new(), start_s: 3.0, dur_s: 4.0, x: 0.8, y: 0.2, size: 0.2, color: "#ffffff".into(), image: Some(dir.join("logo.png").display().to_string()), fade_in_s: Some(1.0), fade_out_s: Some(1.0) }];
        validate(&m).unwrap();
        let inputs: Vec<Input> = m.items.iter().map(|_| Input { path: dir.join("c.mp4"), has_audio: true, image: false }).collect();
        let out = dir.join("batched.mp4");
        render_montage(&ff, &m, &inputs, None, None, &out, &|_| {}).unwrap();
        let p = crate::media::probe(&ff, &out).unwrap();
        let (_, total) = timeline(&m);
        println!("probe {:.3} timeline {:.3}", p.duration_s, total);
        assert!((p.duration_s - total).abs() < 0.3);
    }
}

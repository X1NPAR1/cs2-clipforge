//! FFmpeg encode/mux, ffprobe validation and thumbnails. Subprocesses use argument
//! vectors only (no shell strings).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::settings::{Codec, Encoder, RenderSettings};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn cmd(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub fn ffprobe_path(ffmpeg: &Path) -> PathBuf {
    ffmpeg.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" })
}

/// Detects which hardware encoders this FFmpeg build exposes *and* can open.
pub fn pick_encoder(ffmpeg: &Path, r: &RenderSettings) -> String {
    let base = match r.codec {
        Codec::H264 => "h264",
        Codec::H265 => "hevc",
    };
    let soft = match r.codec {
        Codec::H264 => "libx264",
        Codec::H265 => "libx265",
    };
    let candidates: Vec<String> = match r.encoder {
        Encoder::Software => vec![],
        Encoder::Nvenc => vec![format!("{base}_nvenc")],
        Encoder::Amf => vec![format!("{base}_amf")],
        Encoder::Qsv => vec![format!("{base}_qsv")],
        Encoder::Auto => ["nvenc", "amf", "qsv"].iter().map(|s| format!("{base}_{s}")).collect(),
    };
    for enc in candidates {
        // A 1-frame test encode proves the GPU/driver actually works, not just that FFmpeg was built with it.
        let ok = cmd(ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "color=black:s=256x256:d=0.1", "-frames:v", "1", "-c:v", &enc, "-f", "null", "-"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            return enc;
        }
    }
    soft.to_string()
}

fn quality_args(enc: &str, crf: u32) -> Vec<String> {
    let q = crf.to_string();
    if enc.ends_with("_nvenc") {
        vec!["-preset", "p5", "-rc", "vbr", "-cq", &q, "-b:v", "0"].into_iter().map(String::from).collect()
    } else if enc.ends_with("_amf") {
        vec!["-quality", "quality", "-rc", "cqp", "-qp_i", &q, "-qp_p", &q].into_iter().map(String::from).collect()
    } else if enc.ends_with("_qsv") {
        vec!["-global_quality", &q].into_iter().map(String::from).collect()
    } else {
        vec!["-preset", "medium", "-crf", &q].into_iter().map(String::from).collect()
    }
}

/// Muxes HLAE's take (video.mp4 + optional audio.wav) into the final file with the chosen codec.
pub fn finalize(ffmpeg: &Path, take: &Path, out: &Path, r: &RenderSettings, encoder: &str) -> Result<(), String> {
    finalize_with_hud(ffmpeg, take, out, r, encoder, None)
}

/// Draws the fixed crosshair (CS2 ignores crosshair settings in demo playback, so the game's
/// own is turned off and this one is drawn at the centre). Empty when the POV's own is kept.
fn crosshair_filter(r: &RenderSettings) -> String {
    let Some(code) = r.crosshair() else { return String::new() };
    let (cr, cg, cb) = crate::settings::crosshair_rgb(&code).unwrap_or((0, 255, 0));
    let s = r.height as f32 / 1080.0;
    let px = |v: f32| ((v * s).round() as i32).max(1);
    let (len, th, gap) = (px(9.0), px(2.0), px(4.0));
    let o = px(1.0);
    let mut f = String::new();
    let mut bx = |x: String, y: String, w: i32, h: i32, c: &str| f.push_str(&format!(",drawbox=x={x}:y={y}:w={w}:h={h}:color={c}:t=fill"));
    let col = format!("0x{cr:02x}{cg:02x}{cb:02x}");
    for pass in 0..2 {
        let (e, c) = if pass == 0 { (o, "black@0.8") } else { (0, col.as_str()) };
        // Left, right, top, bottom arms.
        bx(format!("iw/2-{}", gap + len + e), format!("ih/2-{}", th / 2 + e), len + 2 * e, th + 2 * e, c);
        bx(format!("iw/2+{}", gap - e), format!("ih/2-{}", th / 2 + e), len + 2 * e, th + 2 * e, c);
        bx(format!("iw/2-{}", th / 2 + e), format!("ih/2-{}", gap + len + e), th + 2 * e, len + 2 * e, c);
        bx(format!("iw/2-{}", th / 2 + e), format!("ih/2+{}", gap - e), th + 2 * e, len + 2 * e, c);
    }
    f
}

/// Like [`finalize`], with an optional 1920×1080 RGBA frame stream (30 fps) overlaid on top.
pub fn finalize_with_hud(ffmpeg: &Path, take: &Path, out: &Path, r: &RenderSettings, encoder: &str, hud: Option<(&mut dyn Iterator<Item = Vec<u8>>, u32, u32)>) -> Result<(), String> {
    let video = take.join("video.mp4");
    let audio = take.join("audio.wav");
    if !video.is_file() {
        return Err("CS2 produced no video for this clip".into());
    }
    let mut args: Vec<String> = vec!["-v".into(), "error".into(), "-y".into(), "-i".into(), video.display().to_string()];
    let with_audio = r.audio && audio.is_file();
    if with_audio {
        args.extend(["-i".into(), audio.display().to_string()]);
    }
    let hud_input = if with_audio { 2 } else { 1 };
    if hud.is_some() {
        args.extend(
            ["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", hud.as_ref().map_or(crate::hud::W, |h| h.1), hud.as_ref().map_or(crate::hud::H, |h| h.2)), "-r", &crate::hud::FPS.to_string(), "-i", "-"]
                .map(String::from),
        );
        args.extend([
            "-filter_complex".into(),
            format!("[0:v]scale={w}:{h}:flags=lanczos,setsar=1[b];[{hud_input}:v]scale={w}:{h},format=rgba[o];[b][o]overlay=0:0:eof_action=pass:format=auto{xh}[v]", w = r.width, h = r.height, xh = crosshair_filter(r)),
            "-map".into(),
            "[v]".into(),
        ]);
    } else {
        args.extend(["-map".into(), "0:v:0".into()]);
    }
    if with_audio {
        args.extend(["-map".into(), "1:a:0".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(), "-shortest".into()]);
    }
    // Exact output size (captures below 720p are downscaled here).
    if hud.is_none() {
        args.extend(["-vf".into(), format!("scale={}:{}:flags=lanczos,setsar=1{}", r.width, r.height, crosshair_filter(r))]);
    }
    args.extend(["-c:v".into(), encoder.into()]);
    args.extend(quality_args(encoder, r.crf));
    args.extend(["-pix_fmt".into(), "yuv420p".into(), "-r".into(), r.fps.to_string(), "-movflags".into(), "+faststart".into()]);
    if encoder.contains("hevc") || encoder == "libx265" {
        args.extend(["-tag:v".into(), "hvc1".into()]);
    }
    args.push(out.display().to_string());
    let Some((frames, _, _)) = hud else {
        let o = cmd(ffmpeg).args(&args).output().map_err(|e| format!("could not run FFmpeg: {e}"))?;
        if !o.status.success() {
            return Err(format!("FFmpeg failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("unknown error")));
        }
        return Ok(());
    };
    use std::io::Write;
    let mut child = cmd(ffmpeg)
        .args(&args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run FFmpeg: {e}"))?;
    let mut stderr = child.stderr.take();
    let log = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr.as_mut() {
            let _ = std::io::Read::read_to_string(e, &mut s);
        }
        s
    });
    if let Some(mut stdin) = child.stdin.take() {
        for f in frames {
            if stdin.write_all(&f).is_err() {
                break;
            }
        }
    }
    let status = child.wait().map_err(|e| format!("FFmpeg failed: {e}"))?;
    let err = log.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("FFmpeg failed: {}", err.lines().last().unwrap_or("unknown error")));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub duration_s: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub vcodec: String,
    pub has_audio: bool,
}

pub fn probe(ffmpeg: &Path, file: &Path) -> Result<Probe, String> {
    let o = cmd(&ffprobe_path(ffmpeg))
        .args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,codec_name,width,height,r_frame_rate", "-of", "json"])
        .arg(file)
        .output()
        .map_err(|e| format!("could not run ffprobe: {e}"))?;
    if !o.status.success() {
        return Err("ffprobe could not read the file".into());
    }
    parse_probe(&String::from_utf8_lossy(&o.stdout))
}

pub fn parse_probe(json: &str) -> Result<Probe, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams.iter().find(|s| s["codec_type"] == "video").ok_or("no video stream")?;
    let fps = video["r_frame_rate"]
        .as_str()
        .and_then(|r| r.split_once('/'))
        .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
        .unwrap_or(0.0);
    Ok(Probe {
        duration_s: v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0),
        width: video["width"].as_u64().unwrap_or(0) as u32,
        height: video["height"].as_u64().unwrap_or(0) as u32,
        fps,
        vcodec: video["codec_name"].as_str().unwrap_or_default().to_string(),
        has_audio: streams.iter().any(|s| s["codec_type"] == "audio"),
    })
}

/// Validation rules from the brief (§5.4). Returns problems; empty = valid.
pub fn validate(p: &Probe, planned_s: f64, r: &RenderSettings, black_ratio: f64) -> Vec<String> {
    let mut e = vec![];
    let tolerance = (1.0 / r.fps as f64).max(0.05) + 0.02;
    if (p.duration_s - planned_s).abs() > tolerance {
        e.push(format!("duration {:.3}s differs from plan {:.3}s", p.duration_s, planned_s));
    }
    if (p.width, p.height) != (r.width, r.height) {
        e.push(format!("resolution {}×{} differs from {}×{}", p.width, p.height, r.width, r.height));
    }
    if (p.fps - r.fps as f64).abs() > 0.5 {
        e.push(format!("frame rate {:.2} differs from {}", p.fps, r.fps));
    }
    let want = match r.codec {
        Codec::H264 => "h264",
        Codec::H265 => "hevc",
    };
    if p.vcodec != want {
        e.push(format!("codec {} differs from {want}", p.vcodec));
    }
    if r.audio && !p.has_audio {
        e.push("audio track missing".into());
    }
    if black_ratio > 0.5 {
        e.push(format!("{:.0}% of the clip is black", black_ratio * 100.0));
    }
    e
}

/// Fraction of the clip detected as black (blackdetect, d=0.1).
pub fn black_ratio(ffmpeg: &Path, file: &Path, duration: f64) -> f64 {
    let o = cmd(ffmpeg).args(["-v", "info", "-i"]).arg(file).args(["-vf", "blackdetect=d=0.1:pix_th=0.05", "-an", "-f", "null", "-"]).output();
    let Ok(o) = o else { return 0.0 };
    let log = String::from_utf8_lossy(&o.stderr);
    let black: f64 = log
        .lines()
        .filter_map(|l| l.split("black_duration:").nth(1))
        .filter_map(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .sum();
    if duration > 0.0 {
        black / duration
    } else {
        0.0
    }
}

pub fn thumbnail(ffmpeg: &Path, file: &Path, at_s: f64, out: &Path) -> bool {
    cmd(ffmpeg)
        .args(["-v", "error", "-y", "-ss", &format!("{at_s:.2}"), "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "4"])
        .arg(out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn trim(ffmpeg: &Path, src: &Path, start: f64, end: f64, out: &Path) -> Result<(), String> {
    let o = cmd(ffmpeg)
        .args(["-v", "error", "-y", "-ss", &format!("{start:.3}"), "-to", &format!("{end:.3}"), "-i"])
        .arg(src)
        .args(["-c:v", "libx264", "-preset", "medium", "-crf", "16", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"])
        .arg(out)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("trim failed").to_string())
    }
}

/// Joins clips (same codec/resolution, produced by `finalize`) without re-encoding.
pub fn concat(ffmpeg: &Path, parts: &[PathBuf], out: &Path) -> Result<(), String> {
    let list = out.with_extension("txt");
    let body: String = parts.iter().map(|p| format!("file '{}'\n", p.display().to_string().replace('\\', "/").replace('\'', "'\\''"))).collect();
    std::fs::write(&list, body).map_err(|e| e.to_string())?;
    let o = cmd(ffmpeg).args(["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-c", "copy", "-movflags", "+faststart"]).arg(out).output().map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&list);
    let o = o?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("concat failed").to_string())
    }
}

/// Slow motion around kills: from `PRE` s before each kill until `POST` s after it.
pub const SLOWMO_PRE_S: f64 = 2.0;
pub const SLOWMO_POST_S: f64 = 1.0;

/// Splits `[start, end)` into `(from, to, speed)` pieces: `slow` inside the kill windows
/// (overlapping windows merge), 1.0 elsewhere. Kill times are in source seconds.
pub fn speed_segments(start: f64, end: f64, kills: &[f64], slow: f64) -> Vec<(f64, f64, f64)> {
    let mut wins: Vec<(f64, f64)> = kills
        .iter()
        .map(|k| ((k - SLOWMO_PRE_S).max(start), (k + SLOWMO_POST_S).min(end)))
        .filter(|(a, b)| b - a > 0.05)
        .collect();
    wins.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = vec![];
    for w in wins {
        match merged.last_mut() {
            Some(l) if w.0 <= l.1 => l.1 = l.1.max(w.1),
            _ => merged.push(w),
        }
    }
    let mut out = vec![];
    let mut t = start;
    for (a, b) in merged {
        if a - t > 0.05 {
            out.push((t, a, 1.0));
        }
        out.push((a.max(t), b, slow));
        t = b;
    }
    if end - t > 0.05 || out.is_empty() {
        out.push((t, end, 1.0));
    }
    out
}

/// Output length of the pieces.
pub fn segments_len(segs: &[(f64, f64, f64)]) -> f64 {
    segs.iter().map(|(a, b, s)| (b - a) / s).sum()
}

/// Maps a source time to its time in the speed-ramped output.
pub fn remap_time(segs: &[(f64, f64, f64)], t: f64) -> f64 {
    let mut acc = 0.0;
    for (a, b, s) in segs {
        if t <= *b {
            return acc + (t - a).max(0.0) / s;
        }
        acc += (b - a) / s;
    }
    acc
}

/// atempo accepts 0.5–2.0 per instance; chained for slower speeds.
pub fn atempo(speed: f64) -> String {
    let mut s = speed;
    let mut parts = vec![];
    while s < 0.5 {
        parts.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    parts.push(format!("atempo={s:.4}"));
    parts.join(",")
}

/// Filter graph pieces that speed-ramp input `idx` (video + optional audio) into `[vout]`/`[aout]`
/// labels. `base` multiplies every piece's speed (the clip's own speed in the montage).
pub fn ramp_graph(idx: usize, segs: &[(f64, f64, f64)], base: f64, has_audio: bool, vpost: &str, vout: &str, aout: &str) -> Vec<String> {
    let n = segs.len();
    let mut g = vec![];
    let vl: String = (0..n).map(|j| format!("[r{idx}v{j}]")).collect();
    g.push(format!("[{idx}:v]split={n}{vl}"));
    if has_audio {
        let al: String = (0..n).map(|j| format!("[r{idx}a{j}]")).collect();
        g.push(format!("[{idx}:a]asplit={n}{al}"));
    }
    let mut cat = String::new();
    for (j, (a, b, s)) in segs.iter().enumerate() {
        let sp = s * base;
        g.push(format!("[r{idx}v{j}]trim=start={a:.3}:end={b:.3},setpts=(PTS-STARTPTS)/{sp:.4}{vpost}[q{idx}v{j}]"));
        if has_audio {
            g.push(format!(
                "[r{idx}a{j}]atrim=start={a:.3}:end={b:.3},asetpts=PTS-STARTPTS,{},aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[q{idx}a{j}]",
                atempo(sp)
            ));
        } else {
            g.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={:.3},aformat=sample_fmts=fltp:channel_layouts=stereo[q{idx}a{j}]", (b - a) / sp));
        }
        cat.push_str(&format!("[q{idx}v{j}][q{idx}a{j}]"));
    }
    g.push(format!("{cat}concat=n={n}:v=1:a=1[{vout}][{aout}]"));
    g
}

/// Re-encodes a finished clip with slow motion around its kills (same encoder and size).
pub fn apply_slowmo(ffmpeg: &Path, src: &Path, segs: &[(f64, f64, f64)], has_audio: bool, r: &RenderSettings, encoder: &str) -> Result<(), String> {
    let tmp = src.with_extension("slowmo.mp4");
    let g = ramp_graph(0, segs, 1.0, has_audio, "", "vout", "aout");
    let mut args: Vec<String> = vec!["-v".into(), "error".into(), "-y".into(), "-i".into(), src.display().to_string(), "-filter_complex".into(), g.join(";")];
    args.extend(["-map".into(), "[vout]".into()]);
    if has_audio {
        args.extend(["-map".into(), "[aout]".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
    }
    args.extend(["-c:v".into(), encoder.into()]);
    args.extend(quality_args(encoder, r.crf));
    args.extend(["-pix_fmt".into(), "yuv420p".into(), "-r".into(), r.fps.to_string(), "-movflags".into(), "+faststart".into()]);
    if encoder.contains("hevc") || encoder == "libx265" {
        args.extend(["-tag:v".into(), "hvc1".into()]);
    }
    args.push(tmp.display().to_string());
    let o = cmd(ffmpeg).args(&args).output().map_err(|e| format!("could not run FFmpeg: {e}"))?;
    if !o.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("slow motion failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("unknown error")));
    }
    std::fs::rename(&tmp, src).map_err(|e| e.to_string())
}

#[cfg(test)]
mod slowmo_tests {
    use super::*;

    #[test]
    fn windows_merge_clip_and_remap() {
        // Kills at 5 s and 6.5 s: windows 3–6 and 4.5–7.5 merge into 3–7.5.
        let s = speed_segments(0.0, 12.0, &[5.0, 6.5], 0.5);
        assert_eq!(s, vec![(0.0, 3.0, 1.0), (3.0, 7.5, 0.5), (7.5, 12.0, 1.0)]);
        assert!((segments_len(&s) - (3.0 + 9.0 + 4.5)).abs() < 1e-9);
        assert!((remap_time(&s, 5.0) - 7.0).abs() < 1e-9);
        // Window clipped by the trim range; no kills → one normal piece.
        assert_eq!(speed_segments(4.0, 10.0, &[5.0], 0.25), vec![(4.0, 6.0, 0.25), (6.0, 10.0, 1.0)]);
        assert_eq!(speed_segments(0.0, 3.0, &[], 0.5), vec![(0.0, 3.0, 1.0)]);
        let g = ramp_graph(1, &s, 1.0, true, "", "v", "a").join(";");
        assert!(g.contains("[1:v]split=3") && g.contains("concat=n=3:v=1:a=1[v][a]") && g.contains("setpts=(PTS-STARTPTS)/0.5000"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppSettings;

    #[test]
    fn parses_probe_and_validates() {
        let j = r#"{"streams":[{"codec_name":"h264","codec_type":"video","width":1920,"height":1080,"r_frame_rate":"60/1"},{"codec_name":"aac","codec_type":"audio"}],"format":{"duration":"15.533333"}}"#;
        let p = parse_probe(j).unwrap();
        assert_eq!((p.width, p.height, p.fps as u32, p.has_audio), (1920, 1080, 60, true));
        let r = AppSettings::defaults("x").render;
        assert!(validate(&p, 15.516, &r, 0.0).is_empty());
        assert_eq!(validate(&p, 14.0, &r, 0.0).len(), 1);
        assert_eq!(validate(&p, 15.516, &r, 0.9).len(), 1);
        let mut r2 = r.clone();
        r2.codec = Codec::H265;
        r2.width = 1280;
        assert_eq!(validate(&p, 15.516, &r2, 0.0).len(), 2);
    }
}

#[cfg(test)]
mod xh_tests {
    #[test]
    fn crosshair_filter_default() {
        let r = crate::settings::AppSettings::defaults("x").render;
        println!("XH{}", super::crosshair_filter(&r));
        assert_eq!(crate::settings::crosshair_rgb(crate::settings::DEFAULT_CROSSHAIR), Some((0, 255, 0)));
    }
}

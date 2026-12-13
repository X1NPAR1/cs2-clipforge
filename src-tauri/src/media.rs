//! FFmpeg encode/mux, ffprobe validation and thumbnails. Subprocesses use argument
//! vectors only (no shell strings).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::settings::{Codec, Encoder, RenderSettings};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn cmd(exe: &Path) -> Command {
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
    args.extend(["-map".into(), "0:v:0".into()]);
    if with_audio {
        args.extend(["-map".into(), "1:a:0".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(), "-shortest".into()]);
    }
    // Exact output size (captures below 720p are downscaled here).
    args.extend(["-vf".into(), format!("scale={}:{}:flags=lanczos,setsar=1", r.width, r.height)]);
    args.extend(["-c:v".into(), encoder.into()]);
    args.extend(quality_args(encoder, r.crf));
    args.extend(["-pix_fmt".into(), "yuv420p".into(), "-r".into(), r.fps.to_string(), "-movflags".into(), "+faststart".into()]);
    if encoder.contains("hevc") || encoder == "libx265" {
        args.extend(["-tag:v".into(), "hvc1".into()]);
    }
    args.push(out.display().to_string());
    let o = cmd(ffmpeg).args(&args).output().map_err(|e| format!("could not run FFmpeg: {e}"))?;
    if !o.status.success() {
        return Err(format!("FFmpeg failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("unknown error")));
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

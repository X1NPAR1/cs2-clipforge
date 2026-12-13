//! Beat / hit detection for music-synced cuts.
//!
//! FFmpeg decodes the song to mono 11 025 Hz floats; we build an onset envelope from the
//! positive change in energy of a low band (kicks, drops) plus the full band (snares, hits)
//! and pick local peaks above an adaptive threshold. Good enough for frag-movie cutting.

use std::path::Path;

const SR: f64 = 11_025.0;
const HOP: usize = 256;
const WIN: usize = 1024;

pub fn analyze(ffmpeg: &Path, song: &Path) -> Result<Vec<(f64, f64)>, String> {
    if !song.is_file() {
        return Err("The music file could not be found.".into());
    }
    let o = crate::media::cmd(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(song)
        .args(["-vn", "-ac", "1", "-ar", "11025", "-t", "900", "-f", "f32le", "-"])
        .output()
        .map_err(|e| format!("could not run FFmpeg: {e}"))?;
    if !o.status.success() {
        return Err("FFmpeg could not decode the music.".into());
    }
    let pcm: Vec<f32> = o.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(onsets(&pcm))
}

/// Onset times (s) and strengths (0…1) from mono samples at `SR`.
pub fn onsets(pcm: &[f32]) -> Vec<(f64, f64)> {
    if pcm.len() < WIN * 4 {
        return vec![];
    }
    // One-pole low-pass (~150 Hz) for the kick band.
    let a = (-2.0 * std::f64::consts::PI * 150.0 / SR).exp();
    let mut lp = Vec::with_capacity(pcm.len());
    let mut y = 0.0f64;
    for &x in pcm {
        y = (1.0 - a) * x as f64 + a * y;
        lp.push(y);
    }
    let frames = (pcm.len() - WIN) / HOP;
    let (mut low, mut full) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    for f in 0..frames {
        let r = f * HOP..f * HOP + WIN;
        low.push((lp[r.clone()].iter().map(|v| v * v).sum::<f64>() / WIN as f64).sqrt().ln_1p() * 1.0);
        full.push((pcm[r].iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / WIN as f64).sqrt().ln_1p());
    }
    let flux = |e: &[f64]| -> Vec<f64> { (0..e.len()).map(|i| if i == 0 { 0.0 } else { (e[i] - e[i - 1]).max(0.0) }).collect() };
    let (fl, ff) = (flux(&low), flux(&full));
    let norm = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max).max(1e-9);
    let (nl, nf) = (norm(&fl), norm(&ff));
    let env: Vec<f64> = fl.iter().zip(&ff).map(|(l, f)| 0.65 * l / nl + 0.35 * f / nf).collect();

    // Adaptive threshold: local mean + 1.5 σ over ±0.75 s; peaks ≥ 0.2 s apart.
    let half = (0.75 * SR / HOP as f64) as usize;
    let gap = (0.2 * SR / HOP as f64) as usize;
    let mut out: Vec<(usize, f64)> = vec![];
    for i in 1..env.len().saturating_sub(1) {
        if env[i] < env[i - 1] || env[i] < env[i + 1] {
            continue;
        }
        let w = &env[i.saturating_sub(half)..(i + half).min(env.len())];
        let mean = w.iter().sum::<f64>() / w.len() as f64;
        let sd = (w.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / w.len() as f64).sqrt();
        if env[i] <= mean + 1.5 * sd || env[i] < 0.05 {
            continue;
        }
        match out.last_mut() {
            Some(l) if i - l.0 < gap => {
                if env[i] > l.1 {
                    *l = (i, env[i]);
                }
            }
            _ => out.push((i, env[i])),
        }
    }
    let top = out.iter().map(|p| p.1).fold(0.0, f64::max).max(1e-9);
    out.into_iter().map(|(i, e)| ((i * HOP + WIN / 2) as f64 / SR, (e / top).min(1.0))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_kicks_of_a_click_track() {
        // 120 BPM: a decaying 60 Hz thump every 0.5 s over light noise.
        let n = (SR * 6.0) as usize;
        let mut pcm = vec![0f32; n];
        let mut seed = 1u32;
        for (i, s) in pcm.iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let noise = ((seed >> 16) as f32 / 65_536.0 - 0.5) * 0.02;
            let t = i as f64 / SR;
            let since = t % 0.5;
            *s = noise + ((2.0 * std::f64::consts::PI * 60.0 * t).sin() * (-since * 25.0).exp() * 0.8) as f32;
        }
        let b = onsets(&pcm);
        let strong: Vec<f64> = b.iter().filter(|x| x.1 > 0.4).map(|x| x.0).collect();
        assert!(strong.len() >= 9, "{strong:?}");
        for t in &strong {
            let d = (t / 0.5).round() * 0.5 - t;
            assert!(d.abs() < 0.08, "beat {t} is off the grid");
        }
    }
}

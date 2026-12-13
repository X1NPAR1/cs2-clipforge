//! Downloads HLAE and FFmpeg from their official GitHub releases into the app's tools folder.

use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};

#[derive(Clone, Serialize)]
pub struct ToolProgress {
    pub tool: String,
    pub received: u64,
    pub total: u64,
}

struct Source {
    name: &'static str,
    repo: &'static str,
    asset: fn(&str) -> bool,
    folder: &'static str,
}

const SOURCES: [Source; 2] = [
    Source { name: "HLAE", repo: "advancedfx/advancedfx", asset: |n| n.starts_with("hlae_") && n.ends_with(".zip"), folder: "hlae" },
    Source { name: "FFmpeg", repo: "BtbN/FFmpeg-Builds", asset: |n| n == "ffmpeg-master-latest-win64-gpl.zip", folder: "ffmpeg" },
];

const MAX_ZIP: u64 = 600 * 1024 * 1024;

fn client() -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| AppError::user(format!("Network error: {e}")))
}

pub fn install(app: &AppHandle, tools_dir: &Path, which: &[&str]) -> AppResult<()> {
    let http = client()?;
    std::fs::create_dir_all(tools_dir)?;
    for src in SOURCES.iter().filter(|s| which.contains(&s.folder)) {
        let api = format!("https://api.github.com/repos/{}/releases/latest", src.repo);
        let rel: serde_json::Value = http
            .get(&api)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json())
            .map_err(|e| AppError::user(format!("Could not reach GitHub for {}: {e}", src.name)))?;
        let asset = rel["assets"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(src.asset)))
            .ok_or_else(|| AppError::user(format!("No Windows download found in the latest {} release.", src.name)))?;
        let url = asset["browser_download_url"].as_str().unwrap_or_default();
        if !url.starts_with("https://github.com/") {
            return Err(AppError::user("Unexpected download location."));
        }
        let total = asset["size"].as_u64().unwrap_or(0);
        if total > MAX_ZIP {
            return Err(AppError::user(format!("{} download is unexpectedly large.", src.name)));
        }
        let zip_path = tools_dir.join(format!("{}.zip.part", src.folder));
        {
            let mut resp = http.get(url).send().and_then(|r| r.error_for_status()).map_err(|e| AppError::user(format!("Download failed: {e}")))?;
            let mut f = std::fs::File::create(&zip_path)?;
            let mut buf = vec![0u8; 1 << 16];
            let mut got = 0u64;
            loop {
                let n = resp.read(&mut buf).map_err(|e| AppError::user(format!("Download interrupted: {e}")))?;
                if n == 0 {
                    break;
                }
                got += n as u64;
                if got > MAX_ZIP {
                    return Err(AppError::user("Download exceeded the size limit."));
                }
                f.write_all(&buf[..n])?;
                let _ = app.emit("tool-progress", ToolProgress { tool: src.name.into(), received: got, total });
            }
        }
        let dest = tools_dir.join(src.folder);
        let _ = std::fs::remove_dir_all(&dest);
        extract(&zip_path, &dest, src.folder == "ffmpeg")?;
        let _ = std::fs::remove_file(&zip_path);
    }
    Ok(())
}

/// Extracts with zip-slip protection. FFmpeg zips contain one top-level folder that is stripped.
fn extract(zip_path: &Path, dest: &Path, strip_top: bool) -> AppResult<()> {
    let f = std::fs::File::open(zip_path)?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| AppError::user(format!("Corrupt download: {e}")))?;
    let mut written: u64 = 0;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| AppError::user(format!("Corrupt download: {e}")))?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let rel: PathBuf = if strip_top { rel.components().skip(1).collect() } else { rel };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        written += entry.size();
        if written > 3 * MAX_ZIP {
            return Err(AppError::user("Archive expands beyond the size limit."));
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut o = std::fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut o)?;
    }
    Ok(())
}

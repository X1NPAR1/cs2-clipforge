//! Map preview images, read at runtime from the user's own CS2 install.
//!
//! No Valve artwork ships with ClipForge. CS2 keeps loading-screen shots in its VPK archives as
//! `panorama/images/map_icons/screenshots/1080p/<map>_png.vtex_c`; those textures embed a plain
//! PNG, so we read the directory, slice the PNG out and cache a small JPEG in app data.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const DIR_ARCHIVE: u16 = 0x7fff;

struct Entry {
    archive: u16,
    offset: u32,
    length: u32,
    preload: Vec<u8>,
}

fn cstr(r: &mut impl Read) -> std::io::Result<String> {
    let mut out = vec![];
    let mut b = [0u8; 1];
    loop {
        r.read_exact(&mut b)?;
        if b[0] == 0 {
            return Ok(String::from_utf8_lossy(&out).into_owned());
        }
        out.push(b[0]);
    }
}

fn u16le(r: &mut impl Read) -> std::io::Result<u16> {
    let mut b = [0; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn u32le(r: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

/// Finds one file in a VPK v2 directory; returns the entry plus the offset where the tree ends.
fn find(dir_vpk: &Path, want_path: &str, want_name: &str, want_ext: &str) -> std::io::Result<Option<(Entry, u64)>> {
    let mut r = BufReader::new(File::open(dir_vpk)?);
    let (sig, version, tree) = (u32le(&mut r)?, u32le(&mut r)?, u32le(&mut r)?);
    if sig != 0x55aa_1234 || version != 2 {
        return Ok(None);
    }
    r.seek(SeekFrom::Current(16))?;
    let tree_end = 28 + tree as u64;
    let mut found = None;
    loop {
        let ext = cstr(&mut r)?;
        if ext.is_empty() {
            break;
        }
        loop {
            let path = cstr(&mut r)?;
            if path.is_empty() {
                break;
            }
            loop {
                let name = cstr(&mut r)?;
                if name.is_empty() {
                    break;
                }
                let _crc = u32le(&mut r)?;
                let preload_len = u16le(&mut r)?;
                let archive = u16le(&mut r)?;
                let offset = u32le(&mut r)?;
                let length = u32le(&mut r)?;
                let _term = u16le(&mut r)?;
                let mut preload = vec![0; preload_len as usize];
                r.read_exact(&mut preload)?;
                if found.is_none() && ext == want_ext && path == want_path && name == want_name {
                    found = Some(Entry { archive, offset, length, preload });
                }
            }
        }
    }
    Ok(found.map(|e| (e, tree_end)))
}

fn read_entry(csgo: &Path, e: &Entry, tree_end: u64) -> std::io::Result<Vec<u8>> {
    let (file, base) = if e.archive == DIR_ARCHIVE { (csgo.join("pak01_dir.vpk"), tree_end) } else { (csgo.join(format!("pak01_{:03}.vpk", e.archive)), 0) };
    let mut f = File::open(file)?;
    f.seek(SeekFrom::Start(base + e.offset as u64))?;
    let mut data = e.preload.clone();
    let start = data.len();
    data.resize(start + e.length as usize, 0);
    f.read_exact(&mut data[start..])?;
    Ok(data)
}

/// Slices the embedded PNG (signature … IEND chunk) out of a `vtex_c` blob.
pub fn embedded_png(blob: &[u8]) -> Option<&[u8]> {
    let start = blob.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n")?;
    let iend = blob[start..].windows(4).position(|w| w == b"IEND")?;
    Some(&blob[start..start + iend + 8])
}

fn safe_map(map: &str) -> bool {
    !map.is_empty() && map.len() < 64 && map.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Returns a cached preview for `map` (e.g. `de_mirage`), extracting it on first use.
/// `None` when CS2 is not installed or the map has no screenshot; the UI then shows its fallback tile.
pub fn preview(cache_dir: &Path, cs2_dir: &Path, ffmpeg: Option<&Path>, map: &str) -> Option<PathBuf> {
    if !safe_map(map) {
        return None;
    }
    std::fs::create_dir_all(cache_dir).ok()?;
    for ext in ["jpg", "png"] {
        let p = cache_dir.join(format!("{map}.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    let csgo = cs2_dir.join("game/csgo");
    let (entry, tree_end) = find(&csgo.join("pak01_dir.vpk"), "panorama/images/map_icons/screenshots/1080p", &format!("{map}_png"), "vtex_c").ok()??;
    let blob = read_entry(&csgo, &entry, tree_end).ok()?;
    let png = embedded_png(&blob)?;
    let png_path = cache_dir.join(format!("{map}.png"));
    std::fs::write(&png_path, png).ok()?;
    // Shrink the 1080p shot to a tile-sized JPEG when FFmpeg is available.
    if let Some(ff) = ffmpeg {
        let jpg = cache_dir.join(format!("{map}.jpg"));
        let mut cmd = std::process::Command::new(ff);
        cmd.args(["-y", "-loglevel", "error", "-i"]).arg(&png_path).args(["-vf", "scale=640:-2", "-q:v", "4"]).arg(&jpg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if cmd.status().map(|s| s.success()).unwrap_or(false) && jpg.is_file() {
            let _ = std::fs::remove_file(&png_path);
            return Some(jpg);
        }
    }
    Some(png_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_png_and_rejects_bad_names() {
        let mut blob = b"VTEXjunk".to_vec();
        blob.extend_from_slice(b"\x89PNG\r\n\x1a\nDATA....IEND\xae\x42\x60\x82trailing");
        let png = embedded_png(&blob).unwrap();
        assert!(png.starts_with(b"\x89PNG") && png.ends_with(b"\xae\x42\x60\x82"));
        assert!(embedded_png(b"no image").is_none());
        assert!(safe_map("de_dust2") && !safe_map("../x") && !safe_map(""));
    }
}

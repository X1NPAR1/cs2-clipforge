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

/// Radar overview of a map from the user's CS2 install: PNG bytes plus world→radar mapping.
#[derive(Debug, Clone)]
pub struct Radar {
    /// RGBA8, `size`×`size`.
    pub rgba: Vec<u8>,
    pub size: u32,
    pub pos_x: f32,
    pub pos_y: f32,
    pub scale: f32,
    /// Lower-level radar (Nuke, Vertigo) and the Z below which a player is on it.
    pub lower: Option<(Vec<u8>, f32)>,
}

/// LZ4 block decoder that stops once `want` bytes are produced (Valve's mip data has
/// trailing bytes past the image, which a strict decoder rejects).
fn lz4_until(src: &[u8], want: usize) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(want);
    let mut i = 0;
    while out.len() < want && i < src.len() {
        let token = src[i];
        i += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            loop {
                let b = *src.get(i)?;
                i += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        out.extend_from_slice(src.get(i..i + lit)?);
        i += lit;
        if out.len() >= want || i + 2 > src.len() {
            break;
        }
        let off = u16::from_le_bytes([src[i], src[i + 1]]) as usize;
        i += 2;
        let mut ml = (token & 15) as usize;
        if ml == 15 {
            loop {
                let b = *src.get(i)?;
                i += 1;
                ml += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        ml += 4;
        if off == 0 || off > out.len() {
            return None;
        }
        let start = out.len() - off;
        for k in 0..ml {
            let b = out[start + k];
            out.push(b);
        }
    }
    if out.len() < want {
        return None;
    }
    out.truncate(want);
    Some(out)
}

/// Decodes a CS2 `vtex_c` texture (BC7/DXT1/DXT5/RGBA8, optionally LZ4) to RGBA8.
pub fn decode_vtex(d: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let u16a = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?));
    let u32a = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?));
    let file_size = u32a(0)? as usize;
    let (block_off, blocks) = (u32a(8)? as usize, u32a(12)? as usize);
    let mut data = None;
    for i in 0..blocks {
        let p = 8 + block_off + i * 12;
        if d.get(p..p + 4)? == b"DATA" {
            data = Some(p + 4 + u32a(p + 4)? as usize);
        }
    }
    let p = data?;
    let (w, h) = (u16a(p + 20)? as usize, u16a(p + 22)? as usize);
    let fmt = *d.get(p + 26)?;
    let mips = *d.get(p + 27)? as usize;
    // Extra data: type 4 = compressed mip sizes.
    let (eo, ec) = (u32a(p + 32)? as usize, u32a(p + 36)? as usize);
    let mut mip_sizes: Vec<usize> = vec![];
    let mut q = p + 32 + eo;
    for _ in 0..ec {
        let (t, o, s) = (u32a(q)?, u32a(q + 4)? as usize, u32a(q + 8)? as usize);
        if t == 4 && s >= 12 {
            let b = q + 4 + o;
            let n = u32a(b + 8)? as usize;
            mip_sizes = (0..n).filter_map(|i| u32a(b + 12 + i * 4).map(|x| x as usize)).collect();
        }
        q += 12;
    }
    let bpp_block = |mw: usize, mh: usize| -> usize {
        match fmt {
            1 => mw.div_ceil(4) * mh.div_ceil(4) * 8,
            2 => mw.div_ceil(4) * mh.div_ceil(4) * 16,
            _ => mw * mh * 4,
        }
    };
    let body = d.get(file_size..)?;
    // Mips are stored smallest first; the full-size image is the last one.
    let raw: Vec<u8> = if mip_sizes.len() == mips && !mip_sizes.is_empty() {
        let start: usize = mip_sizes[..mips - 1].iter().sum();
        let comp = body.get(start..start + mip_sizes[mips - 1])?;
        let want = bpp_block(w, h);
        if comp.len() == want {
            comp.to_vec()
        } else {
            lz4_until(comp, want)?
        }
    } else {
        let want = bpp_block(w, h);
        let mut skip = 0;
        for m in 1..mips {
            skip += bpp_block((w >> m).max(1), (h >> m).max(1));
        }
        if body.len() >= skip + want {
            body[skip..skip + want].to_vec()
        } else {
            let all = lz4_until(body, skip + want)?;
            all[skip..].to_vec()
        }
    };
    let mut px = vec![0u32; w * h];
    match fmt {
        1 => texture2ddecoder::decode_bc1(&raw, w, h, &mut px).ok()?,
        2 => texture2ddecoder::decode_bc3(&raw, w, h, &mut px).ok()?,
        // RGBA8888 / BGRA8888 (CS2 radars are BGRA, format 28).
        4 => return Some((raw, w as u32, h as u32)),
        28 => {
            let mut raw = raw;
            for p in raw.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            return Some((raw, w as u32, h as u32));
        }
        _ => return None,
    }
    // texture2ddecoder packs BGRA into u32 (0xAARRGGBB).
    let mut out = Vec::with_capacity(w * h * 4);
    for c in px {
        out.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
    }
    Some((out, w as u32, h as u32))
}

fn kv(txt: &str, key: &str) -> Option<f32> {
    txt.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix(&format!("\"{key}\""))?;
        // `"pos_x"  "-3230"  // comment`: the value is the next quoted string.
        let v = rest.split('"').nth(1)?;
        v.trim().parse().ok()
    })
}

pub fn radar(cs2_dir: &Path, map: &str) -> Option<Radar> {
    if !safe_map(map) {
        return None;
    }
    let csgo = cs2_dir.join("game/csgo");
    let vpk = csgo.join("pak01_dir.vpk");
    let get = |path: &str, name: &str, ext: &str| -> Option<Vec<u8>> {
        let (e, end) = find(&vpk, path, name, ext).ok()??;
        read_entry(&csgo, &e, end).ok()
    };
    let png_of = |name: &str| get("panorama/images/overheadmaps", name, "vtex_c").and_then(|b| decode_vtex(&b)).map(|(p, _, _)| p);
    let rgba = png_of(&format!("{map}_radar_psd")).or_else(|| png_of(&format!("{map}_radar_tga")))?;
    let txt = get("resource/overviews", map, "txt").map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lower = png_of(&format!("{map}_lower_radar_psd")).map(|p| {
        let z = kv(&txt, "AltitudeMax").filter(|_| txt.contains("\"lower\"")).unwrap_or(-495.0);
        (p, z)
    });
    let size = ((rgba.len() / 4) as f64).sqrt() as u32;
    Some(Radar { rgba, size, pos_x: kv(&txt, "pos_x")?, pos_y: kv(&txt, "pos_y")?, scale: kv(&txt, "scale")?, lower })
}

#[cfg(test)]
mod radar_live {
    #[test]
    #[ignore]
    fn radar_anubis() {
        for m in ["de_mirage", "de_inferno", "de_nuke", "de_ancient", "de_dust2", "de_train", "de_overpass", "de_vertigo"] {
            let r = super::radar(std::path::Path::new("D:/SteamLibrary/steamapps/common/Counter-Strike Global Offensive"), m);
            println!("{m}: {:?}", r.map(|r| (r.size, r.pos_x, r.scale, r.lower.is_some())));
        }
        let r = super::radar(std::path::Path::new("D:/SteamLibrary/steamapps/common/Counter-Strike Global Offensive"), "de_anubis").expect("radar");
        image::RgbaImage::from_raw(r.size, r.size, r.rgba.clone()).unwrap().save(std::env::temp_dir().join("radar_test.png")).unwrap();
        println!("size {} pos {} {} scale {} lower {}", r.size, r.pos_x, r.pos_y, r.scale, r.lower.is_some());
    }
}

/// All equipment icons (`panorama/images/icons/equipment/*.vsvg_c`) as SVG text, by name.
pub fn equipment_icons(cs2_dir: &Path) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let csgo = cs2_dir.join("game/csgo");
    let Ok(f) = File::open(csgo.join("pak01_dir.vpk")) else { return out };
    let mut r = BufReader::new(f);
    let read = |r: &mut BufReader<File>| -> std::io::Result<Vec<(String, Entry)>> {
        let (sig, version, tree) = (u32le(r)?, u32le(r)?, u32le(r)?);
        if sig != 0x55aa_1234 || version != 2 {
            return Ok(vec![]);
        }
        let _ = tree;
        r.seek(SeekFrom::Current(16))?;
        let mut v = vec![];
        loop {
            let ext = cstr(r)?;
            if ext.is_empty() {
                break;
            }
            loop {
                let path = cstr(r)?;
                if path.is_empty() {
                    break;
                }
                loop {
                    let name = cstr(r)?;
                    if name.is_empty() {
                        break;
                    }
                    let _crc = u32le(r)?;
                    let preload_len = u16le(r)?;
                    let archive = u16le(r)?;
                    let offset = u32le(r)?;
                    let length = u32le(r)?;
                    let _term = u16le(r)?;
                    let mut preload = vec![0; preload_len as usize];
                    r.read_exact(&mut preload)?;
                    if ext == "vsvg_c" && (path == "panorama/images/icons/equipment" || path == "panorama/images/hud/deathnotice") {
                        v.push((name, Entry { archive, offset, length, preload }));
                    }
                }
            }
        }
        Ok(v)
    };
    let Ok(entries) = read(&mut r) else { return out };
    let tree_end = {
        let mut f = match File::open(csgo.join("pak01_dir.vpk")) {
            Ok(f) => f,
            Err(_) => return out,
        };
        let mut h = [0u8; 12];
        if f.read_exact(&mut h).is_err() {
            return out;
        }
        28 + u32::from_le_bytes([h[8], h[9], h[10], h[11]]) as u64
    };
    for (name, e) in entries {
        if let Ok(blob) = read_entry(&csgo, &e, tree_end) {
            if let Some(i) = blob.windows(4).position(|w| w == b"<svg") {
                let end = blob.windows(6).rposition(|w| w == b"</svg>").map(|j| j + 6).unwrap_or(blob.len());
                out.insert(name, String::from_utf8_lossy(&blob[i..end]).into_owned());
            }
        }
    }
    out
}

use clipforge_domain::naming;
use rusqlite::params;
use std::path::{Path, PathBuf};

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::jobs::Clip;

pub fn insert(db: &Db, c: &Clip) -> AppResult<()> {
    db.conn().execute(
        "INSERT OR REPLACE INTO clips (id, match_id, job_id, created_at, json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![c.id, c.match_id, c.job_id, c.created_at, serde_json::to_string(c)?],
    )?;
    Ok(())
}

pub fn list(db: &Db) -> AppResult<Vec<Clip>> {
    let c = db.conn();
    let mut st = c.prepare("SELECT json FROM clips ORDER BY created_at DESC")?;
    let rows: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    // Clips whose file was deleted outside the app are hidden, not shown as broken.
    Ok(rows
        .iter()
        .filter_map(|j| serde_json::from_str::<Clip>(j).ok())
        .filter(|c| c.status == "failed" || Path::new(&c.path).is_file())
        .collect())
}

pub fn get(db: &Db, id: &str) -> AppResult<Clip> {
    let j = db.get_json("SELECT json FROM clips WHERE id = ?1", id)?.ok_or_else(|| AppError::user("Clip not found."))?;
    Ok(serde_json::from_str(&j)?)
}

pub fn rename(db: &Db, id: &str, name: &str) -> AppResult<Clip> {
    let mut c = get(db, id)?;
    let clean = naming::sanitize(name.trim().trim_end_matches(".mp4"));
    let old = PathBuf::from(&c.path);
    let new = old.with_file_name(format!("{clean}.mp4"));
    if new.exists() {
        return Err(AppError::user("A clip with that name already exists in this folder."));
    }
    std::fs::rename(&old, &new)?;
    c.path = new.display().to_string();
    insert(db, &c)?;
    Ok(c)
}

/// Moves clips to the Recycle Bin (recoverable) and removes them from the library.
pub fn delete(db: &Db, ids: &[String]) -> AppResult<()> {
    for id in ids {
        let c = get(db, id)?;
        for p in [Some(c.path.clone()), c.thumbnail.clone()].into_iter().flatten() {
            if Path::new(&p).exists() {
                trash::delete(&p).map_err(|e| AppError::user(format!("Could not move {p} to the Recycle Bin: {e}")))?;
            }
        }
        db.conn().execute("DELETE FROM clips WHERE id = ?1", [id])?;
    }
    Ok(())
}

pub fn trim(db: &Db, ffmpeg: &Path, id: &str, start: f64, end: f64, dir: &Path) -> AppResult<Clip> {
    let c = get(db, id)?;
    if !(0.0..c.duration_s + 0.05).contains(&start) || end <= start + 0.1 || end > c.duration_s + 0.05 {
        return Err(AppError::user("Invalid trim range."));
    }
    let src = PathBuf::from(&c.path);
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    std::fs::create_dir_all(dir)?;
    let mut out = dir.join(format!("{stem}_trim.mp4"));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem}_trim{n}.mp4"));
        n += 1;
    }
    crate::media::trim(ffmpeg, &src, start, end, &out).map_err(AppError::user)?;
    let p = crate::media::probe(ffmpeg, &out).map_err(AppError::user)?;
    let thumb = c.thumbnail.as_ref().map(|t| PathBuf::from(t).with_file_name(format!("{stem}_trim{}.jpg", n)));
    let thumb_ok = thumb.as_ref().is_some_and(|t| crate::media::thumbnail(ffmpeg, &out, 0.5, t));
    let clip = Clip {
        id: uuid::Uuid::new_v4().to_string(),
        path: out.display().to_string(),
        thumbnail: if thumb_ok { thumb.map(|t| t.display().to_string()) } else { c.thumbnail.clone() },
        kill_times: c.kill_times.iter().map(|k| k - start).filter(|k| (0.0..=end - start).contains(k)).collect(),
        duration_s: p.duration_s,
        size_bytes: std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0),
        created_at: chrono::Utc::now().to_rfc3339(),
        ..c
    };
    insert(db, &clip)?;
    Ok(clip)
}

pub fn reveal(db: &Db, id: &str) -> AppResult<()> {
    let c = get(db, id)?;
    let path = PathBuf::from(&c.path);
    if !path.exists() {
        return Err(AppError::user("The file no longer exists."));
    }
    #[cfg(windows)]
    {
        // Explorer only selects the file for a backslash path passed as one `/select,"…"` argument;
        // otherwise it silently opens Documents.
        use std::os::windows::process::CommandExt;
        let p = path.display().to_string().replace('/', "\\");
        std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{p}\"")).spawn()?;
    }
    Ok(())
}

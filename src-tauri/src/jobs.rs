//! Job queue: one CS2 capture session at a time, persistent checkpoints, cancellation.

use clipforge_domain::{naming, plan_clips, ClipPlan, PlanSettings, PlannedClip, PovKind};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::settings::RenderSettings;
use crate::{library, media, AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Waiting,
    Parsing,
    Planning,
    PreparingPov,
    RenderingUserPov,
    RenderingEnemyPov,
    Encoding,
    Validating,
    Completed,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub match_id: String,
    pub map: String,
    pub player_name: String,
    pub state: JobState,
    pub clips_total: u32,
    pub clips_done: u32,
    pub progress: f64,
    pub message: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRequest {
    #[serde(with = "clipforge_domain::model::sid")]
    pub player: u64,
    pub plan: PlanSettings,
    pub render: RenderSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub match_id: String,
    pub job_id: String,
    pub path: String,
    pub thumbnail: Option<String>,
    pub pov: PovKind,
    pub pov_name: String,
    pub map: String,
    pub round: u32,
    pub category: String,
    pub weapon: String,
    pub tags: Vec<String>,
    /// Kill moments in seconds from the clip start (used for slow motion and thumbnails).
    #[serde(default)]
    pub kill_times: Vec<f64>,
    /// Moments the POV player dies, in seconds from the clip start.
    #[serde(default)]
    pub death_times: Vec<f64>,
    pub duration_s: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub size_bytes: u64,
    pub created_at: String,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Queue {
    pub cancel: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub wake: (Mutex<bool>, Condvar),
}

impl Queue {
    pub fn notify(&self) {
        let (m, c) = &self.wake;
        *m.lock().unwrap_or_else(|p| p.into_inner()) = true;
        c.notify_all();
    }
}

fn save_job(state: &AppState, job: &Job) -> AppResult<()> {
    state.db.conn().execute("UPDATE jobs SET json = ?1 WHERE id = ?2", params![serde_json::to_string(job)?, job.id])?;
    Ok(())
}

fn emit(app: &AppHandle, state: &AppState, job: &Job) {
    if let Err(e) = save_job(state, job) {
        tracing::error!(job = %job.id, "saving job failed: {e}");
    }
    let _ = app.emit("job-update", job);
}

pub fn create(state: &AppState, match_id: &str, req: JobRequest) -> AppResult<Job> {
    req.render.validate()?;
    let problems = req.plan.validate();
    if !problems.is_empty() {
        return Err(AppError::user(problems.join("; ")));
    }
    let m = library::match_data(&state.db, match_id)?;
    let plan = plan_clips(&m, req.player, &req.plan);
    if plan.clips.is_empty() {
        return Err(AppError::user("Nothing to render: no moments match these rules."));
    }
    let job = Job {
        id: uuid::Uuid::new_v4().to_string(),
        match_id: match_id.into(),
        map: m.map.clone(),
        player_name: plan.player_name.clone(),
        state: JobState::Waiting,
        clips_total: plan.clips.len() as u32,
        clips_done: 0,
        progress: 0.0,
        message: Some("Waiting for the capture slot".into()),
        error: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    state.db.conn().execute(
        "INSERT INTO jobs (id, match_id, created_at, json, request_json, plan_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![job.id, match_id, job.created_at, serde_json::to_string(&job)?, serde_json::to_string(&req)?, serde_json::to_string(&plan)?],
    )?;
    state.queue.notify();
    Ok(job)
}

pub fn list(state: &AppState) -> AppResult<Vec<Job>> {
    let c = state.db.conn();
    let mut st = c.prepare("SELECT json FROM jobs ORDER BY created_at DESC")?;
    let rows: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(rows.iter().filter_map(|j| serde_json::from_str(j).ok()).collect())
}

fn load(state: &AppState, id: &str) -> AppResult<(Job, JobRequest, ClipPlan, HashSet<String>)> {
    let c = state.db.conn();
    let (j, r, p, d): (String, String, String, String) = c
        .query_row("SELECT json, request_json, plan_json, done_clip_ids FROM jobs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| AppError::user("Job not found."))?;
    Ok((serde_json::from_str(&j)?, serde_json::from_str(&r)?, serde_json::from_str(&p)?, serde_json::from_str(&d)?))
}

pub fn cancel(state: &AppState, app: &AppHandle, id: &str) -> AppResult<()> {
    if let Some(flag) = state.queue.cancel.lock().unwrap_or_else(|p| p.into_inner()).get(id) {
        flag.store(true, Ordering::SeqCst);
        return Ok(());
    }
    let (mut job, ..) = load(state, id)?;
    if !job.state.is_terminal() {
        job.state = JobState::Cancelled;
        job.message = None;
        emit(app, state, &job);
    }
    Ok(())
}

pub fn retry(state: &AppState, app: &AppHandle, id: &str) -> AppResult<Job> {
    let (mut job, ..) = load(state, id)?;
    if !matches!(job.state, JobState::Failed | JobState::Cancelled) {
        return Err(AppError::user("Only failed or cancelled jobs can be retried."));
    }
    job.state = JobState::Waiting;
    job.error = None;
    job.message = Some("Waiting for the capture slot (resumes from the last finished clip)".into());
    emit(app, state, &job);
    state.queue.notify();
    Ok(job)
}

pub fn remove(state: &AppState, id: &str) -> AppResult<()> {
    let (job, ..) = load(state, id)?;
    if !job.state.is_terminal() {
        return Err(AppError::user("Cancel the job before removing it."));
    }
    state.db.conn().execute("DELETE FROM jobs WHERE id = ?1", [id])?;
    Ok(())
}

/// On startup, jobs interrupted by a crash/exit are put back in the queue (they resume from their checkpoint).
pub fn recover(state: &AppState) -> AppResult<()> {
    for mut j in list(state)?.into_iter().filter(|j| !j.state.is_terminal() && j.state != JobState::Waiting) {
        j.state = JobState::Waiting;
        j.message = Some("Resuming after restart".into());
        save_job(state, &j)?;
    }
    Ok(())
}

pub fn spawn_worker(app: AppHandle) {
    std::thread::Builder::new()
        .name("capture-worker".into())
        .spawn(move || loop {
            let state = app.state::<AppState>();
            let next = list(&state).ok().and_then(|v| v.into_iter().rev().find(|j| j.state == JobState::Waiting));
            match next {
                Some(job) => {
                    let flag = Arc::new(AtomicBool::new(false));
                    state.queue.cancel.lock().unwrap_or_else(|p| p.into_inner()).insert(job.id.clone(), flag.clone());
                    run(&app, &state, &job.id, &flag);
                    state.queue.cancel.lock().unwrap_or_else(|p| p.into_inner()).remove(&job.id);
                }
                None => {
                    let (m, c) = &state.queue.wake;
                    let mut woke = m.lock().unwrap_or_else(|p| p.into_inner());
                    while !*woke {
                        woke = c.wait_timeout(woke, std::time::Duration::from_secs(5)).unwrap_or_else(|p| p.into_inner()).0;
                        if !*woke {
                            break;
                        }
                    }
                    *woke = false;
                }
            }
        })
        .expect("spawn worker");
}

fn run(app: &AppHandle, state: &AppState, id: &str, cancel: &AtomicBool) {
    let Ok((mut job, req, plan, done)) = load(state, id) else { return };
    let span = tracing::info_span!("job", id = %id);
    let _g = span.enter();
    match execute(app, state, &mut job, &req, &plan, done, cancel) {
        Ok(()) => {
            job.state = JobState::Completed;
            job.progress = 1.0;
            job.message = None;
        }
        Err(e) if cancel.load(Ordering::SeqCst) => {
            tracing::info!("cancelled: {e}");
            job.state = JobState::Cancelled;
            job.message = None;
        }
        Err(e) => {
            tracing::error!("failed: {e}");
            job.state = JobState::Failed;
            job.error = Some(e);
            job.message = None;
        }
    }
    emit(app, state, &job);
}

fn safe_join(base: &Path, name: &str) -> PathBuf {
    base.join(naming::sanitize(name))
}

fn execute(
    app: &AppHandle,
    state: &AppState,
    job: &mut Job,
    req: &JobRequest,
    plan: &ClipPlan,
    mut done: HashSet<String>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let set = |job: &mut Job, s: JobState, msg: &str| {
        job.state = s;
        job.message = Some(msg.into());
        emit(app, state, job);
    };
    set(job, JobState::Planning, "Checking tools and demo");
    let summary = library::get_summary(&state.db, &job.match_id).map_err(|e| e.to_string())?.ok_or("match was removed")?;
    let parsed = library::parsed(&state.db, &job.match_id).map_err(|e| e.to_string())?;
    let demo = PathBuf::from(&summary.path);
    if !demo.is_file() {
        return Err(format!("The demo file is missing: {}", demo.display()));
    }
    let tools = state.tools().map_err(|e| e.to_string())?;

    let date = summary.demo_date.as_deref().unwrap_or(&summary.imported_at).get(..10).unwrap_or("undated").to_string();
    let match_dir = safe_join(&PathBuf::from(&req.render.output_dir).join("Matches"), &format!("{date}_{}_{}", summary.map, summary.source));
    for sub in ["User-POV", "Enemy-POV", "Thumbnails", "Metadata", "Logs"] {
        std::fs::create_dir_all(match_dir.join(sub)).map_err(|e| format!("cannot create output folder: {e}"))?;
    }
    let _ = std::fs::write(match_dir.join("Metadata").join(format!("{}.plan.json", job.id)), serde_json::to_vec_pretty(plan).unwrap_or_default());

    let pending: Vec<&PlannedClip> = plan.clips.iter().filter(|c| !done.contains(&c.id)).collect();
    if pending.is_empty() {
        return Ok(());
    }
    if let Some(free) = crate::env::disk_free(&match_dir) {
        let est: f64 = pending.iter().map(|c| c.duration_s).sum::<f64>() * 12.0 * 1024.0 * 1024.0; // raw + final ≈ 12 MB/s
        if (free as f64) < est {
            return Err(format!("Not enough disk space: about {:.1} GB needed.", est / 1e9));
        }
    }

    // Segment order: by start tick, so CS2 seeks forward as much as possible.
    let mut order = pending.clone();
    order.sort_by_key(|c| (c.start_tick, c.pov == PovKind::Enemy));
    let raw_dir = state.temp_dir.join(&job.id);
    let _ = std::fs::remove_dir_all(&raw_dir);
    let name_of = |sid: u64, fallback: &str| parsed.data.player(sid).map(|p| p.name.clone()).unwrap_or_else(|| fallback.to_string());
    let xhair_of = |sid: u64| parsed.slots.iter().find(|s| s.steamid == sid).and_then(|s| s.crosshair.clone());
    let segments: Vec<clipforge_cs2::Segment> = order
        .iter()
        .enumerate()
        .map(|(i, c)| clipforge_cs2::Segment {
            name: format!("s{i:03}"),
            spec_target: name_of(c.pov_steamid, &c.pov_name),
            start_tick: c.start_tick,
            end_tick: c.end_tick,
            crosshair: xhair_of(c.pov_steamid),
            switches: c.switches.iter().skip(1).map(|k| (k.tick, name_of(k.target, &k.name), xhair_of(k.target))).collect(),
        })
        .collect();
    let session = clipforge_cs2::SessionConfig {
        demo: demo.clone(),
        out_dir: raw_dir.clone(),
        width: req.render.capture_size().0,
        height: req.render.capture_size().1,
        fps: req.render.fps,
        show_hud: req.render.show_hud && !req.render.broadcast_hud,
        xray: req.render.xray,
        // The broadcast HUD draws its own kill feed; the game's is switched off then.
        killfeed: if req.render.broadcast_hud { clipforge_cs2::Killfeed::Hidden } else { req.render.killfeed },
        killfeed_player: (req.render.killfeed_player_only && !matches!(req.plan.mode, clipforge_domain::ClipMode::MatchRecap | clipforge_domain::ClipMode::FullMatch)).then_some(req.player),
        audio: req.render.audio,
        background: req.render.background,
        tick_rate: parsed.data.tick_rate,
        crosshair_code: req.render.crosshair(),
        segments: segments.clone(),
    };

    // Broadcast HUD: per-tick track over everything this job records, read once.
    let hud_track = if req.render.broadcast_hud {
        set(job, JobState::Planning, "Reading player data for the broadcast HUD");
        let from = order.iter().map(|c| c.start_tick).min().unwrap_or(0);
        let to = order.iter().map(|c| c.end_tick).max().unwrap_or(0);
        clipforge_demo::ticks::parse_ticks(&demo, from, to, 8).ok()
    } else {
        None
    };
    if hud_track.is_some() && summary.source != "hltv" {
        let ps: Vec<(u64, String)> = parsed.data.players.iter().filter(|p| p.start_side.is_some()).map(|p| (p.steamid, p.name.clone())).collect();
        crate::meta::fill_auto(&state.app_data, &job.match_id, &summary.source, &ps);
    }
    let mut hud = hud_track.as_ref().and_then(|track| {
        let cs2 = crate::env::cs2_dir();
        let info = crate::hud::HudInfo {
            team_ct_start: parsed.team_a.clone(),
            team_t_start: parsed.team_b.clone(),
            names: crate::meta::names(&state.app_data, &job.match_id),
            countries: crate::meta::countries(&state.app_data, &job.match_id),
            logos: crate::meta::logos(&state.app_data, &job.match_id),
            flags: crate::meta::flags(),
            photos: crate::meta::photos(&state.app_data, &job.match_id),
            lang_tr: crate::settings::AppSettings::load(&state.db, "").map(|s| s.language == "tr").unwrap_or(false),
        };
        crate::hud::Hud::new(
            &parsed.data,
            track,
            info,
            cs2.as_ref().and_then(|d| crate::mapimg::radar(d, &parsed.data.map)),
            cs2.as_ref().map(|d| crate::mapimg::equipment_icons(d)).unwrap_or_default(),
            (req.render.width, req.render.height),
        )
    });

    // CS2 needs Steam: start it first when it is closed, then wait until it is signed in.
    set(job, JobState::PreparingPov, "Checking Steam");
    crate::env::ensure_steam(std::time::Duration::from_secs(180), &|| {})?;
    set(job, JobState::PreparingPov, "Starting an offline CS2 session");
    let total = segments.len();
    let progress_job = Arc::new(Mutex::new(job.clone()));
    let watcher = {
        let (app, raw_dir, pj) = (app.clone(), raw_dir.clone(), progress_job.clone());
        let order: Vec<PovKind> = order.iter().map(|c| c.pov.clone()).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let h = std::thread::spawn(move || {
            while !s2.load(Ordering::SeqCst) {
                let started = (0..total).filter(|i| raw_dir.join(format!("s{i:03}")).exists()).count();
                if started > 0 {
                    let mut j = pj.lock().unwrap_or_else(|p| p.into_inner());
                    let cur = order.get(started - 1).cloned().unwrap_or(PovKind::User);
                    j.state = if cur == PovKind::User { JobState::RenderingUserPov } else { JobState::RenderingEnemyPov };
                    j.message = Some(format!("Recording clip {started} of {total}"));
                    j.progress = 0.05 + 0.75 * (started.saturating_sub(1) as f64 / total as f64);
                    let st = app.state::<AppState>();
                    emit(&app, &st, &j);
                }
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
        });
        (h, stop)
    };
    let rec = clipforge_cs2::record(&tools.cs2, &session, &job.id[..8], &|| cancel.load(Ordering::SeqCst));
    watcher.1.store(true, Ordering::SeqCst);
    let _ = watcher.0.join();
    *job = progress_job.lock().unwrap_or_else(|p| p.into_inner()).clone();
    rec.map_err(|e| e.to_string())?;

    set(job, JobState::Encoding, "Encoding clips");
    let encoder = media::pick_encoder(&tools.ffmpeg, &req.render);
    tracing::info!(%encoder, "encoder selected");
    let mut failures = vec![];
    let full = req.plan.mode == clipforge_domain::ClipMode::FullMatch;
    let recap = full || req.plan.mode == clipforge_domain::ClipMode::MatchRecap;
    // Recap and full match share the part/join flow; only the folder and output name differ.
    let joined_dir = if full { "FullMatch" } else { "Recap" };
    let mut recap_parts: Vec<(i32, PathBuf)> = vec![];
    for (i, c) in order.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        job.state = JobState::Encoding;
        job.message = Some(format!("Encoding and validating clip {} of {total}", i + 1));
        job.progress = 0.8 + 0.2 * (i as f64 / total as f64);
        emit(app, state, job);

        let take = raw_dir.join(format!("s{i:03}")).join("take0000");
        let mut vals: HashMap<&str, String> = HashMap::new();
        vals.insert("date", date.clone());
        vals.insert("map", summary.map.replace("de_", ""));
        vals.insert("round", c.round.to_string());
        vals.insert("category", c.category.clone());
        vals.insert("pov", if c.pov == PovKind::User { "you".into() } else { "enemy".into() });
        vals.insert("player", c.pov_name.clone());
        vals.insert("victim", if c.pov == PovKind::Enemy { c.pov_name.clone() } else { String::new() });
        vals.insert("weapon", c.weapon.clone());
        // Recap parts sort by name (round, then time) so a resumed job still joins in order.
        let stem = if recap { naming::sanitize(&format!("R{:02}_{:07}_{}", c.round, c.start_tick, c.pov_name)) } else { naming::render_template(&req.render.filename_template, &vals) };
        let folder = match_dir.join(if recap { format!("{joined_dir}/Parts") } else if c.pov == PovKind::User { "User-POV".into() } else { "Enemy-POV".into() });
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let mut out = folder.join(format!("{stem}.mp4"));
        let mut n = 2;
        while out.exists() {
            out = folder.join(format!("{stem}_{n}.mp4"));
            n += 1;
        }
        let planned = (c.end_tick - c.start_tick) as f64 / parsed.data.tick_rate;
        let hud_cuts: Vec<(i32, u64)> = if c.switches.is_empty() { vec![(c.start_tick, c.pov_steamid)] } else { c.switches.iter().map(|k| (k.tick, k.target)).collect() };
        let hud_dims = hud.as_ref().map_or((0, 0), |h| (h.cw, h.ch));
        let mut hud_frames = hud.as_mut().map(|h| crate::hud::frames(h, c.start_tick, planned + 1.0, &hud_cuts));
        let result = media::finalize_with_hud(&tools.ffmpeg, &take, &out, &req.render, &encoder, hud_frames.as_mut().map(|f| (f as &mut dyn Iterator<Item = Vec<u8>>, hud_dims.0, hud_dims.1))).and_then(|_| {
            job.state = JobState::Validating;
            emit(app, state, job);
            let p = media::probe(&tools.ffmpeg, &out)?;
            let black = media::black_ratio(&tools.ffmpeg, &out, p.duration_s);
            let problems = media::validate(&p, planned, &req.render, black);
            if problems.is_empty() {
                Ok(p)
            } else {
                Err(problems.join("; "))
            }
        });
        let thumb = match_dir.join("Thumbnails").join(format!("{stem}.jpg"));
        let mut kill_times: Vec<f64> = c.kill_ticks.iter().map(|t| (*t - c.start_tick) as f64 / parsed.data.tick_rate).filter(|t| *t >= 0.0).collect();
        let mut death_times: Vec<f64> = parsed.data.kills.iter().filter(|k| k.victim == c.pov_steamid && k.tick >= c.start_tick && k.tick <= c.end_tick).map(|k| (k.tick - c.start_tick) as f64 / parsed.data.tick_rate).collect();
        let mut tags = c.tags.clone();
        // Optional slow motion around each kill, baked into the recorded clip.
        let result = result.and_then(|p| {
            if !req.render.kill_slowmo || kill_times.is_empty() {
                return Ok(p);
            }
            let segs = media::speed_segments(0.0, p.duration_s, &kill_times, req.render.slowmo_speed);
            media::apply_slowmo(&tools.ffmpeg, &out, &segs, p.has_audio, &req.render, &encoder)?;
            kill_times = kill_times.iter().map(|t| media::remap_time(&segs, *t)).collect();
            death_times = death_times.iter().map(|t| media::remap_time(&segs, *t)).collect();
            tags.push("slowmo".into());
            media::probe(&tools.ffmpeg, &out)
        });
        let kill_offset = kill_times.first().copied().unwrap_or(planned / 2.0);
        let clip = match result {
            Ok(p) => Clip {
                id: uuid::Uuid::new_v4().to_string(),
                match_id: job.match_id.clone(),
                job_id: job.id.clone(),
                path: out.display().to_string(),
                thumbnail: media::thumbnail(&tools.ffmpeg, &out, (kill_offset - 0.3).max(0.0), &thumb).then(|| thumb.display().to_string()),
                pov: c.pov.clone(),
                pov_name: c.pov_name.clone(),
                map: summary.map.clone(),
                round: c.round,
                category: c.category.clone(),
                weapon: c.weapon.clone(),
                tags: tags.clone(),
                kill_times: kill_times.clone(),
                death_times: death_times.clone(),
                duration_s: p.duration_s,
                width: p.width,
                height: p.height,
                fps: p.fps.round() as u32,
                size_bytes: std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0),
                created_at: chrono::Utc::now().to_rfc3339(),
                status: "completed".into(),
                error: None,
            },
            Err(e) => {
                tracing::warn!(clip = %c.id, "clip failed validation: {e}");
                failures.push(e.clone());
                Clip {
                    id: uuid::Uuid::new_v4().to_string(),
                    match_id: job.match_id.clone(),
                    job_id: job.id.clone(),
                    path: out.display().to_string(),
                    thumbnail: None,
                    pov: c.pov.clone(),
                    pov_name: c.pov_name.clone(),
                    map: summary.map.clone(),
                    round: c.round,
                    category: c.category.clone(),
                    weapon: c.weapon.clone(),
                    tags: c.tags.clone(),
                    kill_times: vec![],
                    death_times: vec![],
                    duration_s: planned,
                    width: req.render.width,
                    height: req.render.height,
                    fps: req.render.fps,
                    size_bytes: 0,
                    created_at: chrono::Utc::now().to_rfc3339(),
                    status: "failed".into(),
                    error: Some(e),
                }
            }
        };
        crate::clips::insert(&state.db, &clip).map_err(|e| e.to_string())?;
        let _ = app.emit("clip-created", &clip);
        if clip.status == "completed" {
            if recap {
                recap_parts.push((c.start_tick, PathBuf::from(&clip.path)));
            }
            done.insert(c.id.clone());
            state
                .db
                .conn()
                .execute("UPDATE jobs SET done_clip_ids = ?1 WHERE id = ?2", params![serde_json::to_string(&done).unwrap_or_default(), job.id])
                .map_err(|e| e.to_string())?;
            job.clips_done = done.len() as u32;
        }
    }
    let _ = std::fs::remove_dir_all(&raw_dir);
    if recap && !recap_parts.is_empty() {
        set(job, JobState::Encoding, "Joining the match recap");
        // Parts from an earlier (checkpointed) run are on disk too; include every part in order.
        let parts_dir = match_dir.join(joined_dir).join("Parts");
        let mut parts: Vec<PathBuf> = std::fs::read_dir(&parts_dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "mp4")).collect()).unwrap_or_default();
        parts.sort();
        let _ = recap_parts;
        let ordered = parts;
        let kind = if full { "full-match" } else { "match-recap" };
        let out = match_dir.join(joined_dir).join(format!("{date}_{}_{kind}.mp4", summary.map.replace("de_", "")));
        media::concat(&tools.ffmpeg, &ordered, &out)?;
        let p = media::probe(&tools.ffmpeg, &out)?;
        let thumb = match_dir.join("Thumbnails").join(format!("{kind}.jpg"));
        let clip = Clip {
            id: uuid::Uuid::new_v4().to_string(),
            match_id: job.match_id.clone(),
            job_id: job.id.clone(),
            path: out.display().to_string(),
            thumbnail: media::thumbnail(&tools.ffmpeg, &out, 2.0, &thumb).then(|| thumb.display().to_string()),
            pov: PovKind::User,
            pov_name: if full { "Full match".into() } else { "Match recap".into() },
            map: summary.map.clone(),
            round: 0,
            category: if full { "full_match".into() } else { "recap".into() },
            weapon: String::new(),
            tags: vec![if full { "full_match".into() } else { "recap".into() }],
            kill_times: vec![],
            death_times: vec![],
            duration_s: p.duration_s,
            width: p.width,
            height: p.height,
            fps: p.fps.round() as u32,
            size_bytes: std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0),
            created_at: chrono::Utc::now().to_rfc3339(),
            status: "completed".into(),
            error: None,
        };
        crate::clips::insert(&state.db, &clip).map_err(|e| e.to_string())?;
        let _ = app.emit("clip-created", &clip);
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{} of {total} clips failed validation: {}", failures.len(), failures[0]))
    }
}

#[cfg(test)]
mod full_match_live {
    use clipforge_demo::{DemoParser, DemoParser2};
    use clipforge_domain::{plan_clips, ClipMode, PlanSettings};

    /// `FULL_DEMO=<.dem> FULL_OUT=<dir> cargo test --lib full_match_round -- --ignored --nocapture`
    /// Records one round with director cuts through HLAE (offline, -insecure).
    #[test]
    #[ignore]
    fn full_match_round() {
        let demo = std::path::PathBuf::from(std::env::var("FULL_DEMO").unwrap());
        let out = std::path::PathBuf::from(std::env::var("FULL_OUT").unwrap());
        let parsed = DemoParser2.parse(&demo).unwrap();
        let plan = plan_clips(&parsed.data, 0, &PlanSettings { mode: ClipMode::FullMatch, ..Default::default() });
        // A round with several kills.
        let c = plan.clips.iter().find(|c| c.switches.len() >= 4).unwrap();
        let name = |sid: u64| parsed.data.player(sid).map(|p| p.name.clone()).unwrap_or_default();
        let xh = |sid: u64| parsed.slots.iter().find(|s| s.steamid == sid).and_then(|s| s.crosshair.clone());
        for k in &c.switches {
            println!("cut at +{:.2}s -> {}", (k.tick - c.start_tick) as f64 / 64.0, k.name);
        }
        let seg = clipforge_cs2::Segment {
            name: "r".into(),
            spec_target: name(c.pov_steamid),
            start_tick: c.start_tick,
            end_tick: c.end_tick,
            crosshair: xh(c.pov_steamid),
            switches: c.switches.iter().skip(1).map(|k| (k.tick, name(k.target), xh(k.target))).collect(),
        };
        let tools = clipforge_cs2::Tools {
            hlae: "F:/clipforge/tools/hlae/HLAE.exe".into(),
            ffmpeg: "F:/clipforge/tools/ffmpeg/bin/ffmpeg.exe".into(),
            cs2_exe: "D:/SteamLibrary/steamapps/common/Counter-Strike Global Offensive/game/bin/win64/cs2.exe".into(),
            steam_dir: Some("F:/steam".into()),
        };
        let cfg = clipforge_cs2::SessionConfig {
            demo,
            out_dir: out,
            width: 1280,
            height: 720,
            fps: 30,
            show_hud: true,
            xray: false,
            killfeed: clipforge_cs2::Killfeed::Persistent,
            killfeed_player: None,
            audio: false,
            background: false,
            tick_rate: 64.0,
            crosshair_code: None,
            segments: vec![seg],
        };
        clipforge_cs2::record(&tools, &cfg, "fulltest", &|| false).unwrap();
    }
}

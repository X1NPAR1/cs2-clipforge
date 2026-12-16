mod dns;
mod hud;
mod meta;
mod hltv;
mod ai;
mod avatars;
mod beats;
mod clips;
mod crosshair;
mod db;
mod env;
mod error;
mod integrations;
mod jobs;
mod library;
mod mapimg;
mod media;
mod montage;
mod settings;
mod steam;
mod tools;

use clipforge_domain::{plan_clips, ClipPlan, PlanSettings};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

use error::{AppError, AppResult};
use settings::{AppSettings, RenderSettings};

pub struct ResolvedTools {
    pub cs2: clipforge_cs2::Tools,
    pub ffmpeg: PathBuf,
}

pub struct AppState {
    pub db: db::Db,
    pub queue: jobs::Queue,
    pub app_data: PathBuf,
    pub temp_dir: PathBuf,
    pub resources: Option<PathBuf>,
    pub videos_dir: String,
    pub settings_cache: Mutex<Option<AppSettings>>,
}

impl AppState {
    fn roots(&self) -> Vec<PathBuf> {
        env::tool_roots(&self.app_data, self.resources.as_deref())
    }

    pub fn tools(&self) -> AppResult<ResolvedTools> {
        let roots = self.roots();
        let ffmpeg = env::find_ffmpeg(&roots).ok_or_else(|| AppError::user("FFmpeg is not installed. Open Settings → CS2 & tools and click Install tools."))?;
        let hlae = env::find_hlae(&roots).ok_or_else(|| AppError::user("HLAE is not installed. Open Settings → CS2 & tools and click Install tools."))?;
        let cs2_exe = env::cs2_exe().ok_or_else(|| AppError::user("Counter-Strike 2 was not found. Install it through Steam."))?;
        Ok(ResolvedTools { cs2: clipforge_cs2::Tools { hlae, ffmpeg: ffmpeg.clone(), cs2_exe, steam_dir: env::steam_path() }, ffmpeg })
    }

    fn settings(&self) -> AppResult<AppSettings> {
        if let Some(s) = self.settings_cache.lock().unwrap_or_else(|p| p.into_inner()).clone() {
            return Ok(s);
        }
        let s = AppSettings::load(&self.db, &self.videos_dir)?;
        *self.settings_cache.lock().unwrap_or_else(|p| p.into_inner()) = Some(s.clone());
        Ok(s)
    }
}

type Cmd<T> = Result<T, AppError>;

#[tauri::command]
fn get_settings(state: State<AppState>) -> Cmd<AppSettings> {
    state.settings()
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: AppSettings) -> Cmd<()> {
    settings.save(&state.db)?;
    *state.settings_cache.lock().unwrap_or_else(|p| p.into_inner()) = Some(settings);
    Ok(())
}

/// Cached Steam avatars for the given players: `[steamid, local path | null]`.
#[tauri::command]
async fn steam_avatars(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<Vec<(String, Option<String>)>> {
    let cache = state.app_data.join("cache/avatars");
    let ids: Vec<u64> = ids.iter().filter_map(|s| s.parse().ok()).filter(|&n: &u64| n > 76_561_197_960_265_728).take(20).collect();
    let r = tauri::async_runtime::spawn_blocking(move || avatars::fetch(&cache, &ids)).await.unwrap_or_default();
    Ok(r.into_iter().map(|(id, p)| (id.to_string(), p.map(|p| p.display().to_string()))).collect())
}

/// Local path of a map preview taken from the user's CS2 install (never bundled), or null.
#[tauri::command]
async fn map_image(state: State<'_, AppState>, map: String) -> Cmd<Option<String>> {
    let cache = state.app_data.join("cache/maps");
    let ffmpeg = env::find_ffmpeg(&state.roots());
    let Some(cs2) = env::cs2_dir() else { return Ok(None) };
    let p = tauri::async_runtime::spawn_blocking(move || mapimg::preview(&cache, &cs2, ffmpeg.as_deref(), &map)).await.ok().flatten();
    Ok(p.map(|p| p.display().to_string()))
}

#[tauri::command]
fn environment_status(state: State<AppState>) -> Cmd<env::EnvironmentStatus> {
    let roots = state.roots();
    let out = state.settings().map(|s| PathBuf::from(s.render.output_dir)).unwrap_or_else(|_| state.app_data.clone());
    let probe_dir = out.ancestors().find(|p| p.exists()).map(PathBuf::from).unwrap_or(out);
    Ok(env::EnvironmentStatus {
        cs2_path: env::cs2_dir().map(|p| p.display().to_string()),
        steam_path: env::steam_path().map(|p| p.display().to_string()),
        hlae_path: env::find_hlae(&roots).map(|p| p.display().to_string()),
        ffmpeg_path: env::find_ffmpeg(&roots).map(|p| p.display().to_string()),
        cs2_running: env::cs2_running(),
        disk_free_bytes: env::disk_free(&probe_dir),
    })
}

#[tauri::command]
async fn install_tools(app: AppHandle) -> Cmd<()> {
    let st = app.state::<AppState>();
    let roots = st.roots();
    let mut which = vec![];
    if env::find_hlae(&roots).is_none() {
        which.push("hlae");
    }
    if env::find_ffmpeg(&roots).is_none() {
        which.push("ffmpeg");
    }
    let dir = st.app_data.join("tools");
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || tools::install(&app2, &dir, &which))
        .await
        .map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
async fn import_demos(app: AppHandle, paths: Vec<String>) -> Cmd<Vec<library::MatchSummary>> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        // Parsing is parallel; capture is serialized elsewhere.
        let results: Vec<AppResult<library::MatchSummary>> = std::thread::scope(|s| {
            let handles: Vec<_> = paths.iter().map(|p| s.spawn(|| library::import(&st.db, std::path::Path::new(p)))).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(AppError::user("Parser crashed on this demo.")))).collect()
        });
        let mut ok = vec![];
        let mut errors = vec![];
        for r in results {
            match r {
                Ok(m) => ok.push(m),
                Err(e) => errors.push(e.to_string()),
            }
        }
        if ok.is_empty() && !errors.is_empty() {
            return Err(AppError::user(errors.join("\n")));
        }
        Ok(ok)
    })
    .await
    .map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
fn list_matches(state: State<AppState>) -> Cmd<Vec<library::MatchSummary>> {
    library::list(&state.db)
}

#[tauri::command]
fn get_match(state: State<AppState>, id: String) -> Cmd<library::MatchDetail> {
    let s = state.settings()?;
    library::detail(&state.db, &id, s.steam_id.as_deref())
}

/// Opens a player's Steam community profile in the default browser.
/// Only a numeric SteamID64 is accepted, so no arbitrary URL can be launched.
#[tauri::command]
fn open_steam_profile(steamid: String) -> Cmd<()> {
    let id: u64 = steamid.parse().map_err(|_| AppError::user("Invalid SteamID."))?;
    let url = format!("https://steamcommunity.com/profiles/{id}");
    #[cfg(windows)]
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn()?;
    Ok(())
}

/// Renders a montage to `<output>/Montages` and adds it to the clip library.
#[tauri::command]
async fn render_montage(app: AppHandle, state: State<'_, AppState>, montage: montage::Montage) -> Cmd<jobs::Clip> {
    montage::validate(&montage).map_err(AppError::user)?;
    let board_dir = state.temp_dir.join("scoreboards");
    if montage.scoreboards.iter().any(|b| !std::path::Path::new(b).starts_with(&board_dir) || !std::path::Path::new(b).is_file()) {
        return Err(AppError::user("Scoreboard image is missing; export again."));
    }
    let ffmpeg = env::find_ffmpeg(&state.roots()).ok_or_else(|| AppError::user("FFmpeg is not installed. Open Settings → CS2 & tools and click Install tools."))?;
    let mut inputs = vec![];
    let mut first_map = String::new();
    for it in &montage.items {
        if let Some(x) = montage.media.iter().find(|x| x.id == it.clip_id) {
            let path = std::path::PathBuf::from(&x.path);
            if !path.is_file() {
                return Err(AppError::user(format!("Media file is missing: {}", x.path)));
            }
            let image = x.kind == "image";
            let has_audio = !image && media::probe(&ffmpeg, &path).map(|p| p.has_audio).unwrap_or(false);
            inputs.push(montage::Input { path, has_audio, image });
            continue;
        }
        let c = clips::get(&state.db, &it.clip_id)?;
        let path = std::path::PathBuf::from(&c.path);
        if !path.is_file() {
            return Err(AppError::user(format!("Clip file is missing: {}", c.path)));
        }
        if first_map.is_empty() {
            first_map = c.map.clone();
        }
        let has_audio = media::probe(&ffmpeg, &path).map(|p| p.has_audio).unwrap_or(false);
        inputs.push(montage::Input { path, has_audio, image: false });
    }
    let music = montage.music.as_ref().map(std::path::PathBuf::from).filter(|p| p.is_file());
    if montage.music.is_some() && music.is_none() {
        return Err(AppError::user("The music file could not be found."));
    }
    let font = ["C:/Windows/Fonts/bahnschrift.ttf", "C:/Windows/Fonts/arialbd.ttf"].iter().map(std::path::PathBuf::from).find(|p| p.is_file());
    let dir = state.settings()?.render.edits_dir();
    std::fs::create_dir_all(&dir)?;
    let stem = clipforge_domain::naming::sanitize(if montage.title.trim().is_empty() { "Montage" } else { montage.title.trim() });
    let out = dir.join(format!("{stem}_{}.mp4", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    let (_, total) = montage::timeline(&montage);
    let mut montage = montage;
    // Cinematic bars become a real wide frame (the area between the bars, no extra zoom), so
    // players do not add side bars around drawn ones (e.g. YouTube on wide phone screens).
    if montage.letterbox && montage.letterbox_mode != "bars" && (montage.width as f64 / montage.height as f64) < 1.9 {
        montage.height = ((montage.height as f64 * 0.78 / 2.0).round() as u32 * 2).max(144);
    }
    let (ff, out2, app2, mm) = (ffmpeg.clone(), out.clone(), app.clone(), montage.clone());
    tauri::async_runtime::spawn_blocking(move || {
        montage::render_montage(&ff, &mm, &inputs, music.as_deref(), font.as_deref(), &out2, &|p| {
            let _ = app2.emit("montage-progress", p);
        })
    })
        .await
        .map_err(|e| AppError::user(e.to_string()))?
        .map_err(AppError::user)?;
    let p = media::probe(&ffmpeg, &out).map_err(AppError::user)?;
    let thumb = out.with_extension("jpg");
    let clip = jobs::Clip {
        id: uuid::Uuid::new_v4().to_string(),
        match_id: String::new(),
        job_id: String::new(),
        path: out.display().to_string(),
        thumbnail: media::thumbnail(&ffmpeg, &out, (total / 3.0).min(5.0), &thumb).then(|| thumb.display().to_string()),
        pov: clipforge_domain::PovKind::User,
        pov_name: if montage.title.trim().is_empty() { "Montage".into() } else { montage.title.trim().to_string() },
        map: first_map,
        round: 0,
        category: "montage".into(),
        weapon: String::new(),
        tags: vec!["montage".into()],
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
    clips::insert(&state.db, &clip)?;
    let _ = app.emit("clip-created", &clip);
    Ok(clip)
}

#[tauri::command]
fn cancel_montage() {
    montage::cancel();
}

#[tauri::command]
fn ai_providers() -> Vec<ai::ProviderInfo> {
    ai::providers()
}

#[tauri::command]
fn ai_set_key(provider: String, key: String) -> Cmd<()> {
    ai::set_key(&provider, &key)
}

#[tauri::command]
async fn ai_list_models(provider: String) -> Cmd<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || ai::list_models(&provider)).await.map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
fn ai_get_config(state: State<AppState>) -> ai::AiConfig {
    ai::load_config(&state.app_data)
}

#[tauri::command]
fn ai_set_config(state: State<AppState>, config: ai::AiConfig) -> Cmd<()> {
    ai::save_config(&state.app_data, &config)
}

#[tauri::command]
async fn ai_suggest(state: State<'_, AppState>, prompt: String) -> Cmd<ai::Suggestion> {
    let dir = state.app_data.clone();
    tauri::async_runtime::spawn_blocking(move || ai::suggest(&dir, &prompt)).await.map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
fn faceit_has_key() -> bool {
    integrations::has_key()
}

#[tauri::command]
fn faceit_set_key(key: String) -> Cmd<()> {
    integrations::set_key(&key)
}

#[tauri::command]
async fn faceit_profile(nickname: String) -> Cmd<integrations::FaceitProfile> {
    tauri::async_runtime::spawn_blocking(move || integrations::profile(&nickname)).await.map_err(|e| AppError::user(e.to_string()))?
}

/// Downloads a FACEIT demo into app data and imports it.
/// Opens the HLTV match page in an in-app window and reads logos, photos, nicks and countries.
#[tauri::command]
async fn hltv_fetch(app: AppHandle, match_id: String, url: String) -> Cmd<()> {
    if !hltv::valid_match_url(&url) {
        return Err(AppError::user("Paste an HLTV match link (https://www.hltv.org/matches/...)."));
    }
    if let Some(w) = app.get_webview_window("hltv") {
        let _ = w.close();
    }
    let handle = app.clone();
    let script = hltv::SCRIPT.replace("__HOST__", hltv::RESULT_HOST);
    tauri::WebviewWindowBuilder::new(&app, "hltv", tauri::WebviewUrl::External(url.parse().map_err(|_| AppError::user("Bad link."))?))
        .title("HLTV")
        .inner_size(1100.0, 800.0)
        .initialization_script(&script)
        .on_navigation(move |u| {
            if u.host_str() == Some(hltv::RESULT_HOST) {
                let raw = u.fragment().unwrap_or_default().to_string();
                let h = handle.clone();
                let mid = match_id.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(w) = h.get_webview_window("hltv") {
                        let _ = w.close();
                    }
                    let h2 = h.clone();
                    let res = tauri::async_runtime::spawn_blocking(move || -> AppResult<usize> {
                        let json = urlencoding_decode(&raw);
                        let r: hltv::HResult = serde_json::from_str(&json).map_err(|e| AppError::user(format!("HLTV page could not be read: {e}")))?;
                        let st = h2.state::<AppState>();
                        let parsed = library::parsed(&st.db, &mid)?;
                        let players: Vec<(u64, String, Option<clipforge_domain::Side>)> = parsed.data.players.iter().map(|p| (p.steamid, p.name.clone(), p.start_side)).collect();
                        let m = hltv::apply(&st.app_data, &mid, &players, &parsed.team_a, &parsed.team_b, &r);
                        Ok(m.names.len())
                    })
                    .await;
                    let msg = match res {
                        Ok(Ok(n)) => serde_json::json!({ "ok": true, "matched": n }),
                        Ok(Err(e)) => serde_json::json!({ "ok": false, "error": e.to_string() }),
                        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
                    };
                    let _ = h.emit("hltv-done", msg);
                });
                return false;
            }
            matches!(u.host_str(), Some(h) if h.ends_with("hltv.org") || h.ends_with("cloudflare.com") || h.ends_with("challenges.cloudflare.com"))
        })
        .build()
        .map_err(|e| AppError::user(format!("Could not open the HLTV window: {e}")))?;
    Ok(())
}

fn urlencoding_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[tauri::command]
fn match_meta(app: AppHandle, match_id: String) -> Cmd<meta::MatchMeta> {
    Ok(meta::load(&app.state::<AppState>().app_data, &match_id))
}

#[tauri::command]
fn faceit_open_room(match_id: String) -> Cmd<()> {
    integrations::open_room(&match_id)
}

#[tauri::command]
async fn faceit_import_downloaded(app: AppHandle, match_id: String) -> Cmd<library::MatchSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let dem = integrations::from_downloads(&match_id, &st.app_data.join("demos").join("faceit"))?;
        library::import(&st.db, &dem)
    })
    .await
    .map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
async fn faceit_download(app: AppHandle, match_id: String) -> Cmd<library::MatchSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let dir = st.app_data.join("demos").join("faceit");
        let id = match_id.clone();
        let last = std::cell::Cell::new(std::time::Instant::now());
        let dem = integrations::download(&match_id, &dir, &|got, total| {
            if last.get().elapsed().as_millis() > 200 || got == total {
                last.set(std::time::Instant::now());
                let _ = app.emit("demo-download", serde_json::json!({ "match_id": id, "got": got, "total": total }));
            }
        })?;
        library::import(&st.db, &dem)
    })
    .await
    .map_err(|e| AppError::user(e.to_string()))?
}

/// Opens Steam's own sign-in page in a separate window (no IPC). Once Steam redirects to the
/// Game history page the window closes and "steam-login-done" is emitted.
#[tauri::command]
async fn steam_login(app: AppHandle) -> Cmd<()> {
    if let Some(w) = app.get_webview_window("steam-login") {
        let _ = w.set_focus();
        return Ok(());
    }
    let url = format!("https://steamcommunity.com/login/home/?goto={}", "%2Fmy%2Fgcpd%2F730%3Ftab%3Dmatchhistorypremier");
    let handle = app.clone();
    tauri::WebviewWindowBuilder::new(&app, "steam-login", tauri::WebviewUrl::External(url.parse().unwrap()))
        .title("Steam")
        .inner_size(980.0, 760.0)
        .on_navigation(move |u| {
            let ok = matches!(u.host_str(), Some("steamcommunity.com") | Some("store.steampowered.com") | Some("login.steampowered.com") | Some("help.steampowered.com") | Some("checkout.steampowered.com"));
            if u.host_str() == Some("steamcommunity.com") && u.path().contains("/gcpd/730") {
                let h = handle.clone();
                let _ = h.emit("steam-login-done", ());
                tauri::async_runtime::spawn(async move {
                    if let Some(w) = h.get_webview_window("steam-login") {
                        let _ = w.close();
                    }
                });
            }
            ok
        })
        .build()
        .map_err(|e| AppError::user(format!("Could not open the Steam window: {e}")))?;
    Ok(())
}

fn steam_cookies(app: &AppHandle) -> AppResult<(String, String)> {
    let w = app.get_webview_window("main").ok_or_else(|| AppError::user("Main window missing."))?;
    let cookies = w.cookies_for_url("https://steamcommunity.com/".parse().unwrap()).map_err(|e| AppError::user(e.to_string()))?;
    let mut sid = String::new();
    let header = cookies
        .iter()
        .inspect(|c| if c.name() == "sessionid" { sid = c.value().to_string() })
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");
    if !cookies.iter().any(|c| c.name() == "steamLoginSecure") {
        return Err(AppError::user("Sign in to Steam first (Integrations → Steam → Sign in)."));
    }
    Ok((header, sid))
}

#[tauri::command]
async fn steam_matches(app: AppHandle, tab: String, continue_token: Option<String>) -> Cmd<steam::SteamHistory> {
    let (cookie, sid) = steam_cookies(&app)?;
    let me = app.state::<AppState>().settings()?.steam_id.and_then(|s| s.parse().ok());
    tauri::async_runtime::spawn_blocking(move || steam::history(&cookie, &sid, &tab, continue_token.as_deref(), me)).await.map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
async fn steam_download(app: AppHandle, url: String) -> Cmd<library::MatchSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let dir = st.app_data.join("demos").join("steam");
        let last = std::cell::Cell::new(std::time::Instant::now());
        let dem = steam::download(&url, &dir, &|got, total| {
            if last.get().elapsed().as_millis() > 200 || got == total {
                last.set(std::time::Instant::now());
                let _ = app.emit("demo-download", serde_json::json!({ "match_id": url, "got": got, "total": total }));
            }
        })?;
        library::import(&st.db, &dem)
    })
    .await
    .map_err(|e| AppError::user(e.to_string()))?
}

#[tauri::command]
async fn steam_logout(app: AppHandle) -> Cmd<()> {
    let w = app.get_webview_window("main").ok_or_else(|| AppError::user("Main window missing."))?;
    for c in w.cookies_for_url("https://steamcommunity.com/".parse().unwrap()).map_err(|e| AppError::user(e.to_string()))? {
        let _ = w.delete_cookie(c);
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct MediaInfo {
    kind: &'static str,
    duration_s: f64,
    has_audio: bool,
}

/// Length and kind of a video or image the user adds to the editor from outside the library.
#[tauri::command]
fn probe_media(state: State<AppState>, path: String) -> Cmd<MediaInfo> {
    let p = std::path::PathBuf::from(&path);
    if !p.is_file() {
        return Err(AppError::user("File not found."));
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ["png", "jpg", "jpeg", "webp", "bmp"].contains(&ext.as_str()) {
        return Ok(MediaInfo { kind: "image", duration_s: 3.0, has_audio: false });
    }
    let ffmpeg = env::find_ffmpeg(&state.roots()).ok_or_else(|| AppError::user("FFmpeg is not installed."))?;
    let pr = media::probe(&ffmpeg, &p).map_err(AppError::user)?;
    Ok(MediaInfo { kind: "video", duration_s: pr.duration_s, has_audio: pr.has_audio })
}

/// Beat/onset times (song seconds) with strength 0…1, for cutting clips to the music.
#[tauri::command]
async fn music_beats(state: State<'_, AppState>, path: String) -> Cmd<Vec<(f64, f64)>> {
    let ffmpeg = env::find_ffmpeg(&state.roots()).ok_or_else(|| AppError::user("FFmpeg is not installed."))?;
    tauri::async_runtime::spawn_blocking(move || beats::analyze(&ffmpeg, std::path::Path::new(&path)))
        .await
        .map_err(|e| AppError::user(e.to_string()))?
        .map_err(AppError::user)
}

/// Stores a scoreboard image rendered by the UI (PNG data URL) for the next montage export.
#[tauri::command]
fn save_scoreboard(state: State<AppState>, data_url: String) -> Cmd<String> {
    use base64::Engine;
    // PNG stills or WebM clips (animated end scenes recorded in the UI).
    let (b64, ext) = if let Some(b) = data_url.strip_prefix("data:image/png;base64,") {
        (b, "png")
    } else if let Some(i) = data_url.find(";base64,").filter(|_| data_url.starts_with("data:video/webm")) {
        (&data_url[i + 8..], "webm")
    } else {
        return Err(AppError::user("End scene must be a PNG or WebM."));
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| AppError::user(e.to_string()))?;
    let magic_ok = if ext == "png" { bytes.starts_with(b"\x89PNG") } else { bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) };
    if bytes.len() > 80 * 1024 * 1024 || !magic_ok {
        return Err(AppError::user("End scene file is invalid."));
    }
    let dir = state.temp_dir.join("scoreboards");
    std::fs::create_dir_all(&dir)?;
    let out = dir.join(format!("{}.{ext}", uuid::Uuid::new_v4()));
    std::fs::write(&out, bytes)?;
    Ok(out.display().to_string())
}

#[tauri::command]
fn local_demos() -> Vec<integrations::LocalDemo> {
    env::cs2_dir().map(|d| integrations::local_demos(&d)).unwrap_or_default()
}

#[tauri::command]
fn match_stats(state: State<AppState>, id: String) -> Cmd<Vec<clipforge_domain::stats::PlayerStats>> {
    Ok(clipforge_domain::stats::compute(&library::match_data(&state.db, &id)?))
}

#[tauri::command]
fn remove_match(state: State<AppState>, id: String) -> Cmd<()> {
    library::remove(&state.db, &id)
}

#[tauri::command]
fn plan_clips_cmd(state: State<AppState>, match_id: String, player: String, plan: PlanSettings) -> Cmd<ClipPlan> {
    let problems = plan.validate();
    if !problems.is_empty() {
        return Err(AppError::user(problems.join("; ")));
    }
    let m = library::match_data(&state.db, &match_id)?;
    let pid: u64 = player.parse().map_err(|_| AppError::user("Invalid player id"))?;
    if m.player(pid).is_none() {
        return Err(AppError::user("That player is not in this match."));
    }
    Ok(plan_clips(&m, pid, &plan))
}

#[tauri::command]
fn start_job(state: State<AppState>, match_id: String, player: String, plan: PlanSettings, render: RenderSettings) -> Cmd<jobs::Job> {
    let pid: u64 = player.parse().map_err(|_| AppError::user("Invalid player id"))?;
    jobs::create(&state, &match_id, jobs::JobRequest { player: pid, plan, render })
}

#[tauri::command]
fn list_jobs(state: State<AppState>) -> Cmd<Vec<jobs::Job>> {
    jobs::list(&state)
}

#[tauri::command]
fn cancel_job(app: AppHandle, state: State<AppState>, id: String) -> Cmd<()> {
    jobs::cancel(&state, &app, &id)
}

#[tauri::command]
fn retry_job(app: AppHandle, state: State<AppState>, id: String) -> Cmd<jobs::Job> {
    jobs::retry(&state, &app, &id)
}

#[tauri::command]
fn remove_job(state: State<AppState>, id: String) -> Cmd<()> {
    jobs::remove(&state, &id)
}

#[tauri::command]
fn list_clips(state: State<AppState>) -> Cmd<Vec<jobs::Clip>> {
    let mut list = clips::list(&state.db)?;
    // Recreate covers that went missing (e.g. deleted together with another clip).
    let ffmpeg = env::find_ffmpeg(&state.roots());
    for c in list.iter_mut().filter(|c| c.status == "completed") {
        let missing = c.thumbnail.as_ref().is_none_or(|t| !std::path::Path::new(t).is_file());
        let video = std::path::PathBuf::from(&c.path);
        if !missing || !video.is_file() {
            continue;
        }
        let Some(ff) = &ffmpeg else { break };
        let thumb = video.with_extension("jpg");
        let at = c.kill_times.first().map(|k| (k - 0.3).max(0.0)).unwrap_or(c.duration_s / 3.0);
        if media::thumbnail(ff, &video, at, &thumb) {
            c.thumbnail = Some(thumb.display().to_string());
            let _ = clips::insert(&state.db, c);
        }
    }
    Ok(list)
}

#[tauri::command]
fn rename_clip(state: State<AppState>, id: String, name: String) -> Cmd<jobs::Clip> {
    clips::rename(&state.db, &id, &name)
}

#[tauri::command]
fn delete_clips(state: State<AppState>, ids: Vec<String>) -> Cmd<()> {
    clips::delete(&state.db, &ids)
}

#[tauri::command]
async fn trim_clip(app: AppHandle, id: String, start_s: f64, end_s: f64) -> Cmd<jobs::Clip> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let ffmpeg = env::find_ffmpeg(&st.roots()).ok_or_else(|| AppError::user("FFmpeg is not installed."))?;
        let dir = st.settings()?.render.edits_dir();
        clips::trim(&st.db, &ffmpeg, &id, start_s, end_s, &dir)
    })
    .await
    .map_err(|e| AppError::user(e.to_string()))?
}

/// Opens a folder (created if missing) in Explorer. Only absolute directories are accepted.
#[tauri::command]
fn open_folder(path: String) -> Cmd<()> {
    let p = PathBuf::from(path.trim());
    if !p.is_absolute() {
        return Err(AppError::user("Not a folder."));
    }
    std::fs::create_dir_all(&p)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe").raw_arg(format!("\"{}\"", p.display().to_string().replace('/', "\\"))).spawn()?;
    }
    Ok(())
}

#[tauri::command]
fn reveal_clip(state: State<AppState>, id: String) -> Cmd<()> {
    clips::reveal(&state.db, &id)
}

fn init_logging(dir: &std::path::Path) {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};
    let file = tracing_appender::rolling::daily(dir, "clipforge.log");
    let _ = tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(fmt::layer().json().with_writer(file))
        .try_init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_data = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            init_logging(&app.path().app_log_dir().unwrap_or_else(|_| app_data.join("logs")));
            // The installer's "install the required tools" box leaves this flag.
            let flag = app_data.join("install-tools.flag");
            if flag.is_file() {
                let (handle, tools_dir, roots) = (app.handle().clone(), app_data.join("tools"), env::tool_roots(&app_data, None));
                std::thread::spawn(move || {
                    let mut which = vec![];
                    if env::find_hlae(&roots).is_none() {
                        which.push("hlae");
                    }
                    if env::find_ffmpeg(&roots).is_none() {
                        which.push("ffmpeg");
                    }
                    let _ = handle.emit("tools-auto-install", true);
                    let ok = tools::install(&handle, &tools_dir, &which).is_ok();
                    if ok {
                        let _ = std::fs::remove_file(&flag);
                    }
                    let _ = handle.emit("tools-auto-install", false);
                });
            }
            // A crash mid-recording leaves the user's CS2 settings locked; put them back now.
            if let Some(cs2_exe) = env::cs2_exe() {
                if !env::cs2_running() {
                    clipforge_cs2::recover_pending_backup(&clipforge_cs2::Tools { hlae: Default::default(), ffmpeg: Default::default(), cs2_exe, steam_dir: env::steam_path() });
                }
            }
            let videos = app.path().video_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| app_data.display().to_string());
            let state = AppState {
                db: db::Db::open(&app_data.join("clipforge.db"))?,
                queue: jobs::Queue::default(),
                temp_dir: app_data.join("capture"),
                resources: app.path().resource_dir().ok(),
                app_data,
                videos_dir: videos,
                settings_cache: Mutex::new(None),
            };
            jobs::recover(&state)?;
            app.manage(state);
            jobs::spawn_worker(app.handle().clone());
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            map_image,
            match_stats,
            ai_providers,
            ai_set_key,
            ai_list_models,
            ai_get_config,
            ai_set_config,
            ai_suggest,
            faceit_has_key,
            faceit_set_key,
            faceit_profile,
            faceit_download,
            faceit_open_room,
            hltv_fetch,
            match_meta,
            faceit_import_downloaded,
            local_demos,
            save_scoreboard,
            probe_media,
            music_beats,
            steam_login,
            steam_matches,
            steam_download,
            steam_logout,
            render_montage,
            cancel_montage,
            open_steam_profile,
            steam_avatars,
            get_settings,
            save_settings,
            environment_status,
            install_tools,
            import_demos,
            list_matches,
            get_match,
            remove_match,
            plan_clips_cmd,
            start_job,
            list_jobs,
            cancel_job,
            retry_job,
            remove_job,
            list_clips,
            rename_clip,
            delete_clips,
            trim_clip,
            open_folder,
            reveal_clip
        ])
        .run(tauri::generate_context!())
        .expect("error while running CS2 ClipForge");
}

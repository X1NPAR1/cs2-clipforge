//! CS2 playback + capture driver (HLAE / AfxHookSource2).
//!
//! Safety model (see docs/adr/0003-capture-hlae.md):
//! * CS2 is always launched with `-insecure` and `+sv_lan 1` and only ever runs `playdemo`.
//! * Launch is refused while any cs2.exe is running (never touches an online session).
//! * The session is closed with `quit` after the last segment; the user never plays in it.
//! * Only `cfg/clipforge_*.cfg` files are written into the game folder and they are removed afterwards.

pub mod background;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const INSECURE_ARGS: &[&str] = &["-insecure", "+sv_lan", "1"];

#[derive(Debug, thiserror::Error)]
pub enum Cs2Error {
    #[error("Counter-Strike 2 is already running. Close it before recording — ClipForge only records in its own offline session.")]
    AlreadyRunning,
    #[error("{0} was not found")]
    Missing(&'static str),
    #[error("could not prepare the recording session: {0}")]
    Io(#[from] std::io::Error),
    #[error("CS2 did not finish recording within {0:?}")]
    Timeout(Duration),
    #[error("HLAE failed to start CS2 (exit code {0:?})")]
    LaunchFailed(Option<i32>),
    #[error("recording was cancelled")]
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct Tools {
    pub hlae: PathBuf,
    pub ffmpeg: PathBuf,
    pub cs2_exe: PathBuf,
    /// Steam root, used to find `userdata/*/730/local/cfg` for config backup.
    pub steam_dir: Option<PathBuf>,
}

impl Tools {
    /// Folders holding the user's CS2 convar/key files.
    pub fn user_cfg_dirs(&self) -> Vec<PathBuf> {
        let mut v = vec![self.cs2_cfg_dir()];
        if let Some(steam) = &self.steam_dir {
            if let Ok(rd) = std::fs::read_dir(steam.join("userdata")) {
                v.extend(rd.flatten().map(|e| e.path().join("730/local/cfg")).filter(|p| p.is_dir()));
            }
        }
        v
    }

    pub fn cs2_cfg_dir(&self) -> PathBuf {
        // .../game/bin/win64/cs2.exe -> .../game/csgo/cfg
        self.cs2_exe.parent().and_then(Path::parent).and_then(Path::parent).map(|g| g.join("csgo/cfg")).unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct Segment {
    /// Unique folder name for this segment's raw output.
    pub name: String,
    /// Value passed to `spec_player` (player slot / name).
    pub spec_target: String,
    pub start_tick: i32,
    pub end_tick: i32,
    /// The POV player's own crosshair code from the demo (applied when no fixed code is set).
    pub crosshair: Option<String>,
    /// Camera cuts while recording: (tick, spec target, that player's crosshair code).
    pub switches: Vec<(i32, String, Option<String>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Killfeed {
    Hidden,
    Normal,
    /// Notices stay on screen for the whole clip instead of fading after a few seconds.
    Persistent,
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub demo: PathBuf,
    pub out_dir: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub show_hud: bool,
    /// Spectator X-ray (see players through walls) while recording.
    pub xray: bool,
    pub killfeed: Killfeed,
    /// When set, the kill feed only lists this player's kills (the highlighted player).
    pub killfeed_player: Option<u64>,
    pub audio: bool,
    /// Keep CS2 behind other windows and mute it on the speakers while recording.
    pub background: bool,
    pub tick_rate: f64,
    /// Validated `CSGO-…` share code applied to every POV; `None` keeps CS2's crosshair.
    pub crosshair_code: Option<String>,
    pub segments: Vec<Segment>,
}

/// Arguments passed to HLAE. Kept as a vector (no shell interpolation).
pub fn hlae_args(tools: &Tools, cfg: &SessionConfig, session_id: &str) -> Vec<String> {
    let hook = tools.hlae.parent().unwrap_or(Path::new(".")).join("x64").join("AfxHookSource2.dll");
    let mut game: Vec<String> = INSECURE_ARGS.iter().map(|s| s.to_string()).collect();
    game.extend(
        [
            "-novid",
            "-sw",
            "-noborder",
            "-width",
            &cfg.width.to_string(),
            "-height",
            &cfg.height.to_string(),
            "+exec",
            &format!("clipforge_{session_id}_init"),
        ]
        .map(String::from),
    );
    assert_insecure(&game);
    vec![
        "-noGui".into(),
        "-autoStart".into(),
        "-noConfig".into(),
        "-afxDisableSteamStorage".into(),
        "-customLoader".into(),
        "-hookDllPath".into(),
        hook.display().to_string(),
        "-programPath".into(),
        tools.cs2_exe.display().to_string(),
        "-cmdLine".into(),
        game.join(" "),
    ]
}

/// Hard guard: a game command line without `-insecure` must never be produced.
pub fn assert_insecure(game_args: &[String]) {
    assert!(game_args.iter().any(|a| a == "-insecure"), "refusing to launch CS2 without -insecure");
    assert!(!game_args.iter().any(|a| a.starts_with("+connect") || a == "connect"), "refusing to connect to a server");
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}

/// HUD and kill-feed convars. HUD off keeps the crosshair (`cl_drawhud 0` would hide it too):
/// `cl_draw_only_deathnotices` leaves just the kill feed, which can itself be hidden.
/// Kill-feed lifetime and per-player filtering use HLAE's `mirv_deathmsg`.
fn hud_commands(cfg: &SessionConfig) -> String {
    let mut c = vec![if cfg.show_hud { "cl_drawhud 1; cl_draw_only_deathnotices 0; hud_showtargetid 1" } else { "cl_drawhud 1; cl_draw_only_deathnotices 1; hud_showtargetid 0" }.to_string()];
    c.push(format!("spec_show_xray {}", u8::from(cfg.xray)));
    c.push(format!("cl_drawhud_force_deathnotices {}", if cfg.killfeed == Killfeed::Hidden { -1 } else { 1 }));
    if cfg.killfeed != Killfeed::Hidden {
        c.push("mirv_deathmsg filter clear".into());
        if let Some(sid) = cfg.killfeed_player {
            c.push(format!("mirv_deathmsg filter add attackerMatch=!x{sid} block=1"));
        }
        c.push(format!("mirv_deathmsg lifetime {}", if cfg.killfeed == Killfeed::Persistent { "999" } else { "default" }));
    }
    c.join("; ")
}

/// Builds the init cfg and one cfg per segment. Each segment cfg resets `mirv_cmd`,
/// seeks before the segment, locks the camera, records, then chains to the next cfg.
pub fn build_cfgs(cfg: &SessionConfig, session_id: &str) -> Vec<(String, String)> {
    let mut files = vec![];
    let sec = |s: f64| (s * cfg.tick_rate).round() as i32;
    let hud = hud_commands(cfg);
    let ffmpeg_out = |name: &str| cfg.out_dir.join(name).join("video.mp4").display().to_string().replace('\\', "/");

    let init = [
        "sv_cheats 1".to_string(),
        "cl_hud_telemetry_frametime_show 0".into(),
        "cl_hud_telemetry_net_misdelivery_show 0".into(),
        "cl_hud_telemetry_ping_show 0".into(),
        "cl_hud_telemetry_serverrecvmargin_graph_show 0".into(),
        "r_show_build_info 0".into(),
        "cl_trueview_show_status 0".into(),
        // Record at full speed and with sound even when the window is not focused.
        "engine_no_focus_sleep 0".into(),
        "snd_mute_losefocus 0".into(),
        "mirv_streams record screen enabled 1".into(),
        format!("mirv_streams record startMovieWav {}", u8::from(cfg.audio)),
        format!("mirv_streams record fps {}", cfg.fps),
        format!(
            "mirv_streams settings add ffmpeg clipforge \"-c:v libx264 -preset veryfast -crf 16 -pix_fmt yuv420p {{QUOTE}}{{AFX_STREAM_PATH}}/video.mp4{{QUOTE}}\""
        ),
        "mirv_streams record screen settings clipforge".into(),
        "mirv_cmd clear".into(),
        // `demoui` toggles the demo playback bar, which is visible by default after playdemo.
        format!("mirv_cmd addAtTick 128 \"demoui; exec clipforge_{session_id}_0\""),
        // Inside a cfg the path can be quoted safely (no command-line escaping involved).
        format!("playdemo {}", quote(&cfg.demo.display().to_string().replace('\\', "/"))),
    ];
    let _ = ffmpeg_out;
    files.push((format!("clipforge_{session_id}_init.cfg"), init.join("\n")));

    for (i, s) in cfg.segments.iter().enumerate() {
        let seek = (s.start_tick - sec(2.0)).max(130);
        // A fixed code from Settings wins; otherwise the POV player's own code read from the demo
        // is applied explicitly (the observer-crosshair sync is unreliable in GOTV demos). Without
        // either, CS2's observer crosshair shows whatever the demo provides.
        let xhair_for = |own: Option<&str>| match cfg.crosshair_code.as_deref().or(own) {
            // Demo playback ignores crosshair settings: the game's is hidden and the app draws the
            // fixed one on the video.
            Some(_) if cfg.crosshair_code.is_some() => "; crosshair 0; cl_show_observer_crosshair 0".to_string(),
            Some(c) => format!("; crosshair 1; cl_show_observer_crosshair 0; apply_crosshair_code {}", c.replace(['"', ';', ' '], "")),
            None => "; crosshair 1; cl_show_observer_crosshair 2".to_string(),
        };
        let xhair = xhair_for(s.crosshair.as_deref());
        let lock = format!("spec_mode 1; spec_player {}; {hud}{xhair}", quote(&s.spec_target));
        let next = if i + 1 < cfg.segments.len() { format!("exec clipforge_{session_id}_{}", i + 1) } else { "quit".into() };
        let name = cfg.out_dir.join(&s.name).display().to_string().replace('\\', "/");
        let lines = [
            "mirv_cmd clear".to_string(),
            format!("mirv_streams record name {}", quote(&name)),
            format!("mirv_cmd addAtTick {} \"{}\"", seek + 16, lock),
            format!("mirv_cmd addAtTick {} \"{}\"", (s.start_tick - 8).max(seek + 20), lock),
            format!("mirv_cmd addAtTick {} \"mirv_streams record start\"", s.start_tick),
            // Director cuts during the take (full-match recording).
            s.switches
                .iter()
                .filter(|(t, _, _)| *t > s.start_tick && *t < s.end_tick)
                .map(|(t, who, own)| format!("mirv_cmd addAtTick {t} \"spec_mode 1; spec_player {}{}\"", quote(who), xhair_for(own.as_deref())))
                .collect::<Vec<_>>()
                .join("
"),
            format!("mirv_cmd addAtTick {} \"mirv_streams record end\"", s.end_tick),
            format!("mirv_cmd addAtTick {} \"{}\"", s.end_tick + 8, next),
            format!("demo_gototick {seek}"),
        ];
        files.push((format!("clipforge_{session_id}_{i}.cfg"), lines.join("\n")));
    }
    files
}

/// Writes `<hlae>/ffmpeg/ffmpeg.ini` so HLAE uses our FFmpeg build.
pub fn configure_hlae_ffmpeg(tools: &Tools) -> std::io::Result<()> {
    let dir = tools.hlae.parent().unwrap_or(Path::new(".")).join("ffmpeg");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("ffmpeg.ini"), format!("[Ffmpeg]\r\nPath={}\r\n", tools.ffmpeg.display()))
}

/// Copies the user's `cs2_user_*.vcfg` files before a session and restores them afterwards,
/// so convars changed for recording (HUD, x-ray, …) never leak into normal play.
/// Every file CS2 persists player settings in: convars, binds, crosshair, video/resolution.
fn is_user_setting(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !n.starts_with("clipforge_") && (n.starts_with("cs2_") || n.ends_with(".vcfg") || n == "video.txt" || n == "videodefaults.txt")
}

/// Stable backup location that survives an app crash; a leftover `pending` marker means the
/// previous session never restored, so it is restored before anything else touches the files.
fn backup_root() -> PathBuf {
    std::env::temp_dir().join("clipforge-cfg-backup")
}

fn set_readonly(p: &Path, ro: bool) {
    if let Ok(m) = std::fs::metadata(p) {
        let mut perm = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(ro);
        let _ = std::fs::set_permissions(p, perm);
    }
}

/// Puts every backed-up file back (writable again) and removes setting files CS2 created
/// during the session.
fn restore_dir(dir: &Path, saved: &Path) -> std::io::Result<()> {
    let names: std::collections::HashSet<_> = std::fs::read_dir(saved)?.flatten().map(|e| e.file_name()).collect();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name();
            if is_user_setting(&n.to_string_lossy()) {
                set_readonly(&e.path(), false);
                if !names.contains(&n) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
    for n in &names {
        let orig = dir.join(n);
        set_readonly(&orig, false);
        std::fs::copy(saved.join(n), &orig)?;
    }
    Ok(())
}

pub fn recover_pending_backup(tools: &Tools) {
    background::unmute_saved();
    let root = backup_root();
    if !root.join("pending").is_file() {
        return;
    }
    let ok = tools.user_cfg_dirs().iter().enumerate().all(|(i, d)| {
        let saved = root.join(i.to_string());
        !saved.is_dir() || restore_dir(d, &saved).is_ok()
    });
    if ok {
        let _ = std::fs::remove_file(root.join("pending"));
    }
}

/// Snapshot of the user's CS2 settings taken before a session. The files are made read-only
/// while recording, so CS2 cannot save the recording convars and Steam Cloud never receives
/// them; afterwards everything is put back exactly as it was.
pub struct UserConfigBackup {
    dir: PathBuf,
    saved: PathBuf,
}

impl UserConfigBackup {
    pub fn take(cfg_dir: &Path, backup_dir: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(backup_dir)?;
        let mut files = vec![];
        if let Ok(rd) = std::fs::read_dir(cfg_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if is_user_setting(&name) && e.path().is_file() {
                    std::fs::copy(e.path(), backup_dir.join(&name))?;
                    files.push(e.path());
                }
            }
        }
        for f in &files {
            set_readonly(f, true);
        }
        Ok(Self { dir: cfg_dir.to_path_buf(), saved: backup_dir.to_path_buf() })
    }

    pub fn restore(&self) -> std::io::Result<()> {
        restore_dir(&self.dir, &self.saved)
    }
}

pub fn cs2_running() -> bool {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    sys.processes().values().any(|p| p.name().eq_ignore_ascii_case("cs2.exe"))
}

fn cs2_pid() -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    sys.processes().values().find(|p| p.name().eq_ignore_ascii_case("cs2.exe")).map(|p| p.pid().as_u32())
}

fn kill_cs2() {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    for p in sys.processes().values().filter(|p| p.name().eq_ignore_ascii_case("cs2.exe")) {
        p.kill();
    }
}

/// Runs a full recording session. Blocks until CS2 quits, times out, or `cancel()` returns true.
pub fn record(tools: &Tools, cfg: &SessionConfig, session_id: &str, cancel: &dyn Fn() -> bool) -> Result<(), Cs2Error> {
    for (p, what) in [(&tools.hlae, "HLAE"), (&tools.ffmpeg, "FFmpeg"), (&tools.cs2_exe, "Counter-Strike 2")] {
        if !p.is_file() {
            return Err(Cs2Error::Missing(what));
        }
    }
    if cs2_running() {
        return Err(Cs2Error::AlreadyRunning);
    }
    configure_hlae_ffmpeg(tools)?;
    std::fs::create_dir_all(&cfg.out_dir)?;
    recover_pending_backup(tools);
    let cfg_dir = tools.cs2_cfg_dir();
    let root = backup_root();
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("pending"), "")?;
    let backups = tools
        .user_cfg_dirs()
        .iter()
        .enumerate()
        .map(|(i, d)| UserConfigBackup::take(d, &root.join(i.to_string())))
        .collect::<std::io::Result<Vec<_>>>();
    let backups = match backups {
        Ok(b) => b,
        Err(e) => {
            recover_pending_backup(tools);
            return Err(e.into());
        }
    };
    let files = build_cfgs(cfg, session_id);
    for (name, body) in &files {
        std::fs::write(cfg_dir.join(name), body)?;
    }
    let cleanup = || {
        // The recording CS2 (-insecure) never stays open, and must be gone before the
        // settings are put back or it could overwrite them on exit.
        kill_cs2();
        let t = Instant::now();
        while cs2_running() && t.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(300));
        }
        background::unmute_saved();
        for (name, _) in &files {
            let _ = std::fs::remove_file(cfg_dir.join(name));
        }
        if backups.iter().all(|b| b.restore().is_ok()) {
            let _ = std::fs::remove_file(root.join("pending"));
        }
    };

    let status = Command::new(&tools.hlae).args(hlae_args(tools, cfg, session_id)).status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            cleanup();
            return Err(Cs2Error::LaunchFailed(s.code()));
        }
        Err(e) => {
            cleanup();
            return Err(e.into());
        }
    }

    // Budget: load time + real-time playback of all segments (+ seeks) with generous slack.
    let footage: f64 = cfg.segments.iter().map(|s| (s.end_tick - s.start_tick) as f64 / cfg.tick_rate + 6.0).sum();
    let timeout = Duration::from_secs_f64(150.0 + footage * 4.0);
    let t0 = Instant::now();
    let mut seen = false;
    let user_window = background::foreground();
    let (mut hidden, mut muted) = (false, false);
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let running = cs2_running();
        seen |= running;
        if cfg.background && running && !(hidden && muted) {
            if let Some(pid) = cs2_pid() {
                // CS2 raises itself again while loading; keep pushing it back for a while.
                hidden = background::send_to_back(pid, user_window) && t0.elapsed() > Duration::from_secs(25);
                muted = muted || background::mute(pid);
            }
        }
        if seen && !running {
            break;
        }
        if cancel() {
            kill_cs2();
            cleanup();
            return Err(Cs2Error::Cancelled);
        }
        if t0.elapsed() > timeout {
            kill_cs2();
            cleanup();
            return Err(Cs2Error::Timeout(timeout));
        }
    }
    cleanup();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> SessionConfig {
        SessionConfig {
            demo: "C:/d/m.dem".into(),
            out_dir: "C:/out".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            show_hud: false,
            xray: false,
            killfeed: Killfeed::Persistent,
            killfeed_player: Some(76561198000000001),
            audio: true,
            background: true,
            tick_rate: 64.0,
            crosshair_code: None,
            segments: vec![
                Segment { name: "a".into(), spec_target: "5".into(), start_tick: 5000, end_tick: 5600, crosshair: None, switches: vec![] },
                Segment { name: "b".into(), spec_target: "7".into(), start_tick: 4900, end_tick: 5300, crosshair: Some("CSGO-AAAAA-BBBBB-CCCCC-DDDDD-EEEEE".into()), switches: vec![(5000, "9".into(), None)] },
            ],
        }
    }

    #[test]
    fn launch_args_are_insecure_and_offline() {
        let t = Tools { hlae: "C:/h/HLAE.exe".into(), ffmpeg: "C:/f/ffmpeg.exe".into(), cs2_exe: "C:/cs/game/bin/win64/cs2.exe".into(), steam_dir: None };
        let a = hlae_args(&t, &cfg(), "x");
        let cmd = a.last().unwrap();
        assert!(cmd.starts_with("-insecure +sv_lan 1"));
        assert!(cmd.contains("+exec clipforge_x_init"));
        assert!(!cmd.contains("connect"));
        assert_eq!(t.cs2_cfg_dir(), PathBuf::from("C:/cs/game/csgo/cfg"));
    }

    #[test]
    #[should_panic(expected = "without -insecure")]
    fn guard_rejects_secure_launch() {
        assert_insecure(&["-novid".to_string()]);
    }

    #[test]
    fn cfgs_chain_segments_and_toggle_hud() {
        let f = build_cfgs(&cfg(), "x");
        assert_eq!(f.len(), 3);
        assert!(f[0].1.contains("exec clipforge_x_0") && f[0].1.contains("playdemo \"C:/d/m.dem\""));
        assert!(f[1].1.contains("exec clipforge_x_1") && f[1].1.contains("cl_draw_only_deathnotices 1") && f[1].1.contains("spec_player \"5\""));
        assert!(f[2].1.contains("quit") && f[2].1.contains("demo_gototick 4772"));
        let mut c = cfg();
        c.show_hud = true;
        assert!(build_cfgs(&c, "x")[1].1.contains("cl_draw_only_deathnotices 0"));
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    #[test]
    fn backup_locks_and_restores_exactly() {
        let base = std::env::temp_dir().join(format!("cf-bk-{}", std::process::id()));
        let (dir, saved) = (base.join("cfg"), base.join("saved"));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, b) in [("cs2_user_convars_0_slot0.vcfg", "crosshair true"), ("cs2_user_convars_0_slot0.vcfg_lastclouded", "crosshair true"), ("cs2_video.txt", "1280"), ("autoexec.cfg", "mine")] {
            std::fs::write(dir.join(n), b).unwrap();
        }
        let b = UserConfigBackup::take(&dir, &saved).unwrap();
        assert!(std::fs::metadata(dir.join("cs2_video.txt")).unwrap().permissions().readonly());
        assert!(std::fs::write(dir.join("cs2_user_convars_0_slot0.vcfg"), "crosshair false").is_err());
        std::fs::write(dir.join("cs2_user_keys_0_slot9.vcfg"), "new").unwrap();
        b.restore().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("cs2_user_convars_0_slot0.vcfg")).unwrap(), "crosshair true");
        assert!(!std::fs::metadata(dir.join("cs2_video.txt")).unwrap().permissions().readonly());
        assert!(!dir.join("cs2_user_keys_0_slot9.vcfg").exists());
        assert_eq!(std::fs::read_to_string(dir.join("autoexec.cfg")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&base);
    }
}

//! Feasibility spike: spike <demo> <out_dir> <hud 0|1> <name:target:start:end>...
use clipforge_cs2::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let tools = Tools {
        hlae: "F:/clipforge/tools/hlae/HLAE.exe".into(),
        ffmpeg: "F:/clipforge/tools/ffmpeg/bin/ffmpeg.exe".into(),
        cs2_exe: "D:/SteamLibrary/steamapps/common/Counter-Strike Global Offensive/game/bin/win64/cs2.exe".into(),
        steam_dir: Some("F:/steam".into()),
    };
    let segments = a[4..].iter().map(|s| { let p: Vec<&str> = s.split(':').collect(); Segment { name: p[0].into(), spec_target: p[1].into(), start_tick: p[2].parse().unwrap(), end_tick: p[3].parse().unwrap(), crosshair: p.get(4).map(|c| c.to_string()), switches: vec![] } }).collect();
    let cfg = SessionConfig { demo: a[1].clone().into(), out_dir: a[2].clone().into(), width: 1920, height: 1080, fps: 60, show_hud: a[3] == "1", xray: false, killfeed: clipforge_cs2::Killfeed::Persistent, killfeed_player: None, audio: true, background: std::env::var("XH_BG").is_ok(), tick_rate: 64.0, crosshair_code: std::env::var("XH_CODE").ok(), segments };
    let t = std::time::Instant::now();
    let r = record(&tools, &cfg, "spike", &|| false);
    println!("result {:?} in {:?}", r, t.elapsed());
}

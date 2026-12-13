use clipforge_demo::{DemoParser, DemoParser2};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let d = DemoParser2.parse(std::path::Path::new(&path)).unwrap();
    let m = &d.data;
    for p in &m.players {
        for s in clipforge_domain::detect_sequences(m, p.steamid, 8.0).iter().filter(|s| s.kills.len() >= 3) {
            let uid = |id: u64| d.slots.iter().find(|x| x.steamid == id).and_then(|x| x.user_id);
            println!("{} (uid {:?}) R{} {:?} death {:?}", p.name, uid(p.steamid), s.round, s.kind, s.player_death_tick);
            for k in &s.kills { println!("   tick {} -> {} (uid {:?}) {} hs={}", k.tick, k.victim_name, uid(k.victim), k.weapon, k.headshot); }
        }
    }
}

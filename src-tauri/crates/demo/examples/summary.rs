use clipforge_demo::{DemoParser, DemoParser2};
fn main() {
    for path in std::env::args().skip(1) {
        let d = DemoParser2.parse(std::path::Path::new(&path)).unwrap();
        let m = &d.data;
        println!("{} vs {} | {} | {} | rounds {} | kills {} | start {} | {} ms | score {:?}", d.team_a, d.team_b, path.rsplit('/').next().unwrap(), m.map, m.rounds.len(), m.kills.len(), d.match_start_tick, d.parse_ms, d.score_ct_first_half_side);
        for p in &m.players { let s = d.slots.iter().find(|s| s.steamid == p.steamid); println!("  {:<14} {:?} K{} D{} HS{} slot {:?}", p.name, p.start_side, p.kills, p.deaths, p.headshot_kills, s.map(|s|(s.entity_id, s.user_id))); }
        let seqs = clipforge_domain::detect_sequences(m, m.players.iter().max_by_key(|p| p.kills).unwrap().steamid, 8.0);
        for s in seqs.iter().filter(|s| s.kills.len() >= 3) { println!("  R{} {:?} ticks {:?} tags {:?}", s.round, s.kind, s.kills.iter().map(|k| k.tick).collect::<Vec<_>>(), s.tags.iter().map(|t| &t.tag).collect::<Vec<_>>()); }
    }
}

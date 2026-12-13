use ahash::AHashMap;
use parser::first_pass::parser_settings::{create_mmap, ParserInputs, rm_user_friendly_names};
use parser::parse_demo::{Parser, ParsingMode};
use parser::second_pass::parser_settings::create_huffman_lookup_table;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mmap = create_mmap(path.clone()).unwrap();
    let huf = create_huffman_lookup_table();
    let pp = rm_user_friendly_names(&vec!["team_num".to_string()]).unwrap();
    let op = rm_user_friendly_names(&vec!["total_rounds_played".to_string()]).unwrap();
    let mut names = AHashMap::default();
    names.insert(pp[0].clone(), "team_num".to_string());
    names.insert(op[0].clone(), "total_rounds_played".to_string());
    let t = std::time::Instant::now();
    let s = ParserInputs { real_name_to_og_name: names, wanted_players: vec![], wanted_player_props: pp, wanted_other_props: op,
        wanted_events: vec!["player_death".into(),"round_end".into(),"round_freeze_end".into(),"round_start".into()],
        wanted_prop_states: AHashMap::default(), parse_ents: true, wanted_ticks: vec![], parse_projectiles: false, parse_grenades: false,
        parse_weapons: false, vector_props_as_lists: false, only_header: false, list_props: false, only_convars: false,
        huffman_lookup_table: &huf, order_by_steamid: false, fallback_bytes: None };
    let mut p = Parser::new(s, ParsingMode::Normal);
    let out = p.parse_demo(&mmap).unwrap();
    println!("parsed in {:?}; events {}", t.elapsed(), out.game_events.len());
    println!("header {:?}", out.header);
    for name in ["player_death","round_end","round_freeze_end","round_start"] {
        if let Some(e) = out.game_events.iter().find(|e| e.name == name) { println!("{name}: {:?}", e); }
    }
    println!("players {:?}", out.player_md.iter().take(2).collect::<Vec<_>>());
}

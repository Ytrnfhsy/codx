//! The rotation's next map is built aside while a match is on: the island's routes take
//! seconds, and built in the match change they stopped the server (every player froze).

use std::time::{Duration, Instant};
use toon_server::config::{RotationEntry, ServerConfig};
use toon_server::game::Game;
use toon_shared::map::MapId;
use toon_shared::Mode;

#[test]
fn the_island_is_built_while_the_match_before_it_is_on() {
    let entry = |map: &str, mode: &str| RotationEntry {
        map: map.into(),
        mode: mode.into(),
    };
    let cfg = ServerConfig {
        rotation: vec![
            entry("depot", "tdm"),
            entry("market", "sab"),
            entry("island", "br"),
        ],
        data_dir: std::env::temp_dir()
            .join("tw-next-map")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    assert_eq!(g.map.id, MapId::Depot);
    // depot → market: built aside too (small, but the same way)
    g.start_match();
    assert_eq!(g.next_built().map(|b| b.0), Some(MapId::Market));
    wait_built(&g);
    g.next_map();
    assert_eq!((g.map.id, g.mode), (MapId::Market, Mode::Sab));
    assert_eq!(g.next_built(), None);
    // market → island: neither the map now nor the one kept from before
    g.start_match();
    assert_eq!(g.next_built().map(|b| b.0), Some(MapId::Island));
    wait_built(&g);
    let t = Instant::now();
    g.next_map();
    let took = t.elapsed();
    assert_eq!((g.map.id, g.mode), (MapId::Island, Mode::Br));
    assert!(g.map.terrain.is_some());
    eprintln!("the island taken from aside in {took:?}");
    // (built here, its routes alone take seconds; taken from aside, a few milliseconds
    // of the world reset — debug builds are much slower)
    assert!(took < Duration::from_millis(500), "{took:?}");
    // island → depot: only the map just before (market) is kept, so depot is built aside
    g.start_match();
    assert_eq!(g.next_built().map(|b| b.0), Some(MapId::Depot));
}

fn wait_built(g: &Game) {
    let t = Instant::now();
    while !g.next_built().is_some_and(|b| b.1) {
        assert!(t.elapsed() < Duration::from_secs(120), "never built");
        std::thread::sleep(Duration::from_millis(20));
    }
}

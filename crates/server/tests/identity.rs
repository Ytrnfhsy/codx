//! A player's secret: records are kept under its SHA-256, those under an installation's
//! old number move there, and the secret itself goes nowhere: not to other players, not
//! into the log, the admin's pages or any file.

use toon_server::config::ServerConfig;
use toon_server::game::{identity, Game};
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::protocol::C2S;
use toon_shared::{Mode, Team};

const SECRET: [u8; 16] = [
    0x5a, 0x17, 0xc3, 0x09, 0xe1, 0x44, 0x7b, 0x92, 0x0d, 0xaf, 0x63, 0x38, 0xb5, 0x21, 0xfe, 0x70,
];
const LEGACY: u64 = 0x1234_5678_9abc_def0;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn the_identity_is_a_one_way_hash_of_the_secret() {
    let id = identity(SECRET).unwrap();
    assert!(id.starts_with('@') && id.len() == 33);
    assert!(!id.contains(&hex(&SECRET)));
    assert_eq!(identity(SECRET), Some(id.clone()));
    let mut other = SECRET;
    other[0] ^= 1;
    assert_ne!(identity(other), Some(id));
    assert_eq!(identity([0; 16]), None);
}

#[test]
fn records_move_to_the_secret_and_the_secret_goes_nowhere() {
    let dir = std::env::temp_dir().join(format!("tw-identity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cfg = ServerConfig {
        ready_check: false,
        bots: 2,
        data_dir: dir.to_string_lossy().into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.change_map(MapId::Depot, Mode::Tdm);
    // what an older server kept under the installation's number
    let old = format!("#{LEGACY:016x}");
    g.registry.join(&old, "Старий", "10.0.0.1");
    g.registry.fight(&old).kills = 41;
    let me = g
        .connect(
            "127.0.0.1:5600".parse().unwrap(),
            "Гравець",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.set_identity(me, LEGACY, SECRET);
    let ident = identity(SECRET).unwrap();
    assert_eq!(g.p(me).unwrap().stats_key(), ident);
    assert_eq!(g.registry.fight(&ident).kills, 41, "records moved over");
    assert!(!g.registry.players.contains_key(&old));
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(
        me,
        C2S::Chat {
            text: "привіт".into(),
            team_only: false,
        },
    );
    // a while of play, everything sent to anybody looked at
    let raw = SECRET;
    let text = hex(&SECRET);
    let mut sent = Vec::new();
    for _ in 0..(5.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        for (_, m, _) in g.outbox.drain(..) {
            sent.push(toon_shared::net::encode(&m));
        }
        for id in g.ids() {
            sent.push(toon_shared::net::encode(&g.snapshot_for(id)));
        }
    }
    let contains = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
    for bytes in &sent {
        assert!(!contains(bytes, &raw), "the secret went to a client");
        assert!(!contains(bytes, text.as_bytes()));
    }
    for line in &g.log {
        assert!(!line.contains(&text), "the secret in the log: {line}");
    }
    let admin = toon_server::netserver::state_json(&g).to_string();
    assert!(!admin.contains(&text), "the secret on the admin's pages");
    let player = toon_server::netserver::player_json(&g, &ident).to_string();
    assert!(!player.contains(&text));
    // and in no file the server keeps
    g.registry.save();
    let mut files = 0;
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        let bytes = std::fs::read(f.path()).unwrap();
        files += 1;
        assert!(
            !contains(&bytes, text.as_bytes()),
            "the secret in {:?}",
            f.path()
        );
        assert!(!contains(&bytes, &raw));
    }
    assert!(files > 0, "nothing was saved to look into");
    let _ = std::fs::remove_dir_all(&dir);
}

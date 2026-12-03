//! Death boxes never stand in one another: ten players knocked out on one spot leave ten
//! boxes at least `BOX_GAP` apart, each on the floor near where they fell and in sight of
//! it (not through a wall).

use glam::{vec3, Vec3};
use toon_server::boxes::BOX_GAP;
use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::weapons::{Cause, WeaponId};
use toon_shared::Mode;

#[test]
fn boxes_of_players_knocked_out_on_one_spot_stand_apart() {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-boxes")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 12;
    cfg.br.squad = 1;
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(4);
    g.change_map(MapId::Island, Mode::Br);
    // (a round starts with somebody real in it)
    let me = g
        .connect(
            "127.0.0.1:5950".parse().unwrap(),
            "Свідок",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, toon_shared::protocol::C2S::JoinTeam(None));
    for _ in 0..(90.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    // the open field, and a spot by a wall in the town
    for spot in [vec3(60.0, 0.0, -700.0), vec3(-60.0, 0.0, -80.0)] {
        let ground = g.world.ground(spot.x, spot.z).unwrap_or(0.0);
        let spot = vec3(spot.x, ground, spot.z);
        let before = g.br.boxes.len();
        let victims: Vec<u8> = g
            .players
            .iter()
            .flatten()
            .filter(|p| p.is_bot() && p.br_out_at == 0.0)
            .map(|p| p.id)
            .take(5)
            .collect();
        for id in victims {
            g.br_jump(id);
            let p = g.pm(id).unwrap();
            p.in_plane = false;
            p.body.chute = toon_shared::physics::Chute::None;
            p.body.pos = spot;
            p.alive = true;
            p.empty = 0;
            p.weapons[0] = WState {
                id: WeaponId::Uar15,
                mag: 30,
                reserve: 90,
            };
            p.inv.medkits = 2;
            g.kill(id, None, Cause::World, false);
        }
        let new: Vec<Vec3> = g.br.boxes[before..].iter().map(|b| b.pos).collect();
        assert_eq!(new.len(), 5, "a box each");
        for (i, a) in new.iter().enumerate() {
            for b in &new[i + 1..] {
                let d = vec3(a.x - b.x, 0.0, a.z - b.z).length();
                assert!(d >= BOX_GAP - 1e-3, "two boxes {d} m apart: {a} {b}");
            }
            assert!(a.distance(spot) < 5.0, "a box {} m off", a.distance(spot));
            assert!((a.y - spot.y).abs() < 0.6, "a box off the floor: {a}");
            let up = vec3(0.0, 0.5, 0.0);
            assert!(
                g.world.line_of_sight(spot + up, *a + up),
                "a box behind a wall"
            );
        }
    }
}

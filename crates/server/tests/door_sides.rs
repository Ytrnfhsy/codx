//! An open door is shut the same from either side: the use key reaches for its panel
//! where it stands now and, open, through its doorway (`World::door_points`), so standing a normal step from the doorway,
//! inside or outside, looking at the panel or straight through the doorway, the hint
//! offers to shut it (`interact::choose`, as the client and the bots choose) and a tap
//! shuts it (the server's check). Opened into the room and out of it alike.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::{STAND_EYE, TICK_DT};
use toon_shared::interact::{self, Interactable, Kind, Reacher};
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::C2S;
use toon_shared::Mode;

fn game() -> (Game, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-door-sides")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 0;
    cfg.br.max_players = 4;
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Br);
    let me = g
        .connect(
            "127.0.0.1:5211".parse().unwrap(),
            "Гравець",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    for _ in 0..3 {
        g.tick(TICK_DT);
    }
    g.outbox.clear();
    (g, me)
}

/// What the client would offer: the door, among the doors, chosen for one standing at
/// `feet` looking at `at`.
fn offered(g: &Game, feet: Vec3, at: Vec3, k: usize) -> bool {
    let eye = feet + Vec3::Y * STAND_EYE;
    let who = Reacher {
        feet,
        eye,
        look: (at - eye).normalize(),
    };
    // (as the client lists them: open, by the panel and by the doorway)
    let doors: Vec<Interactable> = (0..g.world.doors.len())
        .flat_map(|i| {
            let open = g.world.door_open[i];
            let points = g.world.door_points(i).unwrap();
            points[..if open { 2 } else { 1 }]
                .iter()
                .map(move |pos| Interactable {
                    kind: Kind::Door { open },
                    id: i as u16,
                    pos: *pos,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    interact::choose(&who, &doors, None, &g.world).is_some_and(|d| d.id == k as u16)
}

#[test]
fn an_open_door_is_shut_the_same_from_either_side() {
    let (mut g, me) = game();
    let k = 0;
    let d = g.world.doors[k];
    let c = d.centre();
    let size = d.shut[1] - d.shut[0];
    let across = if size.x < size.z {
        vec3(1.0, 0.0, 0.0)
    } else {
        vec3(0.0, 0.0, 1.0)
    };
    let inward = (((d.open[0] + d.open[1]) * 0.5 - c) * across).normalize();
    let floor = d.shut[0].y;
    let mut tries = 0;
    // opened into the room (1) and out of it (2)
    for state in [1u8, 2] {
        for side in [-1.0f32, 1.0] {
            for (looking, step) in [("at the panel", 1.2), ("through the doorway", 1.4)] {
                g.world.set_door_state(k, state);
                let feet = vec3(c.x, floor, c.z) + inward * side * step;
                let panel = g.world.door_points(k).unwrap()[0];
                let at = if looking == "at the panel" {
                    panel
                } else {
                    vec3(c.x, floor + 1.0, c.z) - inward * side
                };
                let what = format!("opened {state}, {side} side, {step} m off, looking {looking}");
                assert!(offered(&g, feet, at, k), "{what}: no hint to shut it");
                // and the tap shuts it
                {
                    let p = g.pm(me).unwrap();
                    p.alive = true;
                    p.in_plane = false;
                    p.body.chute = Chute::None;
                    p.body.pos = feet;
                    let eye = feet + Vec3::Y * STAND_EYE;
                    let look = (at - eye).normalize();
                    p.yaw = toon_shared::yaw_of(look);
                    p.pitch = look.y.asin();
                }
                g.time += 1.0;
                g.handle(me, C2S::tap(Kind::Door { open: true }, k as u16));
                assert!(!g.world.door_open[k], "{what}: the tap did not shut it");
                tries += 1;
            }
        }
    }
    assert_eq!(tries, 8);
}

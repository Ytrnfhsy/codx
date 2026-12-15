//! The use key seats you where you stand by the car: by the driver's door at the wheel,
//! by a back door in that back seat; that seat taken, in the free one nearest to you
//! (`CarState::seat_for`, which the client's hint names too). Inside, another free seat
//! is a key away (`Kind::Seat { change: true }`); a taken one is refused.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::cars::{CarKind, SEATS};
use toon_shared::consts::TICK_DT;
use toon_shared::interact::Kind;
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::C2S;
use toon_shared::Mode;

fn game() -> (Game, [u8; 2]) {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-car-seats")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 0;
    cfg.br.max_players = 4;
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Br);
    let ids = [5311u16, 5312].map(|port| {
        let id = g
            .connect(
                format!("127.0.0.1:{port}").parse().unwrap(),
                "Пасажир",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(None));
        id
    });
    for _ in 0..(60.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    for id in ids {
        g.handle(id, C2S::BrJump);
    }
    (g, ids)
}

/// Stands player `id` beside the car, `local` metres off its middle (x right, z forward).
fn stand(g: &mut Game, id: u8, car: u16, local: Vec3) {
    let c = g.cars.iter().find(|c| c.id == car).unwrap();
    let (at, y) = (c.state.to_world(local), c.state.pos.y);
    let p = g.pm(id).unwrap();
    p.alive = true;
    p.in_plane = false;
    p.body.chute = Chute::None;
    p.body.pos = vec3(at.x, y, at.z);
    p.protected_until = 0.0;
    p.use_budget = 10.0;
}

fn get_in(g: &mut Game, id: u8, car: u16) -> Option<usize> {
    g.handle(id, C2S::tap(Kind::Seat { change: false }, car));
    g.seat_of(id).map(|s| s.1)
}

/// In a seat, the key to seat `k`.
fn change(g: &mut Game, id: u8, k: u16) {
    g.pm(id).unwrap().use_budget = 10.0;
    g.handle(id, C2S::tap(Kind::Seat { change: true }, k));
}

fn get_out(g: &mut Game, id: u8) {
    g.car_exit(id);
    assert!(g.seat_of(id).is_none());
}

#[test]
fn the_seat_is_the_one_by_where_you_stand() {
    let (mut g, [me, other]) = game();
    let car = g
        .cars
        .iter()
        .find(|c| c.kind == CarKind::Jeep)
        .map(|c| c.id)
        .unwrap();
    // beside each door, a step out: that door's seat (0 the wheel, on the left)
    let doors = [
        vec3(-2.0, 0.0, 0.35),
        vec3(2.0, 0.0, 0.35),
        vec3(-2.0, 0.0, -0.85),
        vec3(2.0, 0.0, -0.85),
    ];
    for (k, door) in doors.into_iter().enumerate() {
        stand(&mut g, me, car, door);
        assert_eq!(get_in(&mut g, me, car), Some(k), "by door {k}");
        get_out(&mut g, me);
    }
    // the wheel taken: by the driver's door, the nearest free one (the back seat behind)
    stand(&mut g, other, car, doors[0]);
    assert_eq!(get_in(&mut g, other, car), Some(0));
    stand(&mut g, me, car, doors[0]);
    assert_eq!(get_in(&mut g, me, car), Some(2), "the wheel taken");

    // inside: to the free front seat, not to the wheel someone holds
    change(&mut g, me, 1);
    assert_eq!(g.seat_of(me).map(|s| s.1), Some(1), "moved to a free seat");
    change(&mut g, me, 0);
    assert_eq!(
        g.seat_of(me).map(|s| s.1),
        Some(1),
        "took a seat someone holds"
    );
    change(&mut g, me, SEATS as u16);
    assert_eq!(g.seat_of(me).map(|s| s.1), Some(1), "no such seat");
    // and once the driver is out, to the wheel
    get_out(&mut g, other);
    change(&mut g, me, 0);
    assert_eq!(
        g.seat_of(me).map(|s| s.1),
        Some(0),
        "to the wheel, free now"
    );
    let c = g.cars.iter().find(|c| c.id == car).unwrap();
    assert!(g.p(me).unwrap().body.pos.distance(c.seat_pos(0)) < 0.01);
}

/// `give car` puts a jeep in front of an admin, nose the way they look; standing on a
/// hillside it leans with the slope, and whoever sits in it leans along: the seat is
/// where the leaning body puts it.
#[test]
fn an_admin_gets_a_jeep_that_leans_on_a_hillside() {
    let (mut g, [me, _]) = game();
    // a bare, dry hillside of the island, facing up it
    let t = g.world.terrain.clone().unwrap();
    let (min, max) = (g.map.min, g.map.max);
    let mut spot = None;
    'find: for i in 0..60 {
        for j in 0..60 {
            let x = min.x + (max.x - min.x) * (i as f32 + 0.5) / 60.0;
            let z = min.y + (max.y - min.y) * (j as f32 + 0.5) / 60.0;
            let h = t.height(x, z);
            let (dx, dz) = (t.height(x + 2.0, z) - h, t.height(x, z + 2.0) - h);
            let grade = (dx * dx + dz * dz).sqrt() / 2.0;
            let bare = (-6..=6).all(|a| {
                (-6..=6).all(|b| {
                    let (qx, qz) = (x + a as f32, z + b as f32);
                    g.world
                        .floor_below(vec3(qx, t.height(qx, qz) + 3.0, qz), 6.0)
                        .is_some_and(|f| (f - t.height(qx, qz)).abs() < 0.05)
                })
            });
            if h > t.water + 2.0 && (0.15..0.35).contains(&grade) && bare {
                // look up the slope: from a point 6 m downhill
                let up = glam::vec2(dx, dz).normalize();
                let from = glam::vec2(x, z) - up * 6.0;
                spot = Some((from, (-up.x).atan2(-up.y), grade));
                break 'find;
            }
        }
    }
    let (from, yaw, grade) = spot.expect("no hillside on the island");
    {
        let p = g.pm(me).unwrap();
        p.alive = true;
        p.in_plane = false;
        p.body.chute = Chute::None;
        p.body.pos = vec3(from.x, t.height(from.x, from.y), from.y);
        p.yaw = yaw;
    }
    let out = toon_server::admin::exec_as(&mut g, Some(me), "give car");
    assert!(out.contains("перед тобою"), "{out}");
    let car = g.cars.last().unwrap().id;
    for _ in 0..(1.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    let c = g.cars.iter().find(|c| c.id == car).unwrap();
    assert!(
        c.state.pitch > grade.atan() * 0.6 && c.state.pitch < grade.atan() * 1.4,
        "nose up the slope: pitch {} on a grade of {grade} at {:?}",
        c.state.pitch,
        c.state.pos
    );
    stand(&mut g, me, car, vec3(-1.6, 0.0, 0.4));
    assert_eq!(get_in(&mut g, me, car), Some(0));
    g.tick(TICK_DT);
    let c = g.cars.iter().find(|c| c.id == car).unwrap();
    let want = c.state.to_body(CarKind::Jeep.seat(0));
    assert!(g.p(me).unwrap().body.pos.distance(want) < 0.05);
}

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

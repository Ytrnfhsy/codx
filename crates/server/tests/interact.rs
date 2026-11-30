//! Using things in the world: the server's own check of what a client asks for.

use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::map::{MapId, Mat};
use toon_shared::protocol::C2S;
use toon_shared::weapons::{WeaponId, DEFAULT_CLASSES};
use toon_shared::{Mode, Team};

fn game() -> (Game, u8) {
    let mut g = Game::new(ServerConfig {
        ready_check: false,
        bots: 0,
        data_dir: std::env::temp_dir()
            .join("tw-test-interact")
            .to_string_lossy()
            .into(),
        ..Default::default()
    });
    g.rng = toon_shared::rng::Rng::new(7);
    g.change_map(MapId::Depot, Mode::Tdm);
    let me = g
        .connect(
            "127.0.0.1:5000".parse().unwrap(),
            "Тестер",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(me, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    g.pm(me).unwrap().alive = true;
    (g, me)
}

/// Stands `me` at `x, z` on the floor there, looking along +x and a little down.
fn stand(g: &mut Game, me: u8, x: f32, z: f32) {
    let y = g
        .world
        .floor_below(glam::vec3(x, 3.0, z), 10.0)
        .unwrap_or(0.0);
    let p = g.pm(me).unwrap();
    p.body.pos = glam::vec3(x, y, z);
    p.yaw = -std::f32::consts::FRAC_PI_2;
    p.pitch = -0.5;
}

/// A thin solid wall standing on the floor of the Depot, with open floor on both sides.
fn thin_wall(g: &Game) -> toon_shared::physics::Aabb {
    let free = |g: &Game, x: f32, z: f32| {
        let p = glam::vec3(x, 1.0, z);
        !g.world
            .boxes
            .iter()
            .any(|b| p.cmpge(b.min - 0.3).all() && p.cmple(b.max + 0.3).all())
    };
    (0..g.world.boxes.len())
        .find(|&i| {
            let b = g.world.boxes[i];
            let s = b.max - b.min;
            let z = (b.min.z + b.max.z) * 0.5;
            g.world.mats[i] == Mat::Solid
                && (0.1..0.5).contains(&s.x)
                && s.z > 3.0
                && b.min.y < 0.3
                && b.max.y > 2.6
                && free(g, b.min.x - 0.7, z)
                && free(g, b.max.x + 0.7, z)
        })
        .map(|i| g.world.boxes[i])
        .expect("the Depot has a thin wall")
}

#[test]
fn nothing_is_taken_through_a_wall() {
    let (mut g, me) = game();
    let wall = thin_wall(&g);
    let z = (wall.min.z + wall.max.z) * 0.5;
    // a gun on the far side, within reach of the near side
    let mut w = g.p(me).unwrap().weapons[0];
    w.id = WeaponId::Negev;
    g.drop_weapon(w, glam::vec3(wall.max.x + 0.6, 1.0, z));
    let pk = *g.pickups.last().unwrap();
    let mine = g.p(me).unwrap().weapon().id;

    stand(&mut g, me, wall.min.x - 0.7, z);
    assert!(
        pk.pos.distance(g.p(me).unwrap().body.pos) < 2.3,
        "in reach but for the wall"
    );
    g.handle(me, C2S::PickUp(pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, mine, "taken through the wall");

    // on the same side: taken
    stand(&mut g, me, wall.max.x + 0.4, z - 1.0);
    g.handle(me, C2S::PickUp(pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, WeaponId::Negev);
}

#[test]
fn too_far_is_too_far_even_with_the_lag_margin() {
    let (mut g, me) = game();
    let mut w = g.p(me).unwrap().weapons[0];
    w.id = WeaponId::Negev;
    let at = g.p(me).unwrap().body.pos;
    g.drop_weapon(w, at);
    let pk = *g.pickups.last().unwrap();
    let mine = g.p(me).unwrap().weapon().id;
    // 2.3 m reach and 0.5 m lag margin: 3.0 m away is out
    stand(&mut g, me, pk.pos.x - 3.0, pk.pos.z);
    g.handle(me, C2S::PickUp(pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, mine);
    // 2.6 m (out for the client, in for the server's margin): taken
    stand(&mut g, me, pk.pos.x - 2.6, pk.pos.z);
    g.handle(me, C2S::PickUp(pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, WeaponId::Negev);
}

#[test]
fn not_through_a_wall_crouched_or_lying_right_against_it() {
    use toon_shared::physics::Stance;
    let (mut g, me) = game();
    let wall = thin_wall(&g);
    let z = (wall.min.z + wall.max.z) * 0.5;
    let mut w = g.p(me).unwrap().weapons[0];
    w.id = WeaponId::Negev;
    g.drop_weapon(w, glam::vec3(wall.max.x + 0.3, 1.0, z));
    let pk = *g.pickups.last().unwrap();
    let mine = g.p(me).unwrap().weapon().id;
    // the body's edge on the wall, and pushed a little into it (eyes inside the wall)
    let edge = wall.min.x - toon_shared::consts::PLAYER_RADIUS;
    for (stance, x) in [
        (Stance::Crouch, edge),
        (Stance::Prone, edge),
        (Stance::Crouch, wall.min.x + 0.05),
        (Stance::Prone, wall.min.x + 0.05),
    ] {
        // (the floor by the wall: inside it the wall's top would count as floor)
        stand(&mut g, me, edge, z);
        let p = g.pm(me).unwrap();
        p.body.pos.x = x;
        p.body.stance = stance;
        assert!(pk.pos.distance(g.p(me).unwrap().body.pos) < 1.0);
        g.handle(me, C2S::PickUp(pk.id));
        assert_eq!(
            g.p(me).unwrap().weapon().id,
            mine,
            "taken through the wall {stance:?} at {x}"
        );
    }
}

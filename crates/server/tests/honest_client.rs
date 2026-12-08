//! An honest client, played the way the game plays it, is never put back by the server:
//! the same physics at the game's frame rate (with the odd slow frame), inputs sent as
//! the game sends them, a network in between and the server on its own tick. Runs over
//! the island's fields and slopes, a drop from the plane to the ground, and the
//! corrections that do come are counted by why.

use glam::{vec3, Vec3};
use std::collections::VecDeque;
use toon_server::config::ServerConfig;
use toon_server::game::{Dest, Game};
use toon_shared::consts::{MAX_HEALTH, TICK_DT};
use toon_shared::map::MapId;
use toon_shared::physics::{Body, Chute, MoveInput, Stance};
use toon_shared::protocol::{fix, flags, InputState, MatchState, C2S, S2C};
use toon_shared::rng::Rng;
use toon_shared::Mode;

/// One way across the network (s).
const LATENCY: f64 = 0.009;

struct Run {
    g: Game,
    me: u8,
    body: Body,
    life: u16,
    seq: u32,
    /// The last correction's number.
    fixed: u16,
    /// The game's clock and the server's (s).
    now: f64,
    server_at: f64,
    last_send: f64,
    to_server: VecDeque<(f64, InputState)>,
    to_client: VecDeque<(f64, S2C)>,
    /// Corrections that reached us, by why, and how far each moved us (m).
    fixes: [u32; fix::COUNT],
    metres: Vec<f32>,
    rng: Rng,
    /// How long the server's ticks really take apart (s; its own tick is still
    /// `TICK_DT`), and a stall this long (s) this often (s): a server falling behind.
    tick_every: f64,
    stall: (f64, f64),
    /// The way up held back this long (s) this often (s), then let through at once (as
    /// a wireless link does now and then).
    held_up: (f64, f64),
    /// How much faster than the real one the game's clock and its running go (a cheat).
    hurry: f32,
    /// The game's clock (its stamps).
    clock: f64,
}

impl Run {
    fn new(seed: u64) -> Run {
        let mut cfg = ServerConfig {
            ready_check: false,
            bots: 0,
            data_dir: std::env::temp_dir()
                .join("tw-honest")
                .to_string_lossy()
                .into(),
            ..Default::default()
        };
        // (the match goes on for as long as the test does)
        cfg.tdm.time_limit = 1.0e6;
        cfg.tdm.score_limit = i32::MAX;
        let mut g = Game::new(cfg);
        g.change_map(MapId::Island, Mode::Tdm);
        let v = toon_shared::consts::PROTOCOL_VERSION;
        let me = g
            .connect("127.0.0.1:5601".parse().unwrap(), "Чесний", "", v)
            .unwrap();
        g.handle(me, C2S::JoinTeam(None));
        for _ in 0..10 {
            g.tick(TICK_DT);
        }
        let at = g.map.spawns[0][0].pos;
        let p = g.pm(me).unwrap();
        p.alive = true;
        p.hp = MAX_HEALTH;
        p.protected_until = f64::MAX;
        p.body.pos = at;
        let life = p.life;
        g.state = MatchState::Playing;
        g.round_end = f64::MAX;
        g.outbox.clear();
        Run {
            g,
            me,
            body: Body {
                pos: at,
                on_ground: true,
                ..Default::default()
            },
            life,
            seq: 0,
            fixed: 0,
            now: 0.0,
            server_at: 0.0,
            last_send: -1.0,
            to_server: VecDeque::new(),
            to_client: VecDeque::new(),
            fixes: [0; fix::COUNT],
            metres: Vec::new(),
            rng: Rng::new(seed),
            tick_every: TICK_DT as f64,
            stall: (0.0, f64::MAX),
            held_up: (0.0, f64::MAX),
            hurry: 1.0,
            clock: 0.0,
        }
    }

    /// Out of the plane, this high above the ground (as `jump_out` does it).
    fn drop_from(&mut self, at: Vec3) {
        let sprint = self.g.tuning.max_sprint_speed();
        let p = self.g.pm(self.me).unwrap();
        p.body = Body {
            pos: at,
            chute: Chute::FreeFall,
            ..Default::default()
        };
        p.life = p.life.wrapping_add(1);
        p.move_grace = p.move_grace_full(sprint);
        p.move_over = 0.0;
        self.life = p.life;
        self.body = p.body;
    }

    /// One frame of the game (`dt` s) with these keys, and the world going on meanwhile.
    fn frame(&mut self, dt: f32, inp: &MoveInput) {
        self.now += dt as f64;
        // what reached us
        while self.to_client.front().is_some_and(|m| m.0 <= self.now) {
            let (_, m) = self.to_client.pop_front().unwrap();
            if let S2C::Correction { pos, life, why, n } = m {
                self.fixed = n;
                if life == self.life && why != fix::PLACED {
                    let new = Vec3::from_array(pos);
                    self.fixes[why as usize] += 1;
                    self.metres.push(self.body.pos.distance(new));
                    // (as the game takes it)
                    self.body.pos = new;
                    self.body.vel = Vec3::ZERO;
                }
            }
        }
        let t = self.g.tuning.movement.clone();
        self.clock += (dt * self.hurry) as f64;
        self.body.step(&self.g.world, inp, &t, dt * self.hurry);
        // (the game: no sooner than a 30th of a second after the last one)
        if self.now - self.last_send >= 1.0 / 30.0 {
            self.last_send = self.now;
            self.seq += 1;
            let mut f = 0;
            if inp.sprint {
                f |= flags::SPRINT;
            }
            if self.body.on_ground {
                f |= flags::ON_GROUND;
            }
            let (hold, every) = self.held_up;
            let into = self.now.rem_euclid(every);
            let arrive = if self.now > every && into < hold {
                self.now - into + hold
            } else {
                self.now
            } + LATENCY;
            self.to_server.push_back((
                arrive,
                InputState {
                    seq: self.seq,
                    life: self.life,
                    pos: self.body.pos.to_array(),
                    vel: self.body.vel.to_array(),
                    yaw: inp.yaw,
                    pitch: 0.0,
                    stance: self.body.stance.to_u8(),
                    flags: f,
                    slot: 0,
                    interp_ms: 100,
                    snap_ack: 0,
                    fixed: self.fixed,
                    at: self.clock,
                },
            ));
        }
        // the server, pass by pass as its loop goes: late passes catch up, then what
        // reached it meanwhile is judged, then the tick
        loop {
            let mut next = self.server_at + self.tick_every;
            let (stall, every) = self.stall;
            if (next / every).floor() > (self.server_at / every).floor() {
                next += stall;
            }
            if next > self.now {
                break;
            }
            let late = (next - self.server_at) as f32 - TICK_DT;
            self.server_at = next;
            self.g.state = MatchState::Playing;
            if late > 0.005 {
                self.g.catch_up(late);
            }
            while self.to_server.front().is_some_and(|m| m.0 <= next) {
                let (_, i) = self.to_server.pop_front().unwrap();
                self.g.handle(self.me, C2S::Input(i));
            }
            self.g.tick(TICK_DT);
            for (dest, m, _) in self.g.outbox.drain(..) {
                if matches!(dest, Dest::One(id) if id == self.me)
                    && matches!(m, S2C::Correction { .. })
                {
                    self.to_client.push_back((next + LATENCY, m));
                }
            }
        }
    }

    /// The game's frame time: 94 frames a second, give or take, and now and then a slow one.
    fn dt(&mut self) -> f32 {
        if self.rng.range(0.0, 1.0) < 0.01 {
            self.rng.range(0.025, 0.045)
        } else {
            1.0 / 94.0 * self.rng.range(0.85, 1.15)
        }
    }

    fn report(&self, what: &str) -> String {
        // (the server took it all in: the same life, where we are)
        let p = self.g.p(self.me).unwrap();
        assert!(
            p.alive && p.life == self.life,
            "{what}: the server moved on to another life"
        );
        assert!(
            p.body.pos.distance(self.body.pos) < 2.0,
            "{what}: the server has us at {} and we are at {}",
            p.body.pos,
            self.body.pos
        );
        let n: u32 = self.fixes.iter().sum();
        let by: Vec<String> = self
            .fixes
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(w, n)| format!("{} {n}", fix::name(w as u8)))
            .collect();
        let most = self.metres.iter().copied().fold(0.0, f32::max);
        format!(
            "{what}: {n} corrections ({}), the biggest {most:.2} m",
            by.join(", ")
        )
    }
}

/// Sprinting about the island for a minute: fields, hills, the shore, a jump now and then,
/// turning as one does.
#[test]
fn sprinting_over_fields_and_slopes() {
    let mut r = Run::new(7);
    let mut yaw = 0.0f32;
    let mut turn = 0.0f32;
    let mut k = 0u32;
    while r.now < 60.0 {
        if k.is_multiple_of(90) {
            turn = r.rng.range(-1.2, 1.2);
        }
        let dt = r.dt();
        yaw += turn * dt;
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw,
            jump: k.is_multiple_of(230),
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
        k += 1;
    }
    let rep = r.report("a minute's sprint");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 0, "{rep}");
}

/// The same minute on a server that falls behind: ticks 50 ms apart instead of 33, and
/// a 0.6 s stall every ten seconds (a weak machine, a big match, the next
/// map being built).
#[test]
fn sprinting_on_a_server_falling_behind() {
    let mut r = Run::new(7);
    r.tick_every = 0.050;
    r.stall = (0.6, 10.0);
    let mut yaw = 0.0f32;
    let mut k = 0u32;
    while r.now < 60.0 {
        let dt = r.dt();
        yaw += 0.3 * dt;
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
        k += 1;
    }
    let _ = k;
    let rep = r.report("a minute's sprint, the server behind");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 0, "{rep}");
}

/// Out of the plane 300 m up: free fall, steering, the parachute, down to the ground.
#[test]
fn a_drop_from_the_plane_to_the_ground() {
    let mut r = Run::new(11);
    let c = r.g.map.center();
    let ground = r.g.world.ground(c.x, c.y).unwrap_or(0.0);
    r.drop_from(vec3(c.x, ground + 300.0, c.y));
    let mut k = 0u32;
    while r.now < 90.0 && !r.body.on_ground {
        let dt = r.dt();
        let inp = MoveInput {
            forward: 1.0,
            right: if (k / 200).is_multiple_of(2) {
                0.6
            } else {
                -0.6
            },
            yaw: k as f32 * 0.002,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
        k += 1;
    }
    assert!(r.body.on_ground, "never landed");
    // and on, running from where it landed
    let until = r.now + 5.0;
    while r.now < until {
        let dt = r.dt();
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
    }
    let rep = r.report("a drop from the plane");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 0, "{rep}");
}

/// Free fall with the server stalling a fifth of a second every five seconds, and the
/// way up held back half a second now and then: a hiccup is no reason to put anybody
/// back.
#[test]
fn a_drop_through_hiccups() {
    let mut r = Run::new(13);
    r.stall = (0.2, 5.0);
    r.held_up = (0.5, 7.0);
    let c = r.g.map.center();
    let ground = r.g.world.ground(c.x, c.y).unwrap_or(0.0);
    r.drop_from(vec3(c.x, ground + 600.0, c.y));
    let mut k = 0u32;
    while r.now < 120.0 && !r.body.on_ground {
        let dt = r.dt();
        let inp = MoveInput {
            forward: 1.0,
            yaw: k as f32 * 0.002,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
        k += 1;
    }
    assert!(r.body.on_ground, "never landed");
    let rep = r.report("a drop through hiccups");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 0, "{rep}");
}

/// A minute's sprint with the way up held back half a second every six seconds.
#[test]
fn sprinting_through_a_held_up_link() {
    let mut r = Run::new(17);
    r.held_up = (0.5, 6.0);
    let mut yaw = 0.0f32;
    while r.now < 60.0 {
        let dt = r.dt();
        yaw += 0.3 * dt;
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
    }
    let rep = r.report("a minute's sprint, the link held up");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 0, "{rep}");
}

/// Out of the game and watching for half a minute: the free camera flies anywhere
/// (through walls, up high) and nothing of it is the server's to put back.
#[test]
fn watching_is_never_put_back() {
    let mut r = Run::new(19);
    let me = r.me;
    r.g.kill(me, None, toon_shared::weapons::Cause::World, false);
    let start = r.body.pos;
    let mut k = 0u32;
    while r.now < 30.0 {
        let dt = r.dt();
        // (the camera, not a body: wherever it is flown)
        let a = k as f32 * 0.01;
        r.body.pos = start + vec3(a.cos() * 40.0, 20.0 + a.sin() * 15.0, a.sin() * 40.0);
        r.body.chute = Chute::None;
        let inp = MoveInput::default();
        let keep = r.body;
        r.frame(dt, &inp);
        r.body = keep;
        k += 1;
    }
    let n: u32 = r.fixes.iter().sum();
    assert_eq!(n, 0, "the server put a watcher back {n} times");
}

/// One real disagreement (the game jumps 15 m once) is one correction: what was already
/// on its way from beyond it is not judged again and again, and the game, put back,
/// runs on from there without bouncing between the two places.
#[test]
fn one_disagreement_is_one_correction() {
    let mut r = Run::new(23);
    let mut jumped = false;
    let mut yaw = 0.0f32;
    while r.now < 10.0 {
        let dt = r.dt();
        yaw += 0.2 * dt;
        if !jumped && r.now > 4.0 {
            jumped = true;
            let (f, _) = toon_shared::yaw_basis(yaw);
            r.body.pos += f * 15.0;
            r.body.pos.y =
                r.g.world
                    .ground(r.body.pos.x, r.body.pos.z)
                    .unwrap_or(r.body.pos.y)
                    + 0.5;
        }
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
    }
    let rep = r.report("one jump ahead");
    eprintln!("{rep}");
    assert_eq!(r.fixes.iter().sum::<u32>(), 1, "{rep}");
}

/// Standing still saves no time up: five seconds on the spot, then 6 m at once (less than
/// a second's sprint, which the old budget kept for anyone who had stood a second) is
/// put back.
#[test]
fn standing_still_saves_no_jump() {
    let mut r = Run::new(29);
    let still = MoveInput {
        want_stance: Stance::Stand,
        ..Default::default()
    };
    while r.now < 5.0 {
        let dt = r.dt();
        r.frame(dt, &still);
    }
    r.body.pos.x += 6.0;
    r.body.pos.y =
        r.g.world
            .ground(r.body.pos.x, r.body.pos.z)
            .unwrap_or(r.body.pos.y)
            + 0.5;
    while r.now < 7.0 {
        let dt = r.dt();
        r.frame(dt, &still);
    }
    let rep = r.report("6 m after standing");
    eprintln!("{rep}");
    assert_eq!(r.fixes[fix::BUDGET as usize], 1, "{rep}");
}

/// A client whose clock runs half as fast again (and who runs half as fast again with
/// it) gets no more than our clock gives: put back, again and again.
#[test]
fn a_hurried_clock_gives_no_more_time() {
    let mut r = Run::new(31);
    r.hurry = 1.5;
    let mut yaw = 0.0f32;
    while r.now < 20.0 {
        let dt = r.dt();
        yaw += 0.1 * dt;
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        r.frame(dt, &inp);
    }
    let n = r.fixes[fix::BUDGET as usize];
    eprintln!("hurried clock: {n} corrections for speed");
    assert!(n >= 5, "hurried clock: {n} corrections for speed");
}

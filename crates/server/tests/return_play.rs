//! Coming back over real UDP plays as before: the game is killed (no `Disconnect`) and a
//! new one with the same secret comes back — a new process, so its inputs count from
//! nothing again and its clock is another — or the network drops for a few seconds and the
//! same game comes back on a new connection. Then, in team deathmatch, sabotage and a
//! battle royale round: it walks 10 m and the server goes with it (no position put back;
//! in the battle royale it takes a gun it left lying there), its shot at a bot counts, and
//! a bot sees it and shoots at it.

use glam::{vec3, Vec3};
use std::collections::HashMap;
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use toon_server::config::{RotationEntry, ServerConfig};
use toon_shared::consts::*;
use toon_shared::interact::Kind;
use toon_shared::net::Channel;
use toon_shared::physics::{Body, MoveInput, Stance, World};
use toon_shared::protocol::*;
use toon_shared::weapons::{WeaponId, DEFAULT_CLASSES};
use toon_shared::{maps, yaw_of, Mode, Team};

const SECRET: [u8; 16] = [0x42; 16];
const RCON: &str = "t";

/// The servers (with their bots) and games here run one at a time: side by side they
/// starve each other, and a late frame reads as a bad network.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A game as far as the server can tell: its socket and channel, its own clock (from
/// `shift` seconds), its input numbers, its body moved by the shared physics.
struct Game {
    sock: UdpSocket,
    chan: Channel,
    port: u16,
    t0: Instant,
    shift: f64,
    seq: u32,
    rcon_seq: u32,
    id: Option<u8>,
    nonce: u64,
    life: u16,
    alive: bool,
    body: Body,
    yaw: f32,
    world: Option<World>,
    tuning: Option<toon_shared::tuning::Tuning>,
    state: MatchState,
    team: Option<Team>,
    tick: u32,
    players: HashMap<u8, PlayerSnap>,
    weapon: WeaponId,
    ents: HashMap<u16, EntSnap>,
    corrections: u32,
    hits: u32,
    hurt: f32,
    hp: f32,
    results: Vec<(u16, Option<toon_shared::interact::Refusal>)>,
    rows: Vec<ScoreRow>,
    mode: Mode,
}

impl Game {
    /// A game started now whose clock reads `shift` seconds at start.
    fn start(port: u16, shift: f64) -> Game {
        let mut g = Game {
            sock: UdpSocket::bind("127.0.0.1:0").unwrap(),
            chan: Channel::new(),
            port,
            t0: Instant::now(),
            shift,
            seq: 0,
            rcon_seq: 0,
            id: None,
            nonce: 0,
            life: 0,
            alive: false,
            body: Body::default(),
            yaw: 0.0,
            world: None,
            tuning: None,
            state: MatchState::Warmup,
            team: None,
            tick: 0,
            players: HashMap::new(),
            weapon: DEFAULT_CLASSES[0].1.primary,
            ents: HashMap::new(),
            corrections: 0,
            hits: 0,
            hurt: 0.0,
            hp: 100.0,
            results: Vec::new(),
            rows: Vec::new(),
            mode: Mode::Tdm,
        };
        g.sock
            .set_read_timeout(Some(Duration::from_millis(2)))
            .unwrap();
        g.hello();
        g
    }

    fn hello(&mut self) {
        self.chan.send_reliable(&C2S::Hello {
            name: "Повернення".into(),
            password: String::new(),
            version: PROTOCOL_VERSION,
            game: GAME_VERSION.to_string(),
            key: 0,
            secret: SECRET,
        });
    }

    /// The network came back: the same game on a new connection (as its own coming back).
    fn new_connection(&mut self) {
        self.sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        self.sock
            .set_read_timeout(Some(Duration::from_millis(2)))
            .unwrap();
        self.chan = Channel::new();
        self.id = None;
        self.hello();
    }

    fn clock(&self) -> f64 {
        self.shift + self.t0.elapsed().as_secs_f64()
    }

    fn eye(&self) -> Vec3 {
        self.body.pos + vec3(0.0, STAND_EYE, 0.0)
    }

    fn handle(&mut self, m: S2C) {
        match m {
            S2C::Welcome {
                id,
                map,
                nonce,
                mode,
                ..
            } => {
                self.mode = mode;
                self.id = Some(id);
                self.nonce = nonce;
                self.rcon_seq = 0;
                self.world = Some(World::from_map(&maps::build(map)));
            }
            S2C::Tuning(mut t) => {
                t.finalize();
                self.tuning = Some(*t);
            }
            S2C::TeamSet(t) => self.team = Some(t),
            S2C::Spawned {
                pos,
                yaw,
                life,
                loadout,
            } => {
                self.body = Body {
                    pos: Vec3::from_array(pos),
                    on_ground: true,
                    ..Default::default()
                };
                self.yaw = yaw;
                self.life = life;
                self.alive = true;
                self.weapon = loadout.primary;
            }
            S2C::Correction { pos, life } => {
                if life == self.life {
                    self.corrections += 1;
                    self.body.pos = Vec3::from_array(pos);
                }
            }
            S2C::Ping { ms, .. } => self.chan.send_unreliable(&C2S::Pong(ms)),
            S2C::Snapshot(s) => {
                if s.tick >= self.tick {
                    self.tick = s.tick;
                    self.state = s.state;
                    if s.me.alive && self.alive && s.me.hp < self.hp {
                        self.hurt += self.hp - s.me.hp;
                    }
                    self.hp = s.me.hp;
                    self.alive = s.me.alive;
                    self.weapon = s.me.weapons[s.me.slot.min(1) as usize];
                    self.players = s.players.into_iter().map(|p| (p.id, p)).collect();
                    for e in s.ents {
                        self.ents.insert(e.id(), e);
                    }
                }
            }
            S2C::Ents { add, remove } => {
                for e in add {
                    self.ents.insert(e.id(), e);
                }
                for id in remove {
                    self.ents.remove(&id);
                }
            }
            S2C::Scoreboard(rows) => self.rows = rows,
            S2C::HitConfirm { .. } => self.hits += 1,
            S2C::InteractResult { id, refused, .. } => self.results.push((id, refused)),
            S2C::Reject(r) => panic!("turned away: {r}"),
            _ => {}
        }
    }

    /// One frame of the game (1/30 s): what came, a step of the shared physics walking
    /// `forward`, the input, sent.
    fn frame(&mut self, forward: f32) {
        let mut buf = [0u8; 16384];
        while let Ok((n, _)) = self.sock.recv_from(&mut buf) {
            for m in self.chan.receive::<S2C>(&buf[..n]).unwrap_or_default() {
                self.handle(m);
            }
        }
        if let (Some(world), Some(t), Some(_)) = (&self.world, &self.tuning, self.id) {
            if self.alive {
                let ws = t.weapon(self.weapon);
                let inp = MoveInput {
                    forward,
                    yaw: self.yaw,
                    want_stance: Stance::Stand,
                    speed_mult: ws.move_mult,
                    sprint_mult: ws.sprint_mult,
                    weight: ws.weight,
                    ..Default::default()
                };
                for _ in 0..2 {
                    self.body.step(world, &inp, &t.movement, 1.0 / 60.0);
                }
            }
            self.seq += 1;
            let input = C2S::Input(InputState {
                seq: self.seq,
                life: self.life,
                pos: self.body.pos.to_array(),
                vel: self.body.vel.to_array(),
                yaw: self.yaw,
                pitch: 0.0,
                stance: 0,
                flags: if self.body.on_ground {
                    flags::ON_GROUND
                } else {
                    0
                },
                slot: 0,
                interp_ms: 0,
                at: self.clock(),
            });
            self.chan.send_unreliable(&input);
        }
        let p = self.chan.build_packet(self.t0.elapsed().as_secs_f64());
        let _ = self.sock.send_to(&p, ("127.0.0.1", self.port));
        for d in std::mem::take(&mut self.chan.spill) {
            let _ = self.sock.send_to(&d, ("127.0.0.1", self.port));
        }
        std::thread::sleep(Duration::from_millis(33));
    }

    fn run(&mut self, secs: f32, forward: f32) {
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < secs {
            self.frame(forward);
        }
    }

    /// Runs until `done`, `secs` at most; whether it came.
    fn until(&mut self, secs: f32, mut done: impl FnMut(&Game) -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < secs {
            self.frame(0.0);
            if done(self) {
                return true;
            }
        }
        false
    }

    fn rcon(&mut self, cmd: &str) {
        self.rcon_seq += 1;
        self.chan.send_reliable(&C2S::Rcon {
            seq: self.rcon_seq,
            proof: rcon_proof(RCON, self.nonce, self.rcon_seq, cmd),
            cmd: cmd.into(),
        });
        self.run(0.3, 0.0);
    }

    /// Walks `m` metres straight on (the shared physics; about as far).
    fn walk(&mut self, m: f32) {
        let from = self.body.pos;
        let t = Instant::now();
        while self.body.pos.distance(from) < m && t.elapsed() < Duration::from_secs(8) {
            self.frame(1.0);
        }
        self.run(0.3, 0.0);
    }

    /// Fires at a player where the newest snapshot shows them (and says so in the stamp).
    fn fire_at(&mut self, id: u8) {
        let Some(p) = self.players.get(&id) else {
            return;
        };
        // (the chest, as they stand, crouch or lie)
        let chest = [1.2, 0.8, 0.25][(p.stance as usize).min(2)];
        let target = Vec3::from_array(p.pos) + vec3(0.0, chest, 0.0);
        let d = (target - self.eye()).normalize();
        // (turned to it first, as a game's frames do: the server checks the shot against
        // where we look)
        self.yaw = yaw_of(d);
        self.frame(0.0);
        self.chan.send_reliable(&C2S::Fire {
            weapon: self.weapon,
            origin: self.eye().to_array(),
            dirs: vec![d.to_array()],
            draw: 1.0,
            seen: self.tick as f64,
            at: self.clock(),
        });
        self.run(0.5, 0.0);
    }

    /// An enemy bot on its feet (another team; in a battle royale another squad), other
    /// than `but`.
    fn a_bot(&self, but: Option<u8>) -> Option<u8> {
        let me = self.rows.iter().find(|r| Some(r.id) == self.id)?;
        self.rows
            .iter()
            .find(|r| {
                r.bot
                    && r.alive
                    && Some(r.id) != but
                    && if self.mode == Mode::Br {
                        me.squad == 0 || r.squad != me.squad
                    } else {
                        r.team != me.team
                    }
            })
            .map(|r| r.id)
    }

    /// An enemy bot brought a few metres in front of us (or behind: a wall may be in
    /// front; `close`: within 2.5 m, where a bot sees whichever way it looks) and seen
    /// (tries a few).
    fn bring_bot(&mut self, but: Option<u8>, extra: &str, close: bool) -> (u8, f32) {
        let far = [3, -3, 5, -5, 3, -3, 5, -5, 3, -3];
        let near = [2, -2, 2, -2, 2, -2, 2, -2, 2, -2];
        for m in if close { near } else { far } {
            self.run(0.5, 0.0);
            let Some(bot) = self.a_bot(but) else {
                continue;
            };
            self.rcon(&format!("{extra}bring {bot} {m}"));
            // (seen, on its feet, about as high as we stand: not in the water, where
            // nobody shoots, nor up on a rock)
            if self.until(1.5, |g| {
                g.players
                    .get(&bot)
                    .is_some_and(|p| p.alive && (p.pos[1] - g.body.pos.y).abs() < 0.8)
            }) {
                return (bot, m as f32);
            }
        }
        panic!("no enemy bot to bring");
    }
}

fn server(mode: &str, map: &str, port: u16) -> toon_server::ServerHandle {
    let mut cfg = ServerConfig {
        ready_check: false,
        port,
        http_enabled: false,
        bots: 4,
        min_players: 1,
        spawn_protection: 0.0,
        rcon_password: RCON.into(),
        data_dir: std::env::temp_dir()
            .join(format!("tw-return-{mode}"))
            .to_string_lossy()
            .into(),
        rotation: vec![RotationEntry {
            map: map.into(),
            mode: mode.into(),
        }],
        ..Default::default()
    };
    cfg.br.bots = 6;
    cfg.br.squad = 1;
    toon_server::start(cfg, None).expect("server starts")
}

/// In the game and on its feet, wherever the mode puts us.
fn into_play(g: &mut Game, mode: Mode) {
    match mode {
        Mode::Br => {
            g.chan.send_reliable(&C2S::JoinTeam(None));
            assert!(g.until(90.0, |g| g.id.is_some() && g.alive && g.life > 0));
            assert!(
                g.until(90.0, |g| g.state == MatchState::Playing),
                "the round never started"
            );
            g.chan.send_reliable(&C2S::BrJump);
            g.run(0.5, 0.0);
            g.rcon("bots passive on; land; give gun uar15");
            // (protected after landing: no shooting, nobody shoots at it)
            g.chan.send_reliable(&C2S::DropProtection);
            g.run(1.0, 0.0);
        }
        _ => {
            g.chan.send_reliable(&C2S::JoinTeam(Some(Team::Allies)));
            g.chan.send_reliable(&C2S::SetLoadout(DEFAULT_CLASSES[0].1));
            assert!(
                g.until(30.0, |g| g.alive
                    && g.life > 0
                    && matches!(g.state, MatchState::Playing | MatchState::Warmup)),
                "never on our feet"
            );
            // (sabotage: the round must not end meanwhile, bombed or timed out)
            g.rcon("bots passive on; set planttime 300; set sabtime 600");
            // (and the round's start holds everybody still: from when it is on)
            if mode == Mode::Sab {
                assert!(
                    g.until(30.0, |g| g.state == MatchState::Playing && g.alive),
                    "the round never started"
                );
                g.run(0.5, 0.0);
            }
        }
    }
    assert!(g.alive, "not alive");
}

/// The game is gone (no `Disconnect`): a new one with the secret, its own clock far
/// from the old one's, comes back.
/// In a battle royale round it stands where it was, the same life; in a team mode it was
/// off the field and comes on again.
fn crash_and_return(g: Game, port: u16, mode: Mode) -> Game {
    let (id, life) = (g.id, g.life);
    drop(g);
    std::thread::sleep(Duration::from_millis(3500));
    let mut back = Game::start(port, 5000.0);
    assert!(
        back.until(15.0, |b| b.id.is_some() && b.alive && b.life > 0),
        "not back"
    );
    assert_eq!(back.id, id, "not the same player");
    if mode == Mode::Br {
        assert_eq!(back.life, life, "not as it was");
    }
    back
}

/// What coming back must keep doing: walking goes with the server (in a battle royale
/// back to a gun left 10 m off, taken), a shot at a bot counts, a bot shoots at us.
fn plays_as_before(g: &mut Game, mode: Mode, gun: Option<(u16, Kind)>) {
    let before = g.corrections;
    match gun {
        Some((gun, kind)) => {
            let at = match &g.ents[&gun] {
                EntSnap::Weapon { pos, .. } | EntSnap::Loot { pos, .. } => Vec3::from_array(*pos),
                e => panic!("{e:?}"),
            };
            g.yaw = yaw_of(at - g.body.pos);
            let left = g.body.pos.distance(at) - 1.2;
            assert!(left > 7.0, "the gun lies only {left} m off");
            g.walk(left);
            g.chan.send_reliable(&C2S::tap(kind, gun));
            assert!(g.until(2.0, |g| !g.results.is_empty()));
            assert_eq!(g.results.last().unwrap(), &(gun, None), "not taken");
        }
        None => g.walk(10.0),
    }
    assert_eq!(g.corrections, before, "{mode:?}: the position was put back");
    // the server stands us where we walked to: a bot brought a few metres in front of
    // where the server has us shows up there, give or take its first steps (with our
    // walk not taken, 10 m off)
    g.rcon("bots passive on");
    let ahead = toon_shared::look_dir(g.yaw, 0.0);
    let me = g.body.pos;
    let (bot, m) = g.bring_bot(None, "", false);
    let want = me + vec3(ahead.x, 0.0, ahead.z).normalize() * m;
    let at = Vec3::from_array(g.players[&bot].pos);
    let off = vec3(at.x - want.x, 0.0, at.z - want.z).length();
    assert!(
        off < 4.0,
        "{mode:?}: the server has us {off} m from where we are"
    );
}

/// (With the bots: our shot at one counts, and one we hit shoots back. What they do is
/// their own: these go wrong now and then without any drop too, so they run by hand:
/// `cargo test --release --test return_play -- --ignored`.)
fn fights_as_before(g: &mut Game, mode: Mode) {
    let hits = g.hits;
    for _ in 0..6 {
        let (bot, _) = g.bring_bot(None, "", false);
        g.fire_at(bot);
        if g.until(1.0, |g| g.hits > hits) {
            break;
        }
    }
    assert!(g.hits > hits, "{mode:?}: our shots at a bot did not count");
    g.rcon("bots passive off");
    let hurt = g.hurt;
    let mut shot = false;
    // (sabotage: the bots race for the bomb; we carry it, so they come for us)
    if mode == Mode::Sab {
        let me = g.id.unwrap();
        g.rcon(&format!("givebomb {me}"));
    }
    for _ in 0..4 {
        let (bot, _) = g.bring_bot(None, "", true);
        if mode == Mode::Br {
            g.rcon(&format!("give gun uar15 {bot}"));
        }
        g.fire_at(bot);
        if g.until(6.0, |g| g.hurt > hurt || !g.alive) {
            shot = true;
            break;
        }
    }
    assert!(shot, "{mode:?}: no bot shot at us");
}

fn crash_in(mode: Mode, map: &str, port: u16, fights: bool) {
    let _one = one_at_a_time();
    let mut srv = server(mode.short(), map, port);
    let mut g = Game::start(port, 0.0);
    into_play(&mut g, mode);
    // (a battle royale: a gun left lying here, and then 10 m off it)
    let gun = if mode == Mode::Br {
        let known: Vec<u16> = g.ents.keys().copied().collect();
        g.chan
            .send_reliable(&C2S::Item(ItemAction::Drop(Item::Weapon(0), 1)));
        assert!(g.until(2.0, |g| g.ents.keys().any(|k| !known.contains(k))));
        let (&id, e) = g.ents.iter().find(|(k, _)| !known.contains(k)).unwrap();
        let kind = match e {
            EntSnap::Weapon { .. } => Kind::Weapon,
            _ => Kind::Loot,
        };
        g.yaw += std::f32::consts::PI;
        g.walk(10.0);
        Some((id, kind))
    } else {
        g.run(1.0, 1.0);
        None
    };
    let ents = g.ents.clone();
    let mut g = crash_and_return(g, port, mode);
    if mode == Mode::Br {
        g.run(1.0, 0.0);
        if g.ents.is_empty() {
            g.ents = ents;
        }
    }
    plays_as_before(&mut g, mode, gun);
    if fights {
        fights_as_before(&mut g, mode);
    }
    srv.shutdown();
}

#[test]
fn back_after_the_game_was_killed_in_team_deathmatch() {
    crash_in(Mode::Tdm, "depot", port(0), false);
}

#[test]
fn back_after_the_game_was_killed_in_sabotage() {
    crash_in(Mode::Sab, "depot", port(1), false);
}

#[test]
fn back_after_the_game_was_killed_in_a_battle_royale_round() {
    crash_in(Mode::Br, "island", port(2), false);
}

/// The network drops for a few seconds; the same game comes back on a new connection by
/// itself (its inputs and clock going on).
fn short_drop(fights: bool) {
    let _one = one_at_a_time();
    let port = port(3);
    let mut srv = server("tdm", "depot", port);
    let mut g = Game::start(port, 0.0);
    into_play(&mut g, Mode::Tdm);
    let id = g.id;
    std::thread::sleep(Duration::from_millis(3500));
    g.new_connection();
    assert!(g.until(15.0, |g| g.id.is_some() && g.alive), "not back");
    assert_eq!(g.id, id, "not the same player");
    plays_as_before(&mut g, Mode::Tdm, None);
    if fights {
        fights_as_before(&mut g, Mode::Tdm);
    }
    srv.shutdown();
}

#[test]
fn back_by_itself_after_a_short_drop() {
    short_drop(false);
}

// ---- with the bots (by hand: `-- --ignored`), and the same with no drop to compare

#[test]
#[ignore]
fn fights_after_coming_back_in_team_deathmatch() {
    crash_in(Mode::Tdm, "depot", port(4), true);
}

#[test]
#[ignore]
fn fights_after_coming_back_in_sabotage() {
    crash_in(Mode::Sab, "depot", port(5), true);
}

#[test]
#[ignore]
fn fights_after_coming_back_in_a_battle_royale_round() {
    crash_in(Mode::Br, "island", port(6), true);
}

#[test]
#[ignore]
fn fights_after_a_short_drop() {
    short_drop(true);
}

fn no_drop(mode: Mode, map: &str, port: u16) {
    let _one = one_at_a_time();
    let mut srv = server(mode.short(), map, port);
    let mut g = Game::start(port, 0.0);
    into_play(&mut g, mode);
    plays_as_before(&mut g, mode, None);
    fights_as_before(&mut g, mode);
    srv.shutdown();
}

#[test]
#[ignore]
fn fights_without_a_drop_in_team_deathmatch() {
    no_drop(Mode::Tdm, "depot", port(7));
}

#[test]
#[ignore]
fn fights_without_a_drop_in_sabotage() {
    no_drop(Mode::Sab, "depot", port(8));
}

#[test]
#[ignore]
fn fights_without_a_drop_in_a_battle_royale_round() {
    no_drop(Mode::Br, "island", port(9));
}

/// A port of its own for each test here.
fn port(k: u16) -> u16 {
    28350 + k * 20 + (std::process::id() % 20) as u16
}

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
    /// The last correction's number.
    fixed: u16,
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
    /// When the newest snapshot came.
    snap_at: Instant,
    /// Snapshots put together from deltas, as the game does.
    snaps: toon_shared::delta::Receiver,
    fired_by: HashMap<u8, u32>,
    /// Bots brought so far (each to another spot).
    brought: usize,
    /// What happened lately (the server's answers to commands, the match's state), told
    /// when something fails.
    log: std::collections::VecDeque<String>,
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
            fixed: 0,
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
            snap_at: Instant::now(),
            snaps: Default::default(),
            fired_by: HashMap::new(),
            brought: 0,
            log: Default::default(),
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
        self.snaps.clear();
        // (the server counts its corrections for each connection, as the game does)
        self.fixed = 0;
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
            S2C::SnapDelta(d) => {
                if let Some(s) = self.snaps.receive(&d) {
                    self.handle(S2C::Snapshot(Box::new(s)));
                }
            }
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
            S2C::Correction { pos, life, n, .. } => {
                self.fixed = n;
                if life == self.life {
                    self.corrections += 1;
                    self.body.pos = Vec3::from_array(pos);
                }
            }
            S2C::Ping { ms, .. } => self.chan.send_unreliable(&C2S::Pong(ms)),
            S2C::Snapshot(s) => {
                if s.tick >= self.tick {
                    if s.tick > self.tick {
                        self.snap_at = Instant::now();
                    }
                    self.tick = s.tick;
                    if s.state != self.state {
                        self.note(format!("state: {:?} -> {:?}", self.state, s.state));
                    }
                    self.state = s.state;
                    if s.me.alive && self.alive && s.me.hp < self.hp {
                        self.hurt += self.hp - s.me.hp;
                    }
                    self.hp = s.me.hp;
                    self.alive = s.me.alive;
                    self.weapon = s.me.weapons[s.me.slot.min(1) as usize];
                    for fx in &s.shots {
                        *self.fired_by.entry(fx.id).or_default() += 1;
                    }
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
            // (doors shut and open as the game sees them: walking runs into the shut ones)
            S2C::Doors(open) => {
                if let Some(w) = &mut self.world {
                    for k in 0..w.doors.len() {
                        let state = open.iter().find(|o| o.0 as usize == k).map_or(0, |o| o.1);
                        w.set_door_state(k, state);
                    }
                }
            }
            S2C::Door(k, open) => {
                if let Some(w) = self.world.as_mut().filter(|w| (k as usize) < w.doors.len()) {
                    w.set_door_state(k as usize, open);
                }
            }
            S2C::RconReply(r) => self.note(format!("rcon: {r}")),
            S2C::Kill {
                victim_name,
                killer_name,
                cause,
                ..
            } => self.note(format!(
                "kill: {killer_name} [{}] {victim_name}",
                cause.name()
            )),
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
                // (how far behind it shows the others: since the newest snapshot came)
                interp_ms: self.snap_at.elapsed().as_millis().min(1000) as u16,
                snap_ack: self.snaps.ack(),
                fixed: self.fixed,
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

    /// A step the server does not take (30 m at once): it puts us back where it has us
    /// (what we send from then on carries its correction's number). Where that is; none
    /// if it did not answer (it does not take what we send at all).
    fn put_back(&mut self) -> Option<Vec3> {
        let (before, at) = (self.corrections, self.body.pos);
        self.body.pos += vec3(30.0, 0.0, 0.0);
        self.frame(0.0);
        self.body.pos = at;
        self.until(2.0, |g| g.corrections > before)
            .then_some(self.body.pos)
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

    /// Fires at a player where the newest snapshot shows them (and says so in the stamp);
    /// whether there was a clear shot at them (something low in between may hide all of
    /// them a bullet could hit).
    fn fire_at(&mut self, id: u8) -> bool {
        let Some(p) = self.players.get(&id) else {
            return false;
        };
        // (the chest, as they stand, crouch or lie, or the head over something low in
        // between: what a player would aim at of what shows)
        let s = (p.stance as usize).min(2);
        let eye = self.eye();
        let Some(target) = [[1.0, 0.7, 0.25][s], [1.5, 1.25, 0.5][s]]
            .into_iter()
            .map(|h| Vec3::from_array(p.pos) + vec3(0.0, h, 0.0))
            .find(|t| {
                let world = self.world.as_ref().unwrap();
                let dist = t.distance(eye);
                world.bullet_trace(eye, (*t - eye) / dist, dist).0 >= dist - 0.4
            })
        else {
            return false;
        };
        let d = (target - eye).normalize();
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
            pull: next_pull(),
        });
        self.run(0.5, 0.0);
        true
    }

    fn note(&mut self, line: String) {
        self.log.push_back(line);
        while self.log.len() > 60 {
            self.log.pop_front();
        }
    }

    /// An enemy bot still in the game, other than `but`: in a team mode on its feet on
    /// another team; in a battle royale in the round (landed, or still on the plane:
    /// `bring` makes it jump) and in another squad. Or why there is none.
    fn a_bot(&self, but: Option<u8>) -> Result<u8, String> {
        let me = self
            .rows
            .iter()
            .find(|r| Some(r.id) == self.id)
            .ok_or("we are not on the scoreboard (yet)")?;
        let bots: Vec<&ScoreRow> = self.rows.iter().filter(|r| r.bot).collect();
        if bots.is_empty() {
            return Err("no bots on the server".into());
        }
        let enemy = |r: &&&ScoreRow| {
            if self.mode == Mode::Br {
                me.squad == 0 || r.squad != me.squad
            } else {
                r.team != me.team
            }
        };
        let in_game = |r: &&&ScoreRow| {
            if self.mode == Mode::Br {
                r.place == 0
            } else {
                r.alive
            }
        };
        bots.iter()
            .filter(enemy)
            .filter(in_game)
            .find(|r| Some(r.id) != but)
            .map(|r| r.id)
            .ok_or_else(|| {
                let enemies = bots.iter().filter(enemy).count();
                if enemies == 0 {
                    format!("all {} bots are on our side", bots.len())
                } else if self.mode == Mode::Br {
                    format!("all {enemies} enemy bots are out of the round")
                } else {
                    format!("none of the {enemies} enemy bots is alive just now")
                }
            })
    }

    /// The bots as the scoreboard has them, for a failure's message.
    fn bots_table(&self) -> String {
        self.rows
            .iter()
            .filter(|r| r.bot)
            .map(|r| {
                let seen = self
                    .players
                    .get(&r.id)
                    .map_or("not seen".to_string(), |p| format!("seen at {:.1?}", p.pos));
                format!(
                    "  {} {:?} squad {} alive {} place {} ({seen})",
                    r.id, r.team, r.squad, r.alive, r.place
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An enemy bot brought a few metres in front of us (or behind: a wall may be in
    /// front) and seen. Waits for one to be there (a team mode's bots come back after a
    /// death, a battle royale's may still be on the plane), 40 s at most; then says what
    /// was missing.
    fn bring_bot(&mut self, but: Option<u8>, extra: &str) -> (u8, f32) {
        let t = Instant::now();
        let mut why: Vec<String> = Vec::new();
        while t.elapsed() < Duration::from_secs(40) {
            // (each try somewhere else: one spot may stay behind something)
            self.brought += 1;
            let m = [3, -3, 5, -5, 4, -4][self.brought % 6];
            self.run(0.5, 0.0);
            let bot = match self.a_bot(but) {
                Ok(b) => b,
                Err(e) => {
                    why.push(e);
                    continue;
                }
            };
            self.rcon(&format!("{extra}bring {bot} {m}"));
            // (seen, on its feet, about as high as we stand: not in the water, where
            // nobody shoots, nor up on a rock)
            let me_y = self.body.pos.y;
            if self.until(1.5, |g| {
                g.players
                    .get(&bot)
                    .is_some_and(|p| p.alive && (p.pos[1] - g.body.pos.y).abs() < 0.8)
            }) {
                return (bot, m as f32);
            }
            why.push(match self.players.get(&bot) {
                None => format!("bot {bot} brought {m} m off but not seen (out of sight?)"),
                Some(p) if !p.alive => format!("bot {bot} brought but not alive"),
                Some(p) => format!(
                    "bot {bot} brought {m} m off but {:+.1} m above us (water? a rock?)",
                    p.pos[1] - me_y
                ),
            });
        }
        why.dedup();
        panic!(
            "no enemy bot to bring in 40 s ({:?}, we stand at {:.1?}, alive {}).\n\
             What was missing, try by try:\n  {}\nThe bots:\n{}\nLately:\n  {}",
            self.mode,
            self.body.pos,
            self.alive,
            why.join("\n  "),
            self.bots_table(),
            self.log.iter().cloned().collect::<Vec<_>>().join("\n  ")
        );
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

/// A spot of the island with nothing to walk into for 20 m round, and level.
const OPEN_SPOT: &str = "-201 -49";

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
            // (on open, level ground with nothing for 20 m round: where the plane let us
            // jump would do as well, but there walking may run into a wall)
            g.rcon(&format!(
                "bots passive on; goto {OPEN_SPOT}; give gun uar15"
            ));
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
    std::thread::sleep(Duration::from_millis(500));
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
    let start = g.body.pos;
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
            assert_eq!(
                g.results.last().unwrap(),
                &(gun, None),
                "not taken: we are at {}, the gun at {at} ({} positions put back)",
                g.body.pos,
                g.corrections - before
            );
        }
        None => g.walk(10.0),
    }
    assert_eq!(g.corrections, before, "{mode:?}: the position was put back");
    // and the server has us where we walked to (it takes what we send)
    let walked = g.body.pos;
    let held = g.put_back();
    assert!(
        held.is_some_and(|h| h.distance(walked) < 0.5),
        "{mode:?}: we are at {walked}, the server has us at {held:?} (none: it takes nothing we send)"
    );
    // (in a battle royale the gun taken 10 m off shows the server has us where we are;
    // its bots run off too fast to measure by)
    if gun.is_some() {
        return;
    }
    // the server stands us where we walked to: a bot brought a few metres in front of
    // where the server has us shows up there, give or take its first steps (with our
    // walk not taken, 10 m off)
    g.rcon("bots passive on");
    let ahead = toon_shared::look_dir(g.yaw, 0.0);
    let me = g.body.pos;
    let (bot, m) = g.bring_bot(None, "");
    let want = me + vec3(ahead.x, 0.0, ahead.z).normalize() * m;
    // (and where it would be were we still where we came back: it may have run a few
    // metres by the time it shows, but is nearer the one than the other)
    let stale = start + vec3(ahead.x, 0.0, ahead.z).normalize() * m;
    let at = Vec3::from_array(g.players[&bot].pos);
    let flat = |p: Vec3| vec3(at.x - p.x, 0.0, at.z - p.z).length();
    let (off, off_stale) = (flat(want), flat(stale));
    assert!(
        off < off_stale && off < 8.0,
        "{mode:?}: the server has us {off} m from where we are ({off_stale} m from where we came back)"
    );
}

/// With the bots: our shot at one counts, and a bot we hit (in a battle royale given a
/// gun: they land with none) turns on us and shoots back, whatever it was busy with.
fn fights_as_before(g: &mut Game, mode: Mode) {
    let hits = g.hits;
    for _ in 0..8 {
        let (bot, _) = g.bring_bot(None, "");
        if !g.fire_at(bot) {
            // (no clear shot from here: a few steps aside)
            g.yaw += std::f32::consts::FRAC_PI_2;
            g.walk(3.0);
            continue;
        }
        if g.until(1.0, |g| g.hits > hits) {
            break;
        }
    }
    assert!(g.hits > hits, "{mode:?}: our shots at a bot did not count");
    g.rcon("bots passive off");
    let hurt = g.hurt;
    let mut shot = false;
    for _ in 0..4 {
        let (bot, _) = g.bring_bot(None, "");
        if mode == Mode::Br {
            g.rcon(&format!("give gun uar15 {bot}"));
        }
        if !g.fire_at(bot) {
            g.yaw += std::f32::consts::FRAC_PI_2;
            g.walk(3.0);
            continue;
        }
        if g.until(6.0, |g| g.hurt > hurt || !g.alive) {
            shot = true;
            break;
        }
    }
    assert!(shot, "{mode:?}: no bot shot at us");
}

fn crash_in(mode: Mode, map: &str, port: u16) {
    let _one = one_at_a_time();
    let mut srv = server(mode.short(), map, port);
    let mut g = Game::start(port, 0.0);
    into_play(&mut g, mode);
    // (a battle royale: a gun left lying here, and then 10 m off it)
    let gun = if mode == Mode::Br {
        // (looking one way, the server too: the gun lands a step in front)
        g.yaw = 0.0;
        g.run(0.3, 0.0);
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
    fights_as_before(&mut g, mode);
    srv.shutdown();
}

#[test]
fn back_after_the_game_was_killed_in_team_deathmatch() {
    crash_in(Mode::Tdm, "depot", port(0));
}

#[test]
fn back_after_the_game_was_killed_in_sabotage() {
    crash_in(Mode::Sab, "depot", port(1));
}

#[test]
fn back_after_the_game_was_killed_in_a_battle_royale_round() {
    crash_in(Mode::Br, "island", port(2));
}

/// The network drops for a few seconds; the same game comes back on a new connection by
/// itself (its inputs and clock going on).
fn short_drop() {
    let _one = one_at_a_time();
    let port = port(3);
    let mut srv = server("tdm", "depot", port);
    let mut g = Game::start(port, 0.0);
    into_play(&mut g, Mode::Tdm);
    // (the server has put us back once already: the new connection's inputs count from
    // nothing, as its corrections do)
    assert!(g.put_back().is_some() && g.fixed > 0, "not put back");
    let id = g.id;
    std::thread::sleep(Duration::from_millis(500));
    g.new_connection();
    assert!(g.until(15.0, |g| g.id.is_some() && g.alive), "not back");
    assert_eq!(g.id, id, "not the same player");
    plays_as_before(&mut g, Mode::Tdm, None);
    fights_as_before(&mut g, Mode::Tdm);
    srv.shutdown();
}

#[test]
fn back_by_itself_after_a_short_drop() {
    short_drop();
}

// ---- the same with no drop at all, to compare (by hand: `-- --ignored`)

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

/// A new pull of the trigger for every shot (single shots take one each).
fn next_pull() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static PULL: AtomicU16 = AtomicU16::new(0);
    PULL.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

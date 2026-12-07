//! Coming back over real UDP: a new connection with the same secret takes the player's
//! place at once and gets the same player back, whether the old game crashed (silent) or
//! still plays (it is told why and let go); one that left of its own accord has no place
//! kept.

use std::net::UdpSocket;
use std::time::{Duration, Instant};
use toon_server::config::ServerConfig;
use toon_shared::consts::*;
use toon_shared::net::Channel;
use toon_shared::protocol::*;
use toon_shared::Team;

const SECRET: [u8; 16] = [0x3c; 16];

struct Client {
    sock: UdpSocket,
    chan: Channel,
    start: Instant,
    port: u16,
}

impl Client {
    fn new(port: u16) -> Client {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        Client {
            sock,
            chan: Channel::new(),
            start: Instant::now(),
            port,
        }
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
    fn flush(&mut self) {
        let p = self.chan.build_packet(self.start.elapsed().as_secs_f64());
        let _ = self.sock.send_to(&p, ("127.0.0.1", self.port));
    }
    fn poll(&mut self) -> Vec<S2C> {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        while let Ok((n, _)) = self.sock.recv_from(&mut buf) {
            if let Some(m) = self.chan.receive::<S2C>(&buf[..n]) {
                out.extend(m);
            }
        }
        out
    }
    /// Keeps talking for `secs`, collecting what comes.
    fn talk(&mut self, secs: f32) -> Vec<S2C> {
        let mut got = Vec::new();
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < secs {
            self.flush();
            got.extend(self.poll());
            std::thread::sleep(Duration::from_millis(15));
        }
        got
    }
}

fn welcomed(got: &[S2C]) -> Option<u8> {
    got.iter().find_map(|m| match m {
        S2C::Welcome { id, .. } => Some(*id),
        _ => None,
    })
}

fn rejected(got: &[S2C]) -> Option<String> {
    got.iter().find_map(|m| match m {
        S2C::Reject(r) => Some(r.clone()),
        _ => None,
    })
}

#[test]
fn a_game_come_again_takes_its_place_at_once() {
    let port = 27950 + (std::process::id() % 40) as u16;
    let cfg = ServerConfig {
        ready_check: false,
        port,
        http_enabled: false,
        bots: 2,
        min_players: 1,
        data_dir: std::env::temp_dir()
            .join("tw-reconnect-net")
            .to_string_lossy()
            .into(),
        rotation: vec![toon_server::config::RotationEntry {
            map: "cargo".into(),
            mode: "tdm".into(),
        }],
        ..Default::default()
    };
    let mut server = toon_server::start(cfg, None).expect("server starts");

    // the first game joins a team, then goes silent (it crashed)
    let mut first = Client::new(port);
    first.hello();
    first.chan.send_reliable(&C2S::JoinTeam(Some(Team::Allies)));
    let got = first.talk(1.5);
    let id = welcomed(&got).expect("first welcomed");

    // it crashed and was started again half a second later: the same secret from a new
    // address, the same player straight away, its team without asking
    std::thread::sleep(Duration::from_millis(500));
    let mut second = Client::new(port);
    second.hello();
    let got = second.talk(1.5);
    assert_eq!(rejected(&got), None);
    assert_eq!(welcomed(&got), Some(id), "the same player back");
    assert!(
        got.iter().any(|m| matches!(m, S2C::TeamSet(Team::Allies))),
        "its team back"
    );

    // while it plays, the same player's game on another computer takes the place over:
    // the one playing is told why and let go (not `Lost`, which would come back by itself)
    let mut third = Client::new(port);
    third.hello();
    let (mut got, mut told) = (Vec::new(), Vec::new());
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(1500) {
        second.flush();
        told.extend(second.poll());
        third.flush();
        got.extend(third.poll());
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(rejected(&got), None);
    assert_eq!(
        welcomed(&got),
        Some(id),
        "the same player on the new computer"
    );
    let bye = told.iter().find_map(|m| match m {
        S2C::Bye(Farewell::Kicked(why)) => Some(why.clone()),
        _ => None,
    });
    let why = bye.expect("the game taken over is told");
    assert!(
        why.contains("іншого вікна") || why.contains("another window"),
        "{why}"
    );
    let mut second = third;

    // leaving of its own accord keeps no place: coming in again is a new start (no team)
    second.chan.send_reliable(&C2S::Disconnect);
    second.talk(0.5);
    let mut fourth = Client::new(port);
    fourth.hello();
    let got = fourth.talk(1.5);
    assert!(welcomed(&got).is_some());
    assert!(
        !got.iter().any(|m| matches!(m, S2C::TeamSet(_))),
        "a place was kept after leaving"
    );
    server.shutdown();
}

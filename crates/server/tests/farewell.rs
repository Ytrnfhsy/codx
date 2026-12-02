//! A game that ends for a player says why (`S2C::Bye`): sent away by an admin, with the
//! reason; the server shutting down.

use std::net::UdpSocket;
use std::time::{Duration, Instant};
use toon_server::config::ServerConfig;
use toon_shared::consts::*;
use toon_shared::net::Channel;
use toon_shared::protocol::*;

struct Client {
    sock: UdpSocket,
    chan: Channel,
    start: Instant,
    port: u16,
}

impl Client {
    fn join(port: u16, name: &str, secret: u8) -> Client {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        let mut c = Client {
            sock,
            chan: Channel::new(),
            start: Instant::now(),
            port,
        };
        c.chan.send_reliable(&C2S::Hello {
            name: name.into(),
            password: String::new(),
            version: PROTOCOL_VERSION,
            game: GAME_VERSION.to_string(),
            key: 0,
            secret: [secret; 16],
        });
        c
    }
    fn talk(&mut self, secs: f32) -> Vec<S2C> {
        let mut got = Vec::new();
        let t = Instant::now();
        let mut buf = [0u8; 8192];
        while t.elapsed().as_secs_f32() < secs {
            let p = self.chan.build_packet(self.start.elapsed().as_secs_f64());
            let _ = self.sock.send_to(&p, ("127.0.0.1", self.port));
            while let Ok((n, _)) = self.sock.recv_from(&mut buf) {
                got.extend(self.chan.receive::<S2C>(&buf[..n]).unwrap_or_default());
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        got
    }
}

fn bye(got: &[S2C]) -> Option<Farewell> {
    got.iter().find_map(|m| match m {
        S2C::Bye(b) => Some(b.clone()),
        _ => None,
    })
}

#[test]
fn a_player_sent_away_or_left_by_a_closing_server_is_told_why() {
    let port = 28250 + (std::process::id() % 40) as u16;
    let cfg = ServerConfig {
        ready_check: false,
        port,
        http_enabled: false,
        bots: 0,
        min_players: 1,
        data_dir: std::env::temp_dir()
            .join("tw-farewell")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut server = toon_server::start(cfg, None).expect("server starts");
    let mut a = Client::join(port, "Вигнаний", 1);
    let mut b = Client::join(port, "Останній", 2);
    a.talk(1.0);
    b.talk(1.0);
    server.command("kick Вигнаний досить");
    assert_eq!(bye(&a.talk(1.0)), Some(Farewell::Kicked("досить".into())));
    std::thread::spawn(move || server.shutdown());
    assert_eq!(bye(&b.talk(1.5)), Some(Farewell::Shutdown));
}

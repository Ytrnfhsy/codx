//! The loss on the way up, which only the server sees: one datagram in ten from a client
//! lost, the server's pings tell it about 10%.

use std::net::UdpSocket;
use std::time::{Duration, Instant};
use toon_server::config::ServerConfig;
use toon_shared::consts::*;
use toon_shared::net::Channel;
use toon_shared::protocol::*;

#[test]
fn the_server_tells_a_client_how_much_of_its_traffic_it_missed() {
    let port = 28150 + (std::process::id() % 40) as u16;
    let cfg = ServerConfig {
        ready_check: false,
        port,
        http_enabled: false,
        bots: 0,
        min_players: 1,
        data_dir: std::env::temp_dir()
            .join("tw-up-loss")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut server = toon_server::start(cfg, None).expect("server starts");
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let mut chan = Channel::new();
    chan.send_reliable(&C2S::Hello {
        name: "Втрати".into(),
        password: String::new(),
        version: PROTOCOL_VERSION,
        game: GAME_VERSION.to_string(),
        key: 0,
        secret: [0x77; 16],
    });
    let start = Instant::now();
    let mut told = Vec::new();
    let mut k = 0u64;
    let mut buf = [0u8; 8192];
    while start.elapsed() < Duration::from_secs(8) {
        let p = chan.build_packet(start.elapsed().as_secs_f64());
        // (the first seconds whole: the hello gets in)
        if k % 10 != 9 || start.elapsed() < Duration::from_secs(1) {
            let _ = sock.send_to(&p, ("127.0.0.1", port));
        }
        k += 1;
        while let Ok((n, _)) = sock.recv_from(&mut buf) {
            for m in chan.receive::<S2C>(&buf[..n]).unwrap_or_default() {
                if let S2C::Ping { ms, up_loss } = m {
                    chan.send_unreliable(&C2S::Pong(ms));
                    if start.elapsed() > Duration::from_secs(3) {
                        told.push(up_loss);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(14));
    }
    server.shutdown();
    assert!(told.len() >= 3, "{told:?}");
    for l in &told {
        assert!((70..=130).contains(l), "told {l}‰: {told:?}");
    }
}

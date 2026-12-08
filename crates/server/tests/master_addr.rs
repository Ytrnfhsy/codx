//! The public list behind a proxy on its own machine, on a socket for IPv6 and IPv4 at
//! once: a request from 127.0.0.1 comes as "::ffff:127.0.0.1", which must still read as
//! this machine, so the proxy's header names the server. And addresses nobody on the
//! internet can reach are not listed, unless the list is for one network.

use serde_json::{json, Value};
use std::time::{Duration, Instant};
use toon_server::config::ServerConfig;
use toon_shared::consts::PROTOCOL_VERSION;

fn port(k: u16) -> u16 {
    29950 + k * 3 + (std::process::id() % 40) as u16 * 10
}

fn no_proxy() {
    // (all on this machine: an HTTPS proxy in the environment would get in the way, and
    // the HTTP client does not read NO_PROXY)
    for k in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        std::env::remove_var(k);
    }
}

/// An announcement as a game server's, with a proxy's header.
fn announce(master: u16, game: u16, header: Option<&str>) -> Value {
    let mut r = toon_server::outbound::agent(Duration::from_secs(5))
        .post(&format!("http://127.0.0.1:{master}/announce"))
        .set("Content-Type", "application/json");
    if let Some(ip) = header {
        r = r.set("CF-Connecting-IP", ip);
    }
    let text = r
        .send_string(&json!({"port": game, "protocol": PROTOCOL_VERSION}).to_string())
        .expect("the list answers")
        .into_string()
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn listed(master: u16) -> Vec<String> {
    let text = toon_server::outbound::agent(Duration::from_secs(5))
        .get(&format!("http://127.0.0.1:{master}/servers"))
        .call()
        .expect("the list answers")
        .into_string()
        .unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["addr"].as_str().unwrap().to_string())
        .collect()
}

fn wait_up(master: u16) {
    let t = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", master)).is_err() {
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "the list did not start"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A game server that answers over UDP (not on the list by itself).
fn game(bind: &str, port: u16) -> toon_server::ServerHandle {
    let cfg = ServerConfig {
        bind: bind.into(),
        port,
        http_enabled: false,
        bots: 0,
        public: Some(false),
        master: String::new(),
        data_dir: std::env::temp_dir()
            .join(format!("tw-master-addr-{port}"))
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    toon_server::start(cfg, None).expect("server starts")
}

#[test]
fn behind_a_proxy_the_list_takes_the_address_from_its_header() {
    no_proxy();
    let (mp, gp) = (port(0), port(1));
    // (a list for one network: 127.0.0.2 is this machine too; the game server listens
    // there, so its answers come from there. Where the system has IPv6 the list listens on
    // "::" and the request from 127.0.0.1 comes as ::ffff:127.0.0.1)
    std::thread::spawn(move || toon_server::master::run_master_with("::", mp, true));
    wait_up(mp);
    let _g = game("127.0.0.2", gp);
    let v = announce(mp, gp, Some("127.0.0.2"));
    assert_eq!(v["listed"], true, "{v}");
    assert_eq!(v["addr"], format!("127.0.0.2:{gp}"), "{v}");
    assert_eq!(listed(mp), vec![format!("127.0.0.2:{gp}")]);
    // without the header: this machine's address, in its plain form
    let v = announce(mp, gp, None);
    assert_eq!(v["addr"], format!("127.0.0.1:{gp}"), "{v}");
    assert!(!v["addr"].as_str().unwrap().contains("::ffff"), "{v}");
}

#[test]
fn addresses_off_the_internet_are_not_listed() {
    no_proxy();
    let (mp, gp) = (port(2), port(3));
    std::thread::spawn(move || toon_server::master::run_master("::", mp));
    wait_up(mp);
    let _g = game("0.0.0.0", gp);
    for header in [None, Some("192.168.1.20")] {
        let v = announce(mp, gp, header);
        assert_eq!(v["listed"], false, "{v}");
        assert_eq!(v["code"], "private", "{v}");
        assert!(
            v["error"].as_str().unwrap().contains("public_addr"),
            "no way out said: {v}"
        );
    }
    assert!(listed(mp).is_empty());
}

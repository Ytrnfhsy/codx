//! The public list finds a server for a squad: game servers announce what they are doing
//! (mode, players, match), and a squad's leader who asks to search is sent to the one
//! that fits.

use serde_json::{json, Value};
use std::time::{Duration, Instant};
use toon_server::config::{RotationEntry, ServerConfig};
use toon_server::party::call_master;

fn port(k: u16) -> u16 {
    29350 + k * 3 + (std::process::id() % 40) as u16 * 10
}

fn server(mode: &str, map: &str, port: u16, master: &str) -> toon_server::ServerHandle {
    let cfg = ServerConfig {
        port,
        http_enabled: false,
        bots: 0,
        public: Some(true),
        master: master.into(),
        data_dir: std::env::temp_dir()
            .join(format!("tw-master-party-{mode}-{port}"))
            .to_string_lossy()
            .into(),
        rotation: vec![RotationEntry {
            map: map.into(),
            mode: mode.into(),
        }],
        ..Default::default()
    };
    toon_server::start(cfg, None).expect("server starts")
}

fn list(master: &str) -> Vec<Value> {
    let text = toon_server::outbound::agent(Duration::from_secs(3))
        .get(&format!("http://{master}/servers"))
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .unwrap_or_default();
    serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)["servers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn party(master: &str, token: &str, name: &str, op: Value) -> Value {
    let mut v = op;
    v["token"] = json!(token);
    v["name"] = json!(name);
    v["protocol"] = json!(toon_shared::consts::PROTOCOL_VERSION);
    call_master(master, &v).expect("the master answers")
}

#[test]
fn the_master_sends_a_squad_to_a_server_that_fits() {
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
    let mp = port(0);
    let master = format!("127.0.0.1:{mp}");
    std::thread::spawn(move || toon_server::master::run_master_with("127.0.0.1", mp, true));
    let (tp, bp) = (port(1), port(2));
    let _tdm = server("tdm", "depot", tp, &master);
    let _br = server("br", "island", bp, &master);

    // both listed, saying what they play (older games still find address and protocol)
    let t0 = Instant::now();
    let servers = loop {
        let l = list(&master);
        if l.len() == 2 && l.iter().all(|s| s["mode_id"].is_string()) {
            break l;
        }
        assert!(t0.elapsed() < Duration::from_secs(30), "listed: {l:?}");
        std::thread::sleep(Duration::from_millis(200));
    };
    for s in &servers {
        assert!(s["addr"].is_string() && s["protocol"].is_u64(), "{s}");
        assert_eq!(s["players"], 0, "{s}");
    }

    // Ann and Bob in one squad
    let (a, b) = ("a".repeat(32), "b".repeat(32));
    let pa = party(&master, &a, "Ann", json!({}))["me"].clone();
    let pb = party(&master, &b, "Bob", json!({}))["me"].clone();
    party(&master, &a, "Ann", json!({"op": "invite", "to": pb}));
    party(&master, &b, "Bob", json!({"op": "accept", "from": pa}));
    party(&master, &b, "Bob", json!({"op": "ready", "ready": true}));

    // a team fight: the depot
    party(&master, &a, "Ann", json!({"op": "mode", "mode": "tdm"}));
    let v = party(&master, &a, "Ann", json!({"op": "search"}));
    assert_eq!(v["party"]["go"]["addr"], format!("127.0.0.1:{tp}"), "{v}");
    let v = party(&master, &b, "Bob", json!({}));
    assert_eq!(v["party"]["go"]["addr"], format!("127.0.0.1:{tp}"), "{v}");

    // the battle royale: the island
    party(&master, &b, "Bob", json!({"op": "ready", "ready": true}));
    party(&master, &a, "Ann", json!({"op": "mode", "mode": "br"}));
    let v = party(&master, &a, "Ann", json!({"op": "search"}));
    assert_eq!(v["party"]["go"]["addr"], format!("127.0.0.1:{bp}"), "{v}");

    // sabotage: nothing plays it, and waiting would not help: told at once, and why
    party(&master, &b, "Bob", json!({"op": "ready", "ready": true}));
    party(&master, &a, "Ann", json!({"op": "mode", "mode": "sab"}));
    let v = party(&master, &a, "Ann", json!({"op": "search"}));
    assert_eq!(
        (v["party"]["state"].as_str(), v["party"]["why"].as_str()),
        (Some("nothing"), Some("mode")),
        "{v}"
    );
}

//! The public server list.
//!
//! * The master (`toon-server --master`) keeps the list: game servers announce themselves
//!   to it over HTTP every 10 seconds (and as soon as their mode, players or match change),
//!   and it puts one on the list only after asking it over UDP itself (so it is a real Toon
//!   Warfare server and can be reached from outside; asked again once a minute).
//!   A server it has not heard from for three minutes drops off. What a server says of
//!   itself (mode, players, state) lets the master find one for a squad.
//! * A game server with `"public": true` announces itself to its `master`.
//! * The game's server browser asks the master for the list and then each server for its
//!   name, map and players, as it does any other.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};
use toon_shared::consts::{PROTOCOL_VERSION, QUERY_MAGIC, QUERY_REPLY_MAGIC};

/// How often a game server says it is still there (and what it is doing).
const ANNOUNCE_EVERY: Duration = Duration::from_secs(10);
/// A listed server is asked over UDP again after this long.
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// A server not heard from for this long drops off the list.
const FORGET_AFTER: Duration = Duration::from_secs(180);
/// At most this many servers from one address.
const PER_IP: usize = 8;

struct Listed {
    last: Instant,
    protocol: u16,
    /// When it last answered over UDP.
    checked: Instant,
    /// What it said of itself (`netserver::info_json`; empty from an older server).
    info: Value,
}

impl Listed {
    fn seen(&self, addr: &SocketAddr) -> crate::party::Seen {
        let i = &self.info;
        crate::party::Seen {
            addr: addr.to_string(),
            protocol: self.protocol as u64,
            mode: i["mode_id"].as_str().unwrap_or("").to_string(),
            players: i["players"].as_u64().unwrap_or(0),
            max: i["max_players"].as_u64().unwrap_or(0),
            state: i["state"].as_str().unwrap_or("").to_string(),
            password: i["password"].as_bool().unwrap_or(false),
        }
    }
}

type List = Arc<Mutex<HashMap<SocketAddr, Listed>>>;

/// The master: serves the list on `bind:port` (TCP) until the process ends.
/// (`bind` "::" listens on IPv6 and, where the system allows it, IPv4 at once: a tunnel or
/// proxy that reaches "localhost" over either finds it; on a system without IPv6 it falls
/// back to IPv4 alone.)
pub fn run_master(bind: &str, port: u16) -> Result<(), String> {
    run_master_with(bind, port, false)
}

/// `run_master`; `allow_private`: servers at loopback and private addresses are listed
/// too (a list for one local network, or tests on one machine).
pub fn run_master_with(bind: &str, port: u16, allow_private: bool) -> Result<(), String> {
    let at = |b: &str| {
        if b.contains(':') {
            format!("[{b}]:{port}")
        } else {
            format!("{b}:{port}")
        }
    };
    let (server, used) = match Server::http(at(bind)) {
        Ok(s) => (s, at(bind)),
        Err(_) if bind == "::" => (
            Server::http(at("0.0.0.0")).map_err(|e| e.to_string())?,
            at("0.0.0.0"),
        ),
        Err(e) => return Err(e.to_string()),
    };
    println!("[master] каталог серверів слухає TCP {used}");
    let list: List = Default::default();
    let parties: Arc<Mutex<crate::party::Parties>> = Default::default();
    for req in server.incoming_requests() {
        let list = list.clone();
        let parties = parties.clone();
        // (each on its own thread: checking a server can take a couple of seconds)
        let _ = std::thread::Builder::new()
            .name("master-req".into())
            .spawn(move || handle(&list, &parties, req, allow_private));
    }
    Ok(())
}

fn json_resp(req: Request, code: u16, v: Value) {
    let h = Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap();
    let _ = req.respond(
        Response::from_string(v.to_string())
            .with_status_code(code)
            .with_header(h),
    );
}

/// The list's address as a URL: "https://host" or "http://host:port" as given, a bare
/// "host:port" over plain HTTP.
pub fn base_url(master: &str) -> String {
    let m = master.trim().trim_end_matches('/');
    if m.contains("://") {
        m.to_string()
    } else {
        format!("http://{m}")
    }
}

/// Where a request came from. Behind a proxy or a Cloudflare tunnel on this machine, the
/// address it passes on (Cloudflare's own header first: it cannot be set by the sender).
/// (On a socket for IPv6 and IPv4 at once an IPv4 client shows as "::ffff:a.b.c.d": every
/// address is put in its plain form first, or 127.0.0.1 would not read as this machine.)
fn client_ip(req: &Request) -> Option<IpAddr> {
    let direct = req.remote_addr()?.ip();
    Some(origin(direct, |name| {
        req.headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str().to_string())
    }))
}

/// `client_ip` from the connection's address and the request's headers.
fn origin(direct: IpAddr, header: impl Fn(&str) -> Option<String>) -> IpAddr {
    let direct = direct.to_canonical();
    if direct.is_loopback() {
        let ip = |name: &str| -> Option<IpAddr> {
            let v = header(name)?;
            let ip: IpAddr = v.split(',').next()?.trim().parse().ok()?;
            Some(ip.to_canonical())
        };
        if let Some(ip) = ip("CF-Connecting-IP")
            .or_else(|| ip("X-Real-IP"))
            .or_else(|| ip("X-Forwarded-For"))
        {
            return ip;
        }
    }
    direct
}

/// An address anybody on the internet can reach: not this machine, not a private
/// network's (10.x, 172.16-31.x, 192.168.x, 100.64-127.x, fc00::/7), not link-local.
pub fn is_public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => {
            let [x, y, ..] = a.octets();
            !(a.is_loopback()
                || a.is_private()
                || a.is_link_local()
                || a.is_unspecified()
                || a.is_broadcast()
                || a.is_documentation()
                || x == 100 && (64..128).contains(&y)
                || x == 0)
        }
        IpAddr::V6(a) => {
            !(a.is_loopback()
                || a.is_unspecified()
                || a.is_unique_local()
                || a.is_unicast_link_local())
        }
    }
}

/// The address a server announces itself at: the one it asked for (`public_addr`: an
/// IP, or IP:port), else the one its announcement came from, with its port.
fn listed_at(from: IpAddr, port: u16, asked: Option<&str>) -> Result<SocketAddr, String> {
    let Some(a) = asked.map(str::trim).filter(|a| !a.is_empty()) else {
        return Ok(SocketAddr::new(from.to_canonical(), port));
    };
    let addr = a
        .parse::<SocketAddr>()
        .or_else(|_| a.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, port)))
        .map_err(|_| format!("public_addr «{a}» is not an IP address (or IP:port)"))?;
    Ok(SocketAddr::new(addr.ip().to_canonical(), addr.port()))
}

fn handle(
    list: &List,
    parties: &Mutex<crate::party::Parties>,
    mut req: Request,
    allow_private: bool,
) {
    let url = req.url().split('?').next().unwrap_or("/").to_string();
    match (req.method().clone(), url.as_str()) {
        // the main lobby's squads
        (Method::Post, "/party") => {
            let Some(ip) = client_ip(&req) else {
                return json_resp(req, 400, json!({"error": "no address"}));
            };
            let mut body = String::new();
            let _ = req.as_reader().take(4096).read_to_string(&mut body);
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let servers: Vec<crate::party::Seen> = {
                let l = list.lock().unwrap_or_else(|e| e.into_inner());
                l.iter()
                    .filter(|(_, s)| s.last.elapsed() < FORGET_AFTER)
                    .map(|(a, s)| s.seen(a))
                    .collect()
            };
            let answer = parties
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .call(ip, &v, &servers);
            json_resp(req, 200, answer)
        }
        (Method::Post, "/announce") => {
            let Some(ip) = client_ip(&req) else {
                return json_resp(req, 400, json!({"error": "no address"}));
            };
            let mut body = String::new();
            let _ = req.as_reader().take(4096).read_to_string(&mut body);
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let Some(port) = v["port"].as_u64().filter(|p| (1..=65535).contains(p)) else {
                return json_resp(req, 400, json!({"error": "port?"}));
            };
            let protocol = v["protocol"].as_u64().unwrap_or(0) as u16;
            let addr = match listed_at(ip, port as u16, v["public_addr"].as_str()) {
                Ok(a) => a,
                Err(e) => {
                    return json_resp(
                        req,
                        200,
                        json!({"listed": false, "code": "bad_addr", "error": e}),
                    )
                }
            };
            // (players out on the internet could not reach it: no use listing it)
            if !allow_private && !is_public(addr.ip()) {
                return json_resp(
                    req,
                    200,
                    json!({
                        "listed": false,
                        "addr": addr.to_string(),
                        "code": "private",
                        "error": format!(
                            "{} is not an internet address (this machine or a private network): \
                             the list sees the server so when both are on one machine or one \
                             network. Set \"public_addr\" in server.json to the server's \
                             public IP",
                            addr.ip()
                        ),
                    }),
                );
            }
            // (only the few fields the list shows, and nothing long)
            let mut info = json!({});
            for k in ["name", "map_id", "mode_id", "state"] {
                if let Some(s) = v["info"][k].as_str() {
                    info[k] = json!(s.chars().take(64).collect::<String>());
                }
            }
            for k in ["players", "bots", "max_players"] {
                if let Some(n) = v["info"][k].as_u64() {
                    info[k] = json!(n.min(255));
                }
            }
            if let Some(b) = v["info"]["password"].as_bool() {
                info["password"] = json!(b);
            }
            let fresh = {
                let mut l = list.lock().unwrap();
                l.retain(|_, s| s.last.elapsed() < FORGET_AFTER);
                let mine = l
                    .keys()
                    .filter(|a| a.ip() == addr.ip() && **a != addr)
                    .count();
                if mine >= PER_IP {
                    return json_resp(
                        req,
                        429,
                        json!({"listed": false, "code": "too_many", "error": "too many servers from this address"}),
                    );
                }
                l.get(&addr)
                    .is_some_and(|s| s.protocol == protocol && s.checked.elapsed() < CHECK_EVERY)
            };
            // a real server, reachable from outside? (asked again once a minute)
            if !fresh && !answers(addr) {
                return json_resp(
                    req,
                    200,
                    json!({"listed": false, "addr": addr.to_string(), "code": "no_answer", "error": "no answer over UDP"}),
                );
            }
            let mut l = list.lock().unwrap();
            let checked = match l.get(&addr) {
                Some(s) if fresh => s.checked,
                _ => Instant::now(),
            };
            l.insert(
                addr,
                Listed {
                    last: Instant::now(),
                    protocol,
                    checked,
                    info,
                },
            );
            drop(l);
            json_resp(req, 200, json!({"listed": true, "addr": addr.to_string()}))
        }
        (Method::Get, "/servers") | (Method::Head, "/servers") => {
            let mut l = list.lock().unwrap();
            l.retain(|_, s| s.last.elapsed() < FORGET_AFTER);
            let servers: Vec<Value> = l
                .iter()
                .map(|(a, s)| {
                    // (older games read only the address and the protocol)
                    let mut v = s.info.clone();
                    v["addr"] = json!(a.to_string());
                    v["protocol"] = json!(s.protocol);
                    v
                })
                .collect();
            json_resp(req, 200, json!({ "servers": servers }))
        }
        (Method::Get, "/") => {
            let n = list.lock().unwrap().len();
            json_resp(
                req,
                200,
                json!({"service": "Toon Warfare server list", "servers": n, "list": "/servers"}),
            )
        }
        _ => json_resp(req, 404, json!({"error": "not found"})),
    }
}

/// Asks a game server over UDP, as the game's browser does.
fn answers(addr: SocketAddr) -> bool {
    let bind = if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let Ok(s) = UdpSocket::bind(bind) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(700)));
    let mut buf = [0u8; 4096];
    // (three tries: one lost datagram is no reason to leave a server off)
    for _ in 0..3 {
        if s.send_to(QUERY_MAGIC, addr).is_err() {
            return false;
        }
        while let Ok((n, from)) = s.recv_from(&mut buf) {
            let from = SocketAddr::new(from.ip().to_canonical(), from.port());
            if from == addr && n >= 4 && &buf[..4] == QUERY_REPLY_MAGIC {
                return true;
            }
        }
    }
    false
}

/// A game server's announcements while `on`, to `master` ("host:port"): every 10 s, and
/// as soon as what the list shows of it (`status`: mode, players, match) changes.
/// It says in the console when it gets on the list, and when the master cannot reach it.
/// `public_addr`: the address to be listed at, when the list would see another (empty:
/// the one the announcement comes from).
pub fn announcer(
    master: String,
    port: u16,
    public_addr: String,
    on: Arc<AtomicBool>,
    status: Arc<Mutex<Value>>,
) {
    let _ = std::thread::Builder::new()
        .name("announce".into())
        .spawn(move || {
            // (the first time, give the game a moment to answer the master's check)
            std::thread::sleep(Duration::from_secs(2));
            let mut last: Option<bool> = None;
            // what was said last time, and when
            let mut said: Option<(Value, Instant)> = None;
            loop {
                let info = status.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let shown = |i: &Value| {
                    ["mode_id", "map_id", "players", "max_players", "state", "password"]
                        .map(|k| i[k].clone())
                };
                let due = said.as_ref().is_none_or(|(i, at)| {
                    at.elapsed() >= ANNOUNCE_EVERY
                        || (shown(i) != shown(&info) && at.elapsed() >= Duration::from_secs(2))
                });
                if !on.load(Ordering::Relaxed) {
                    last = None;
                    said = None;
                } else if due {
                    said = Some((info.clone(), Instant::now()));
                    let url = format!("{}/announce", base_url(&master));
                    let mut body = json!({ "port": port, "protocol": PROTOCOL_VERSION, "info": info });
                    if !public_addr.trim().is_empty() {
                        body["public_addr"] = json!(public_addr.trim());
                    }
                    let body = body.to_string();
                    let result = crate::outbound::agent(Duration::from_secs(10))
                        .post(&url)
                        .set("Content-Type", "application/json")
                        .send_string(&body)
                        .ok()
                        .and_then(|r| r.into_string().ok())
                        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
                    let listed = result.as_ref().and_then(|v| v["listed"].as_bool());
                    if listed != last {
                        match (&result, listed) {
                            (_, Some(true)) => println!(
                                "[master] ✓ сервер у загальному каталозі ({master}) як {}",
                                result.as_ref().and_then(|v| v["addr"].as_str()).unwrap_or("?")
                            ),
                            (Some(v), _) => {
                                let why = v["error"].as_str().unwrap_or("?");
                                match v["code"].as_str() {
                                    Some("private") => println!(
                                        "[master] ⚠ каталог не взяв сервер: бачить його за адресою {}, а це не інтернет-адреса (та сама машина чи локальна мережа). Вкажи публічну IP сервера в \"public_addr\" у server.json ({why})",
                                        v["addr"].as_str().unwrap_or("?")
                                    ),
                                    Some("bad_addr") => println!(
                                        "[master] ⚠ каталог не взяв сервер: {why}"
                                    ),
                                    _ => println!(
                                        "[master] ⚠ каталог не може достукатися до сервера ({why}): відкрий UDP-порт {port} у брандмауері / на роутері"
                                    ),
                                }
                            }
                            (None, _) => println!(
                                "[master] ⚠ каталог {master} недоступний, спробую ще"
                            ),
                        }
                        last = listed;
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
}

/// What the public list holds for this game: the servers of its protocol, and how many
/// of other games' (newer or older) it left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub servers: Vec<String>,
    pub newer: usize,
    pub older: usize,
}

/// The game's browser: the servers the master lists (for this game's protocol), or why
/// there is no list (in a few words a player understands).
pub fn fetch_list(master: &str) -> Result<Catalog, String> {
    let url = format!("{}/servers", base_url(master));
    let text = crate::outbound::agent(Duration::from_secs(5))
        .get(&url)
        .call()
        .map_err(|e| crate::outbound::why(&e))?
        .into_string()
        .map_err(|e| e.to_string())?;
    read_list(&text)
}

/// The list as the master sends it.
pub fn read_list(text: &str) -> Result<Catalog, String> {
    use toon_shared::lang::t;
    let v: Value = serde_json::from_str(text).map_err(|_| {
        t(
            "відповідь не схожа на каталог",
            "the answer is not a server list",
        )
        .to_string()
    })?;
    let Some(all) = v["servers"].as_array() else {
        return Err(t(
            "відповідь не схожа на каталог",
            "the answer is not a server list",
        )
        .to_string());
    };
    let mut l = Catalog::default();
    for s in all {
        let Some(addr) = s["addr"].as_str() else {
            continue;
        };
        match s["protocol"].as_u64() {
            Some(p) if p == PROTOCOL_VERSION as u64 => l.servers.push(addr.to_string()),
            Some(p) if p > PROTOCOL_VERSION as u64 => l.newer += 1,
            _ => l.older += 1,
        }
    }
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This game's servers are listed; others are counted as newer or older; anything
    /// that is not a list says so.
    #[test]
    fn the_list_tells_other_versions_apart() {
        let p = PROTOCOL_VERSION;
        let text = serde_json::json!({"servers": [
            {"addr": "1.2.3.4:27015", "protocol": p},
            {"addr": "1.2.3.5:27015", "protocol": p + 1},
            {"addr": "1.2.3.6:27015", "protocol": p + 2},
            {"addr": "1.2.3.7:27015", "protocol": p - 1},
            {"addr": "1.2.3.8:27015"},
        ]})
        .to_string();
        let l = read_list(&text).unwrap();
        assert_eq!(l.servers, vec!["1.2.3.4:27015".to_string()]);
        assert_eq!((l.newer, l.older), (2, 2));
        assert!(read_list("<html>502 Bad Gateway</html>").is_err());
        assert!(read_list("{}").is_err());
        assert_eq!(read_list(r#"{"servers": []}"#).unwrap(), Catalog::default());
    }

    #[test]
    fn only_internet_addresses_are_public() {
        let public = |a: &str| is_public(a.parse().unwrap());
        for a in [
            "8.8.8.8",
            "::ffff:8.8.8.8",
            "2a01:4f8::1",
            "172.32.0.1",
            "100.128.0.1",
        ] {
            assert!(public(a), "{a}");
        }
        for a in [
            "127.0.0.1",
            "::ffff:127.0.0.1",
            "::1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.5",
            "::ffff:192.168.1.5",
            "100.64.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(!public(a), "{a}");
        }
    }

    #[test]
    fn the_listed_address_is_the_plain_one_or_the_one_asked_for() {
        let mapped: IpAddr = "::ffff:203.0.113.9".parse().unwrap();
        assert_eq!(
            listed_at(mapped, 27015, None).unwrap().to_string(),
            "203.0.113.9:27015"
        );
        assert_eq!(
            listed_at(mapped, 27015, Some("198.51.100.7"))
                .unwrap()
                .to_string(),
            "198.51.100.7:27015"
        );
        assert_eq!(
            listed_at(mapped, 27015, Some("198.51.100.7:27100"))
                .unwrap()
                .to_string(),
            "198.51.100.7:27100"
        );
        assert!(listed_at(mapped, 27015, Some("my.host")).is_err());
    }

    /// On a socket for IPv6 and IPv4 at once a proxy on this machine comes as
    /// "::ffff:127.0.0.1": its header still names the one it passes on.
    #[test]
    fn a_proxy_on_this_machine_is_seen_through_its_mapped_address() {
        let from_proxy = |direct: &str, cf: Option<&str>| {
            origin(direct.parse().unwrap(), |name| {
                (name == "CF-Connecting-IP")
                    .then(|| cf.map(String::from))
                    .flatten()
            })
            .to_string()
        };
        assert_eq!(
            from_proxy("::ffff:127.0.0.1", Some("203.0.113.9")),
            "203.0.113.9"
        );
        assert_eq!(from_proxy("127.0.0.1", Some("203.0.113.9")), "203.0.113.9");
        assert_eq!(from_proxy("::1", Some("::ffff:203.0.113.9")), "203.0.113.9");
        // no header: this machine, in its plain form
        assert_eq!(from_proxy("::ffff:127.0.0.1", None), "127.0.0.1");
        // from elsewhere a header proves nothing
        assert_eq!(
            from_proxy("::ffff:198.51.100.7", Some("203.0.113.9")),
            "198.51.100.7"
        );
    }
}

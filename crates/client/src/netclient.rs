//! UDP client side of the protocol, plus server info queries (LAN discovery / favourites).

use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Instant;
use toon_shared::consts::*;
use toon_shared::net::Channel;
use toon_shared::netsim::{Impair, Link};
use toon_shared::protocol::{C2S, S2C};

pub struct NetClient {
    sock: UdpSocket,
    pub server: SocketAddr,
    chan: Channel,
    pub last_recv: Instant,
    last_send: Instant,
    started: Instant,
    /// (Testing, `--net-lag` and the rest) the network made bad on purpose, both ways.
    pub link: Option<Link>,
    /// The name and password we came with (to come again on a new connection).
    hello: (String, String),
    /// Datagrams from the server as they came, each with when (`receiver`).
    inbox: std::sync::mpsc::Receiver<(Instant, Vec<u8>)>,
    /// Tells the receiving thread to stop.
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The number of the last correction of our position on this connection, said back
    /// with each input. The server counts them for each connection from nothing, so a new
    /// one (`again`) starts from nothing too.
    fixed: u16,
}

impl Drop for NetClient {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Takes the server's datagrams in as they come, on a thread of its own, and notes when
/// each came. The game takes them at its next frame, which may be long after (a slow
/// frame, a map being built): the time a snapshot came must be the network's, not the
/// frame's, or every hitch of the game reads as a hitch of the network (a higher
/// interpolation delay, «Bad network»).
fn receiver(
    sock: UdpSocket,
    server: SocketAddr,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::sync::mpsc::Receiver<(Instant, Vec<u8>)> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(100)));
    let _ = std::thread::Builder::new()
        .name("net-in".into())
        .spawn(move || {
            let mut buf = [0u8; 8192];
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                match sock.recv_from(&mut buf) {
                    Ok((n, from)) if from == server => {
                        if tx.send((Instant::now(), buf[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    // (an ICMP «port unreachable» from a server not up yet, on some
                    // systems an error on the next receive: keep listening)
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
                }
            }
        });
    rx
}

/// (Testing) how bad to make the network: set from the command line before connecting.
pub static IMPAIR: std::sync::OnceLock<Impair> = std::sync::OnceLock::new();

pub fn resolve(addr: &str) -> Result<SocketAddr, String> {
    let a = addr.trim();
    let with_port = if a.contains(':') && !a.ends_with(']') {
        a.to_string()
    } else {
        format!("{a}:{DEFAULT_PORT}")
    };
    with_port
        .to_socket_addrs()
        .map_err(|e| toon_shared::tr!("Невірна адреса «{a}»: {e}", "Bad address \"{a}\": {e}"))?
        .find(|s| s.is_ipv4())
        .or_else(|| with_port.to_socket_addrs().ok().and_then(|mut i| i.next()))
        .ok_or_else(|| toon_shared::tr!("Не вдалося знайти «{a}»", "Could not find \"{a}\""))
}

/// This installation's secret (from the settings), sent when connecting.
pub static PLAYER_SECRET: std::sync::OnceLock<[u8; 16]> = std::sync::OnceLock::new();
/// This installation's old number (from the settings; 0: none), sent when connecting.
pub static PLAYER_KEY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The squad we come with from the main lobby (0 = on our own): told to the server.
pub static PARTY_TAG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// How many are in that squad.
pub static PARTY_SIZE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

/// The squad we come with, as the server is told it (`None`: on our own).
pub fn squad_msg() -> Option<C2S> {
    use std::sync::atomic::Ordering::Relaxed;
    let tag = PARTY_TAG.load(Relaxed);
    (tag != 0).then(|| C2S::Squad {
        tag,
        size: PARTY_SIZE.load(Relaxed).clamp(1, 4),
        fill: true,
    })
}
/// A game on a server of our own, started from the main lobby: no side to choose.
pub static QUICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The main lobby found this server for us: we come ready to play.
pub static MATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl NetClient {
    pub fn connect(addr: &str, name: &str, password: &str) -> Result<NetClient, String> {
        let server = resolve(addr)?;
        let bind = if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let sock = UdpSocket::bind(bind).map_err(|e| e.to_string())?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let inbox = receiver(
            sock.try_clone().map_err(|e| e.to_string())?,
            server,
            stop.clone(),
        );
        let mut c = NetClient {
            inbox,
            stop,
            sock,
            server,
            chan: Channel::new(),
            last_recv: Instant::now(),
            last_send: Instant::now(),
            started: Instant::now(),
            link: IMPAIR
                .get()
                .filter(|i| i.active())
                .map(|i| Link::new(*i, true, 1)),
            hello: (name.to_string(), password.to_string()),
            fixed: 0,
        };
        c.chan.send_reliable(&C2S::Lang(toon_shared::lang::get()));
        // (before `Hello`: the places kept for the squad are ours)
        if let Some(m) = squad_msg() {
            c.chan.send_reliable(&m);
        }
        c.chan.send_reliable(&C2S::Hello {
            name: name.to_string(),
            password: password.to_string(),
            version: PROTOCOL_VERSION,
            game: GAME_VERSION.to_string(),
            key: PLAYER_KEY.load(std::sync::atomic::Ordering::Relaxed),
            secret: PLAYER_SECRET.get().copied().unwrap_or([0; 16]),
        });
        c.flush();
        Ok(c)
    }

    /// The same server again on a new connection (a new socket: the old one's network may
    /// be gone), as the same player.
    pub fn again(&self) -> Result<NetClient, String> {
        NetClient::connect(&self.server.to_string(), &self.hello.0, &self.hello.1)
    }

    pub fn send(&mut self, m: C2S) {
        self.chan.send_reliable(&m);
    }

    pub fn send_unreliable(&mut self, m: C2S) {
        self.chan.send_unreliable(&m);
    }

    /// The last correction's number on this connection (`InputState::fixed`): what we
    /// send from now on is from where it put us.
    pub fn fixed(&self) -> u16 {
        self.fixed
    }

    /// Sends a datagram now.
    pub fn flush(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let pkt = self.chan.build_packet(now);
        let spill = std::mem::take(&mut self.chan.spill);
        for d in std::iter::once(pkt).chain(spill) {
            match &mut self.link {
                Some(l) => l.send(now, d),
                None => {
                    let _ = self.sock.send_to(&d, self.server);
                }
            }
        }
        self.pump_out(now);
        self.last_send = Instant::now();
    }

    /// (A bad network) what of ours has got through by now goes out.
    fn pump_out(&mut self, now: f64) {
        if let Some(l) = &mut self.link {
            for d in l.sent_due(now) {
                let _ = self.sock.send_to(&d, self.server);
            }
        }
    }

    /// The share of the server's datagrams lost on the way here since the last call (None:
    /// too few due yet to tell).
    pub fn down_loss(&mut self) -> Option<f32> {
        self.chan.loss.take(15)
    }

    /// Bytes sent and received since connecting, and over how many seconds.
    pub fn traffic(&self) -> (u64, u64, f64) {
        (
            self.chan.bytes_sent,
            self.chan.bytes_recv,
            self.started.elapsed().as_secs_f64(),
        )
    }

    /// Reliable messages: how long they took to get through (s, mean and most).
    pub fn reliable_delay(&self) -> (f64, f64, u64) {
        let st = self.chan.rel_stats;
        (st.mean(), st.max, st.acked)
    }

    /// Sends at most every `interval` seconds.
    pub fn maybe_flush(&mut self, interval: f32) {
        if self.last_send.elapsed().as_secs_f32() >= interval {
            self.flush();
        }
    }

    pub fn poll(&mut self) -> Vec<S2C> {
        self.poll_timed().into_iter().map(|(_, m)| m).collect()
    }

    /// Everything the server sent since the last call, each with how long ago (s) it
    /// came (by the receiving thread's clock, not the game's frames).
    pub fn poll_timed(&mut self) -> Vec<(f64, S2C)> {
        let now = self.started.elapsed().as_secs_f64();
        self.pump_out(now);
        // (s since `started`)
        let mut datagrams: Vec<(f64, Vec<u8>)> = Vec::new();
        while let Ok((at, d)) = self.inbox.try_recv() {
            let at = at.duration_since(self.started).as_secs_f64();
            match &mut self.link {
                Some(l) => l.receive(at, d),
                None => datagrams.push((at, d)),
            }
        }
        if let Some(l) = &mut self.link {
            datagrams.extend(l.received_due_at(now));
        }
        let mut out = Vec::new();
        for (at, d) in datagrams {
            if let Some(msgs) = self.chan.receive::<S2C>(&d) {
                // (bare acks do not count: a server that has dropped us still answers
                // those)
                if !msgs.is_empty() {
                    self.last_recv = Instant::now();
                }
                let ago = (now - at).max(0.0);
                for m in msgs {
                    if let S2C::Correction { n, .. } = m {
                        self.fixed = n;
                    }
                    out.push((ago, m));
                }
            }
        }
        out
    }

    pub fn disconnect(&mut self) {
        self.chan.send_reliable(&C2S::Disconnect);
        for _ in 0..3 {
            self.flush();
        }
    }
}

#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub addr: String,
    pub name: String,
    pub map: String,
    pub mode: String,
    /// Short ids ("wreck", "tdm"), to show the names in our own language.
    pub map_id: String,
    pub mode_id: String,
    pub players: u64,
    pub bots: u64,
    pub max: u64,
    pub password: bool,
    pub ping_ms: u32,
    /// The server's protocol version, and its match state ("Warmup", "Playing"...).
    pub version: u64,
    pub state: String,
    /// Where the answer came from.
    from: Option<SocketAddr>,
}

impl ServerInfo {
    /// Map name in our language (the server's own name for maps we do not know).
    pub fn map_name(&self) -> &str {
        toon_shared::map::MapId::parse(&self.map_id).map_or(self.map.as_str(), |m| m.name())
    }
    pub fn mode_name(&self) -> &str {
        toon_shared::Mode::parse(&self.mode_id).map_or(self.mode.as_str(), |m| m.name())
    }
}

/// What to say about the public list: how many of its servers answered, or why there
/// are none (it could not be reached, or holds only other versions' servers); and
/// whether that is a problem. Nothing while it is still being asked.
pub fn catalog_line(
    c: &CatalogState,
    age: f32,
    answered: impl Fn(&[String]) -> usize,
) -> Option<(String, bool)> {
    use toon_shared::lang::t;
    use toon_shared::tr;
    match c {
        CatalogState::Off | CatalogState::Asking => None,
        CatalogState::Failed(why) => Some((
            tr!(
                "Загальний каталог недоступний: {why}",
                "The public list cannot be reached: {why}"
            ),
            true,
        )),
        CatalogState::Got(l) => {
            let n = l.servers.len();
            let others = if l.newer > 0 {
                tr!(
                    " · ще {} — новішої версії гри: онови гру",
                    " · {} more of a newer version: update the game",
                    l.newer
                )
            } else if l.older > 0 {
                tr!(
                    " · ще {} — старішої версії (сервери ще не оновлено)",
                    " · {} more of an older version (not updated yet)",
                    l.older
                )
            } else {
                String::new()
            };
            let got = answered(&l.servers);
            if n == 0 {
                let none = t(
                    "У загальному каталозі немає серверів цієї версії гри",
                    "The public list has no servers of this game's version",
                );
                return Some((format!("{none}{others}"), true));
            }
            // (servers that have not answered in a couple of seconds will not)
            if got == 0 && age > 2.5 {
                return Some((
                    tr!(
                        "Каталог: {n}, але жоден не відповів (UDP заблоковано? брандмауер, VPN, той самий роутер)",
                        "Public list: {n}, but none answered (UDP blocked? a firewall, a VPN, the same router)"
                    ),
                    true,
                ));
            }
            Some((
                tr!(
                    "Каталог: {got} з {n}{others}",
                    "Public list: {got} of {n}{others}"
                ),
                l.newer > 0,
            ))
        }
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use toon_server::master::Catalog;

    /// An empty list is never left unexplained.
    #[test]
    fn an_empty_list_says_why() {
        assert_eq!(catalog_line(&CatalogState::Asking, 1.0, |_| 0), None);
        let failed = CatalogState::Failed("TLS".into());
        let (text, bad) = catalog_line(&failed, 1.0, |_| 0).unwrap();
        assert!(bad && text.contains("TLS"), "{text}");
        let newer = CatalogState::Got(Catalog {
            servers: vec![],
            newer: 2,
            older: 0,
        });
        let (text, bad) = catalog_line(&newer, 3.0, |_| 0).unwrap();
        assert!(bad && text.contains('2'), "{text}");
        let silent = CatalogState::Got(Catalog {
            servers: vec!["1.2.3.4:27015".into()],
            newer: 0,
            older: 0,
        });
        assert_eq!(catalog_line(&silent, 1.0, |_| 0).map(|l| l.1), Some(false));
        let (text, bad) = catalog_line(&silent, 3.0, |_| 0).unwrap();
        assert!(bad && text.contains("UDP"), "{text}");
        let fine = catalog_line(&silent, 3.0, |_| 1).unwrap();
        assert!(!fine.1, "{fine:?}");
    }
}

/// Non-blocking server browser: sends info queries and collects replies.
pub struct Browser {
    sock: Option<UdpSocket>,
    sent: Instant,
    pub results: Vec<ServerInfo>,
    /// Addresses we asked (as typed) and where they resolved to, so a reply is listed
    /// under the name the player knows it by (a domain stays a domain). Filled by
    /// background threads: looking up a domain can take seconds.
    /// (and when each was asked, for its ping).
    asked: std::sync::Arc<std::sync::Mutex<Vec<(SocketAddr, String, Instant)>>>,
    /// What the public list said (filled by a background thread).
    catalog: std::sync::Arc<std::sync::Mutex<CatalogState>>,
}

/// The public list, as far as the browser got with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CatalogState {
    /// None asked (no list's address in the settings).
    #[default]
    Off,
    Asking,
    Got(toon_server::master::Catalog),
    Failed(String),
}

impl Browser {
    pub fn new() -> Browser {
        let sock = UdpSocket::bind("0.0.0.0:0").ok();
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
            let _ = s.set_broadcast(true);
        }
        Browser {
            sock,
            sent: Instant::now(),
            results: Vec::new(),
            asked: Default::default(),
            catalog: Default::default(),
        }
    }

    /// Queries the given addresses, the public list's servers (from `master`, unless
    /// empty) and broadcasts on the LAN.
    pub fn refresh(&mut self, addrs: &[String], master: &str) {
        self.results.clear();
        // a fresh list: answers to an earlier refresh still being looked up are dropped
        self.asked = Default::default();
        self.catalog = Default::default();
        self.sent = Instant::now();
        let Some(s) = &self.sock else { return };
        for a in addrs {
            let (Ok(sock), asked, a) = (s.try_clone(), self.asked.clone(), a.clone()) else {
                continue;
            };
            std::thread::spawn(move || {
                if let Ok(sa) = resolve(&a) {
                    if let Ok(mut l) = asked.lock() {
                        l.push((sa, a.trim().to_string(), Instant::now()));
                    }
                    let _ = sock.send_to(QUERY_MAGIC, sa);
                }
            });
        }
        let master = master.trim().to_string();
        if let (false, Ok(sock)) = (master.is_empty(), s.try_clone()) {
            let (asked, catalog) = (self.asked.clone(), self.catalog.clone());
            if let Ok(mut c) = catalog.lock() {
                *c = CatalogState::Asking;
            }
            std::thread::spawn(move || {
                let got = toon_server::master::fetch_list(&master);
                let list = got.as_ref().map(|c| c.servers.clone()).unwrap_or_default();
                if let Ok(mut c) = catalog.lock() {
                    *c = match got {
                        Ok(l) => CatalogState::Got(l),
                        Err(e) => CatalogState::Failed(e),
                    };
                }
                for a in list {
                    let Ok(sa) = a.parse::<SocketAddr>() else {
                        continue;
                    };
                    if let Ok(mut l) = asked.lock() {
                        // (one we already asked by name keeps its name)
                        if l.iter().any(|(x, _, _)| *x == sa) {
                            continue;
                        }
                        l.push((sa, a.clone(), Instant::now()));
                    }
                    let _ = sock.send_to(QUERY_MAGIC, sa);
                }
            });
        }
        let _ = s.send_to(QUERY_MAGIC, ("255.255.255.255", DEFAULT_PORT));
    }

    /// What the public list said so far.
    pub fn catalog(&self) -> CatalogState {
        self.catalog.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// A line on the public list for under the servers (and whether it tells of a
    /// problem), once there is something to say: why it is empty, or how many it gave.
    pub fn catalog_line(&self) -> Option<(String, bool)> {
        let answered = |servers: &[String]| {
            self.results
                .iter()
                .filter(|r| servers.contains(&r.addr))
                .count()
        };
        catalog_line(&self.catalog(), self.age(), answered)
    }

    /// Seconds since the last refresh (servers that have not answered by now are down).
    pub fn age(&self) -> f32 {
        self.sent.elapsed().as_secs_f32()
    }

    pub fn poll(&mut self) {
        let Some(s) = &self.sock else { return };
        let mut buf = [0u8; 4096];
        while let Ok((n, from)) = s.recv_from(&mut buf) {
            if n < 4 || &buf[..4] != QUERY_REPLY_MAGIC {
                continue;
            }
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[4..n]) else {
                continue;
            };
            let port = v["port"].as_u64().unwrap_or(from.port() as u64);
            let asked = self.asked.lock().ok().and_then(|l| {
                l.iter()
                    .find(|(sa, _, _)| *sa == from)
                    .map(|(_, t, at)| (t.clone(), *at))
            });
            let typed = asked.as_ref().map(|a| a.0.clone());
            let ping_ms = asked.map_or(self.sent, |a| a.1).elapsed().as_millis() as u32;
            // one row per server: a LAN broadcast answer may come before the direct one
            if let Some(r) = self.results.iter_mut().find(|r| r.from == Some(from)) {
                if let Some(t) = typed {
                    r.addr = t;
                }
                continue;
            }
            let addr = typed.unwrap_or_else(|| format!("{}:{}", from.ip(), port));
            self.results.push(ServerInfo {
                addr,
                name: v["name"].as_str().unwrap_or("?").to_string(),
                map: v["map"].as_str().unwrap_or("?").to_string(),
                mode: v["mode"].as_str().unwrap_or("?").to_string(),
                map_id: v["map_id"].as_str().unwrap_or("").to_string(),
                mode_id: v["mode_id"].as_str().unwrap_or("").to_string(),
                players: v["players"].as_u64().unwrap_or(0),
                bots: v["bots"].as_u64().unwrap_or(0),
                max: v["max_players"].as_u64().unwrap_or(0),
                password: v["password"].as_bool().unwrap_or(false),
                ping_ms,
                version: v["version"].as_u64().unwrap_or(0),
                state: v["state"].as_str().unwrap_or("").to_string(),
                from: Some(from),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use toon_shared::Team;

    fn talk(net: &mut NetClient, secs: f32) -> Vec<S2C> {
        let mut got = Vec::new();
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < secs {
            net.flush();
            got.extend(net.poll());
            std::thread::sleep(Duration::from_millis(15));
        }
        got
    }

    fn welcomed(got: &[S2C]) -> Option<u8> {
        got.iter().find_map(|m| match m {
            S2C::Welcome { id, .. } => Some(*id),
            _ => None,
        })
    }

    fn spawned(got: &[S2C]) -> Option<([f32; 3], u16)> {
        got.iter().find_map(|m| match m {
            S2C::Spawned { pos, life, .. } => Some((*pos, *life)),
            _ => None,
        })
    }

    /// An input 30 m off where we stand (the server puts it back), numbered as `fixed`;
    /// the correction numbers that came for it.
    fn jump_off(
        net: &mut NetClient,
        seq: u32,
        (pos, life): ([f32; 3], u16),
        fixed: u16,
    ) -> Vec<u16> {
        net.send_unreliable(C2S::Input(toon_shared::protocol::InputState {
            seq,
            life,
            pos: [pos[0] + 30.0, pos[1], pos[2]],
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            stance: 0,
            flags: toon_shared::protocol::flags::ON_GROUND,
            slot: 0,
            interp_ms: 100,
            snap_ack: 0,
            at: seq as f64 / 30.0,
            fixed,
        }));
        talk(net, 0.5)
            .into_iter()
            .filter_map(|m| match m {
                S2C::Correction { n, .. } => Some(n),
                _ => None,
            })
            .collect()
    }

    /// The server counts its corrections of our position for each connection from
    /// nothing (an input numbered before the last one is from where we no longer are, and
    /// not taken): a game come back on a new connection after a short drop counts from
    /// nothing too, or nothing it sends is taken and it stands still on the server.
    #[test]
    fn corrections_are_counted_for_each_connection() {
        let _ = PLAYER_SECRET.set([0x51; 16]);
        let port = 28090 + (std::process::id() % 40) as u16;
        let cfg = toon_server::config::ServerConfig {
            ready_check: false,
            port,
            http_enabled: false,
            bots: 0,
            min_players: 1,
            data_dir: std::env::temp_dir()
                .join("tw-client-fixed")
                .to_string_lossy()
                .into(),
            ..Default::default()
        };
        let mut server = toon_server::start(cfg, None).expect("server starts");
        let addr = format!("127.0.0.1:{port}");
        let mut first = NetClient::connect(&addr, "Повернення", "").unwrap();
        first.send(C2S::JoinTeam(Some(Team::Axis)));
        first.send(C2S::SetLoadout(toon_shared::weapons::DEFAULT_CLASSES[0].1));
        let mut here = None;
        let t = Instant::now();
        while here.is_none() && t.elapsed() < Duration::from_secs(10) {
            here = spawned(&talk(&mut first, 0.2));
        }
        let here = here.expect("spawned");
        assert_eq!(first.fixed(), 0);
        let fixed = first.fixed();
        assert_eq!(jump_off(&mut first, 1, here, fixed), vec![1]);
        assert_eq!(first.fixed(), 1, "the number is kept");
        // the network went away for a while; the place was kept, as it was
        std::thread::sleep(Duration::from_millis(500));
        let mut second = first.again().unwrap();
        // (in a team match it was off the field meanwhile and comes on again)
        let (mut back, mut here) = (false, None);
        let t = Instant::now();
        while here.is_none() && t.elapsed() < Duration::from_secs(10) {
            let got = talk(&mut second, 0.2);
            back |= welcomed(&got).is_some();
            here = spawned(&got);
        }
        assert!(back, "back");
        let here = here.expect("on the field again");
        assert_eq!(second.fixed(), 0, "a new connection counts from nothing");
        let fixed = second.fixed();
        // (the old connection's number: from before, not taken, nothing put back)
        assert_eq!(jump_off(&mut second, 1, here, 1), Vec::<u16>::new());
        assert_eq!(jump_off(&mut second, 2, here, fixed), vec![1], "taken");
        server.shutdown();
    }

    /// A game whose server went silent comes again on a new connection (`again`) as the
    /// same player, straight away; another with the secret takes the place from one that
    /// plays, which is told why (and not to come back by itself).
    #[test]
    fn a_new_connection_comes_back_as_the_same_player() {
        let _ = PLAYER_SECRET.set([0x51; 16]);
        let port = 28050 + (std::process::id() % 40) as u16;
        let cfg = toon_server::config::ServerConfig {
            ready_check: false,
            port,
            http_enabled: false,
            bots: 2,
            min_players: 1,
            data_dir: std::env::temp_dir()
                .join("tw-client-rejoin")
                .to_string_lossy()
                .into(),
            ..Default::default()
        };
        let mut server = toon_server::start(cfg, None).expect("server starts");
        let addr = format!("127.0.0.1:{port}");
        let mut first = NetClient::connect(&addr, "Повернення", "").unwrap();
        first.send(C2S::JoinTeam(Some(Team::Axis)));
        let got = talk(&mut first, 1.5);
        let id = welcomed(&got).expect("welcomed");
        let kept = got
            .iter()
            .find_map(|m| match m {
                S2C::Welcome { settings, .. } => Some(settings.reconnect),
                _ => None,
            })
            .unwrap();
        assert!(kept > 0.0, "the server says it keeps a place");
        // the network went away for a while
        std::thread::sleep(Duration::from_millis(500));
        let mut second = first.again().unwrap();
        let got = talk(&mut second, 1.5);
        assert_eq!(welcomed(&got), Some(id), "the same player");
        assert!(got.iter().any(|m| matches!(m, S2C::TeamSet(Team::Axis))));
        // a third while the second plays
        let mut third = second.again().unwrap();
        let (mut why, mut took) = (None, None);
        let t = Instant::now();
        while (why.is_none() || took.is_none()) && t.elapsed() < Duration::from_secs(2) {
            second.flush();
            why = why.or(second.poll().into_iter().find_map(|m| match m {
                S2C::Bye(toon_shared::protocol::Farewell::Kicked(r)) => Some(r),
                _ => None,
            }));
            third.flush();
            took = took.or(welcomed(&third.poll()));
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(took, Some(id), "the third takes the place");
        let why = why.expect("the second is told");
        assert!(!crate::game::playing_elsewhere(&why), "{why}");
        server.shutdown();
    }
}

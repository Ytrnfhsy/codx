//! UDP networking and the fixed-rate server loop.
// Datagrams come from anyone: nothing here may panic on what they hold.
#![warn(clippy::unwrap_used)]

use crate::game::{Dest, Game};
use crate::AdminMsg;
use serde_json::json;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};
use toon_shared::consts::*;
use toon_shared::net::Channel;
use toon_shared::netsim::{Impair, Link};
use toon_shared::prof;
use toon_shared::protocol::{Farewell, C2S, S2C};

/// (Testing, `--net-lag` and the rest) the network to every client made bad on purpose,
/// both ways: set before the server starts.
pub static IMPAIR: std::sync::OnceLock<Impair> = std::sync::OnceLock::new();

/// A silent client is dropped after this long (its game waits as long for us).
const TIMEOUT: f64 = 30.0;

struct Conn {
    chan: Channel,
    id: Option<u8>,
    last_recv: f64,
    closing: Option<f64>,
    /// Language announced before `Hello`.
    lang: toon_shared::lang::Lang,
    /// The squad from the main lobby announced before `Hello` (tag, size, fill).
    squad: Option<(u64, u8, bool)>,
    /// Bytes sent and received up to the last tick (the profiler counts each tick's).
    counted: (u64, u64),
    /// The snapshots sent lately, to tell the next ones against (`delta`).
    snaps: toon_shared::delta::Sender,
}

pub fn info_json(g: &Game) -> serde_json::Value {
    json!({
        "name": g.cfg.name,
        "map": g.map.name,
        "map_id": g.map.id.short(),
        "mode": g.mode.name(),
        "mode_id": g.mode.short(),
        "players": g.players.iter().flatten().filter(|p| !p.is_bot()).count(),
        "bots": g.players.iter().flatten().filter(|p| p.is_bot()).count(),
        "max_players": g.max_players(),
        "password": !g.cfg.password.is_empty(),
        "state": format!("{:?}", g.state),
        "scores": g.scores,
        "time_left": g.time_left(),
        "version": PROTOCOL_VERSION,
        "game_version": GAME_VERSION,
        "port": g.cfg.port,
    })
}

pub fn state_json(g: &Game) -> serde_json::Value {
    let mut v = state_json_raw(g);
    crate::config::round_json(&mut v);
    v
}

fn state_json_raw(g: &Game) -> serde_json::Value {
    let players: Vec<_> = g
        .players
        .iter()
        .flatten()
        .map(|p| {
            json!({
                "id": p.id, "name": p.name, "team": g.side_name(p), "team_id": p.team.index(),
                "score": p.score, "kills": p.kills, "deaths": p.deaths, "assists": p.assists,
                "ping": if p.is_bot() { 0 } else { (p.ping * 1000.0) as u32 },
                "ip": p.ip, "bot": p.is_bot(), "alive": p.alive, "key": p.stats_key(),
                "in_plane": p.in_plane, "place": p.br_place, "squad": p.squad,
            })
        })
        .collect();
    json!({
        "info": info_json(g),
        "players": players,
        "settings": {
            "score_limit": g.cfg.tdm.score_limit,
            "time_limit": g.cfg.tdm.time_limit,
            "sab_time": g.cfg.sab.time_limit,
            "rounds": g.cfg.sab.rounds_to_win,
            "bomb_timer": g.cfg.sab.bomb_timer,
            "friendly_fire": g.cfg.friendly_fire,
            "auto_balance": g.cfg.auto_balance,
            "bots": g.cfg.bots,
            "bot_skill": g.cfg.bot_skill,
            "spawn_protection": g.cfg.spawn_protection,
            "max_players": g.cfg.max_players,
            "br_bots": g.cfg.br.bots,
            "br_max_players": g.cfg.br.max_players,
            "br_bleed_time": g.cfg.br.bleed_time,
            "br_revive_time": g.cfg.br.revive_time,
            "br_revive_hp": g.cfg.br.revive_hp,
            "motd": g.cfg.motd,
            "has_password": !g.cfg.password.is_empty(),
        },
        "rotation": g.cfg.rotation.iter().map(|r| format!("{} {}", r.map, r.mode)).collect::<Vec<_>>(),
        "rotation_idx": g.rotation_idx,
        "bans": g.bans.list,
        "log": g.log.iter().rev().take(150).collect::<Vec<_>>(),
        "tuning": g.tuning,
        "tuning_fields": {
            "movement": toon_shared::tuning::MoveTuning::FIELDS,
            "grenade": toon_shared::tuning::GrenadeTuning::FIELDS,
            "streaks": toon_shared::tuning::StreakTuning::FIELDS,
            "bot_level": toon_shared::tuning::BotLevel::FIELDS,
            "weapon": toon_shared::tuning::WeaponStats::FIELDS,
        },
        "weapon_names": toon_shared::weapons::WeaponId::all().map(|w| (w.key(), w.def().name())).collect::<Vec<_>>(),
    })
}

/// Who is on the server now, by record key: (player id, seconds since joining).
fn online(g: &Game) -> HashMap<String, u8> {
    g.players
        .iter()
        .flatten()
        .filter(|p| !p.is_bot())
        .map(|p| (p.stats_key(), p.id))
        .collect()
}

/// The admin's list of everybody who has played here, the latest first.
pub fn players_json(g: &Game) -> serde_json::Value {
    let on = online(g);
    let now = crate::registry::unix_now();
    let mut rows: Vec<_> = g
        .registry
        .players
        .iter()
        .map(|(key, e)| {
            let ip = e.ips.iter().max_by_key(|s| s.last).map(|s| s.ip.clone()).unwrap_or_default();
            let geo = g.registry.country(&ip).unwrap_or_default();
            let play = e.play_secs + e.online_since.map_or(0, |s| now.saturating_sub(s));
            json!({
                "key": key, "name": e.name, "first": e.first_seen, "last": e.last_seen,
                "sessions": e.sessions, "play": play, "ip": ip, "cc": geo.cc, "country": geo.country,
                "kills": e.fight.kills, "deaths": e.fight.deaths, "chat": e.chat.len(),
                "online": on.get(key).copied(),
            })
        })
        .collect();
    rows.sort_by_key(|r| {
        std::cmp::Reverse((r["online"].is_number(), r["last"].as_u64().unwrap_or(0)))
    });
    json!({ "players": rows, "geoip": g.registry.lookup })
}

/// One player's whole record for the admin.
pub fn player_json(g: &Game, key: &str) -> serde_json::Value {
    let Some(e) = g.registry.players.get(key) else {
        return json!({ "error": "not found" });
    };
    let now = crate::registry::unix_now();
    let geo = |ip: &str| g.registry.country(ip).unwrap_or_default();
    let mut ips = e.ips.clone();
    ips.sort_by_key(|s| std::cmp::Reverse(s.last));
    let live = online(g).get(key).and_then(|&id| g.p(id)).map(|p| {
        json!({
            "id": p.id, "team": g.side_name(p), "score": p.score, "kills": p.kills,
            "deaths": p.deaths, "ping": (p.ping * 1000.0) as u32, "alive": p.alive,
        })
    });
    json!({
        "key": key,
        "name": e.name,
        "names": e.names,
        "first": e.first_seen,
        "last": e.last_seen,
        "sessions": e.sessions,
        "play": e.play_secs + e.online_since.map_or(0, |s| now.saturating_sub(s)),
        "online": live,
        "ips": ips.iter().map(|s| {
            let c = geo(&s.ip);
            json!({ "ip": s.ip, "first": s.first, "last": s.last, "times": s.times, "cc": c.cc, "country": c.country })
        }).collect::<Vec<_>>(),
        "visits": e.visits.iter().rev().collect::<Vec<_>>(),
        "chat": e.chat.iter().rev().collect::<Vec<_>>(),
        "fight": e.fight,
        "br": g.br_stats.by_name.get(key),
        "banned": e.ips.iter().any(|s| g.bans.find(&s.ip).is_some()),
    })
}

pub fn run(socket: UdpSocket, mut game: Game, admin_rx: Receiver<AdminMsg>, stop: Arc<AtomicBool>) {
    socket.set_nonblocking(true).expect("nonblocking socket");
    let mut conns: HashMap<SocketAddr, Conn> = HashMap::new();
    let start = Instant::now();
    let tick = Duration::from_secs_f64(1.0 / TICK_RATE as f64);
    let mut next = Instant::now();
    let mut buf = vec![0u8; 8192];
    // (testing) each client's bad network, `IMPAIR`
    let impair = IMPAIR.get().copied().filter(Impair::active);
    let mut links: HashMap<SocketAddr, Link> = HashMap::new();
    let mut next_net_report = 30.0;
    // players taken over by a new connection with their secret
    let mut taken_over: Vec<(u8, SocketAddr)> = Vec::new();
    let mut last_pass = 0.0;

    while !stop.load(Ordering::Relaxed) {
        let now = start.elapsed().as_secs_f64();
        // a pass later than its tick (a slow tick, the machine busy elsewhere): the
        // players ran on meanwhile, their budgets too, before what they sent is judged
        let late = (now - last_pass) as f32 - TICK_DT;
        last_pass = now;
        if late > 0.005 {
            prof::time("late passes (ms)", late as f64 * 1000.0);
            game.catch_up(late);
        }

        // ---- receive
        let receive = prof::scope("net: receive");
        let mut incoming: Vec<(SocketAddr, Vec<u8>)> = Vec::new();
        loop {
            match socket.recv_from(&mut buf) {
                Ok((n, addr)) => {
                    let data = &buf[..n];
                    if data.starts_with(QUERY_MAGIC) {
                        let mut reply = QUERY_REPLY_MAGIC.to_vec();
                        reply.extend_from_slice(info_json(&game).to_string().as_bytes());
                        let _ = socket.send_to(&reply, addr);
                        continue;
                    }
                    // (testing: a bad network on purpose, `--net-lag` and the rest)
                    match impair {
                        Some(imp) if links.len() < 128 || links.contains_key(&addr) => {
                            let salt = links.len() as u64 + 1;
                            links
                                .entry(addr)
                                .or_insert_with(|| Link::new(imp, false, salt))
                                .receive(now, data.to_vec());
                        }
                        Some(_) => {}
                        None => incoming.push((addr, data.to_vec())),
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e)
                    if e.kind() == ErrorKind::ConnectionReset
                        || e.kind() == ErrorKind::Interrupted =>
                {
                    continue
                }
                Err(e) => {
                    eprintln!("[net] помилка сокета: {e}");
                    break;
                }
            }
        }
        for (addr, l) in links.iter_mut() {
            incoming.extend(l.received_due(now).into_iter().map(|d| (*addr, d)));
        }
        for (addr, data) in incoming {
            let data = &data[..];
            let fresh = !conns.contains_key(&addr);
            if fresh {
                if conns.len() >= 128 {
                    continue;
                }
                conns.insert(
                    addr,
                    Conn {
                        counted: (0, 0),
                        snaps: Default::default(),
                        chan: Channel::new(),
                        lang: Default::default(),
                        squad: None,
                        id: None,
                        last_recv: now,
                        closing: None,
                    },
                );
            }
            // (there just now, or made above)
            let Some(conn) = conns.get_mut(&addr) else {
                continue;
            };
            let Some(msgs) = conn.chan.receive::<C2S>(data) else {
                // junk from an unknown address takes no connection slot
                if fresh {
                    conns.remove(&addr);
                }
                continue;
            };
            conn.last_recv = now;
            if let Some(id) = conn.id {
                // (a lost datagram may have held a shot: `Game::shot_late`)
                if conn.chan.loss.take_missed() > 0 {
                    game.datagram_missed(id);
                }
            }
            for m in msgs {
                match (conn.id, m) {
                    (
                        None,
                        C2S::Hello {
                            name,
                            password,
                            version,
                            game: client_game,
                            key,
                            secret,
                        },
                    ) => {
                        if conn.closing.is_some() {
                            continue;
                        }
                        let ident = crate::game::identity(secret).unwrap_or_default();
                        // somebody here as this identity already: the same player's game
                        // come again (it crashed, or they started it on another computer):
                        // the new one takes the place at once, the old connection is told
                        if let Some(live) = game.present_as(&ident) {
                            taken_over.push((live, addr));
                            game.drop_player(live);
                        }
                        // coming back to a place kept for them
                        let back = game.held_for(&ident).map(|id| {
                            (
                                id,
                                game.reattach(
                                    id,
                                    addr,
                                    &password,
                                    version,
                                    &client_game,
                                    conn.lang,
                                ),
                            )
                        });
                        let joined = match back {
                            Some((id, r)) => r.map(|_| id),
                            None => game
                                .connect_squad(
                                    addr,
                                    &name,
                                    &password,
                                    version,
                                    &client_game,
                                    conn.lang,
                                    conn.squad.map_or(0, |s| s.0),
                                )
                                .inspect(|&id| game.set_identity(id, key, secret)),
                        };
                        match joined {
                            Ok(id) => {
                                conn.id = Some(id);
                                if let Some((tag, size, fill)) = conn.squad {
                                    game.on_squad(id, tag, size, fill);
                                }
                                // a game of this protocol: it opens squeezed datagrams
                                conn.chan.compress = true;
                            }
                            Err(reason) => {
                                println!("[net] відмова {addr}: {reason}");
                                conn.chan.send_reliable(&S2C::Reject(reason));
                                conn.closing = Some(now + 1.0);
                            }
                        }
                    }
                    (None, C2S::Lang(l)) => conn.lang = l,
                    (None, C2S::Squad { tag, size, fill }) => conn.squad = Some((tag, size, fill)),
                    (None, C2S::Disconnect) => {}
                    (None, _) => {
                        // a client still playing on a connection this server already
                        // dropped (it was silent too long): tell it to come back in
                        // properly. Unreliably: its reliable stream is long past
                        // where this fresh channel starts
                        if conn.closing.is_none() {
                            conn.chan.send_unreliable(&S2C::Bye(Farewell::Lost));
                            conn.closing = Some(now + 1.0);
                        }
                    }
                    (Some(id), C2S::Disconnect) => {
                        game.remove_player(id, None);
                        conn.id = None;
                        conn.closing = Some(now);
                    }
                    (Some(id), m) => game.handle(id, m),
                }
            }
        }

        // ---- admin requests
        while let Ok(req) = admin_rx.try_recv() {
            match req {
                AdminMsg::Cmd(cmd, reply) => {
                    game.logf(format!("Адмін-команда: {cmd}"));
                    let out = crate::admin::exec(&mut game, &cmd);
                    let _ = reply.send(out);
                }
                AdminMsg::State(reply) => {
                    let _ = reply.send(state_json(&game));
                }
                AdminMsg::Info(reply) => {
                    let _ = reply.send(info_json(&game));
                }
                AdminMsg::Top(reply) => {
                    let boards: Vec<serde_json::Value> = game
                        .br_stats
                        .boards(None)
                        .iter()
                        .map(|b| {
                            json!({
                                "title": b.kind.name(),
                                "rows": b.rows.iter().map(|(n, v)| json!([n, b.kind.format(*v)])).collect::<Vec<_>>(),
                            })
                        })
                        .collect();
                    let _ = reply.send(json!(boards));
                }
                AdminMsg::Players(reply) => {
                    let _ = reply.send(players_json(&game));
                }
                AdminMsg::Player(key, reply) => {
                    let _ = reply.send(player_json(&game, &key));
                }
                AdminMsg::CheckRcon(pass, reply) => {
                    let _ = reply
                        .send(!game.cfg.rcon_password.is_empty() && pass == game.cfg.rcon_password);
                }
            }
        }

        drop(receive);

        // ---- simulate
        game.tick(TICK_DT);
        // (what the public list is told: once a second is plenty)
        if game.tick.is_multiple_of((1.0 / TICK_DT).round() as u32) {
            let info = info_json(&game);
            *game.status.lock().unwrap_or_else(|e| e.into_inner()) = info;
        }

        // ---- kicks
        for (id, bye) in std::mem::take(&mut game.kicked) {
            let reason = match &bye {
                Farewell::Banned(r) => format!("заблоковано адміністратором: {r}"),
                Farewell::Kicked(r) => format!("вигнано адміністратором: {r}"),
                _ => String::new(),
            };
            if let Some(c) = conns.values_mut().find(|c| c.id == Some(id)) {
                c.chan.send_reliable(&S2C::Bye(bye));
                c.id = None;
                c.closing = Some(now + 0.6);
            }
            game.remove_player(id, Some(&reason));
        }

        // ---- route messages
        let route = prof::scope("net: messages");
        let outbox = std::mem::take(&mut game.outbox);
        for (dest, msg, reliable) in &outbox {
            for c in conns.values_mut() {
                let Some(id) = c.id else { continue };
                let ok = match dest {
                    Dest::All => true,
                    Dest::One(t) => *t == id,
                    Dest::Team(t) => game.p(id).map(|p| p.team == *t).unwrap_or(false),
                };
                if ok {
                    if *reliable {
                        c.chan.send_reliable(msg);
                    } else {
                        c.chan.send_unreliable(msg);
                    }
                }
            }
        }
        drop(route);
        // what share of each one's datagrams went missing on the way here (told with
        // the pings)
        for c in conns.values_mut() {
            if let (Some(id), Some(loss)) = (c.id, c.chan.loss.take(30)) {
                if let Some(p) = game.pm(id) {
                    p.up_loss = loss;
                }
            }
        }
        let snapshots = prof::scope("net: snapshots");
        game.number_shots();
        for c in conns.values_mut() {
            if let Some(id) = c.id {
                if let Some(ack) = game.p(id).map(|p| p.snap_ack) {
                    let d = c.snaps.delta(ack, game.snapshot_for(id));
                    c.chan.send_unreliable(&S2C::SnapDelta(Box::new(d)));
                }
            }
        }
        drop(snapshots);
        game.shots_sent();
        let send = prof::scope("net: send");
        for (addr, c) in conns.iter_mut() {
            let pkt = c.chan.build_packet(now);
            let spill = std::mem::take(&mut c.chan.spill);
            for d in std::iter::once(pkt).chain(spill) {
                match links.get_mut(addr) {
                    Some(l) => l.send(now, d),
                    None => {
                        let _ = socket.send_to(&d, addr);
                    }
                }
            }
        }
        for (addr, l) in links.iter_mut() {
            for d in l.sent_due(now) {
                let _ = socket.send_to(&d, addr);
            }
        }
        // (a bad network on purpose: what it did, now and then)
        if impair.is_some() && now >= next_net_report {
            next_net_report = now + 30.0;
            for (addr, l) in &links {
                let who = conns
                    .get(addr)
                    .and_then(|c| c.id)
                    .and_then(|id| game.p(id))
                    .map_or_else(|| addr.to_string(), |p| p.name.clone());
                println!("[net] {who}, {}:", impair.unwrap_or_default().describe());
                for line in l.report(&[(0, "sprint"), (1, "aim"), (3, "use")]) {
                    println!("[net]   {line}");
                }
            }
        }
        drop(send);
        if prof::enabled() {
            let mut players = 0;
            for c in conns.values_mut() {
                let (sent, recv) = (c.chan.bytes_sent, c.chan.bytes_recv);
                prof::value(
                    "net down, all clients (B/tick)",
                    (sent - c.counted.0) as f64,
                );
                prof::value("net up, all clients (B/tick)", (recv - c.counted.1) as f64);
                c.counted = (sent, recv);
                players += c.id.is_some() as u32;
            }
            prof::value("clients", players as f64);
        }
        prof::frame_end();

        // connections whose player came back on another: no longer theirs
        for (id, new) in taken_over.drain(..) {
            for (a, c) in conns.iter_mut() {
                if c.id == Some(id) && *a != new {
                    let why = toon_shared::lang::with(c.lang, || {
                        toon_shared::lang::t(
                            "ти зайшов у цю гру з іншого вікна чи комп'ютера",
                            "you joined this game from another window or computer",
                        )
                        .to_string()
                    });
                    // (not `Lost`: that game would come back on its own and take the
                    // place back, and so on for ever)
                    c.chan.send_reliable(&S2C::Bye(Farewell::Kicked(why)));
                    c.id = None;
                    c.closing = Some(now + 0.6);
                }
            }
        }

        // ---- timeouts / closing
        let mut dead = Vec::new();
        for (addr, c) in conns.iter() {
            if c.closing.map(|t| now >= t).unwrap_or(false) || now - c.last_recv > TIMEOUT {
                dead.push(*addr);
            }
        }
        for addr in dead {
            links.remove(&addr);
            if let Some(c) = conns.remove(&addr) {
                if let Some(id) = c.id {
                    // silent too long: their place is kept a while; sent away: gone
                    if c.closing.is_some() {
                        game.remove_player(id, Some("втрачено з'єднання"));
                    } else {
                        game.drop_player(id);
                    }
                }
            }
        }

        // ---- sleep until the next tick
        next += tick;
        let now_i = Instant::now();
        if next > now_i {
            std::thread::sleep(next - now_i);
        } else if now_i - next > Duration::from_millis(250) {
            next = now_i; // we fell behind; don't try to catch up
        }
    }

    // shutting down: tell everyone
    for c in conns.values_mut() {
        c.chan.send_reliable(&S2C::Bye(Farewell::Shutdown));
    }
    for _ in 0..3 {
        for (addr, c) in conns.iter_mut() {
            let pkt = c.chan.build_packet(f64::MAX / 2.0);
            let _ = socket.send_to(&pkt, addr);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

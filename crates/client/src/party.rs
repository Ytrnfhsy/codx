//! The main lobby's squad, kept by the public list (see `toon_server::party`): a thread
//! calls the master a second and a half apart (and at once when we do something), and
//! the latest answer is what the lobby shows.

use serde_json::{json, Value};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct Member {
    pub pid: String,
    pub name: String,
    pub skin: u8,
    pub ready: bool,
    /// In a match just now.
    pub busy: bool,
    /// Heard from in the last few seconds (not: the game closed or lost its connection).
    pub here: bool,
    /// Their ping to the best server they asked.
    pub ping: Option<u64>,
}

/// What the squad is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Idle,
    /// Looking for a server, this many seconds already.
    Searching(f32),
    /// Looked and found nothing, and why (the master's word: `no_servers`, `version`,
    /// `mode`, `password`, `full`, `started`; empty from an older master).
    NothingFound(String),
}

/// Somebody asking us into their squad.
#[derive(Clone, Debug, Default)]
pub struct Invite {
    pub pid: String,
    pub name: String,
    /// How many are in their squad, and its mode.
    pub squad: u64,
    pub mode: String,
    /// Seconds before it lapses.
    pub left: u64,
}

/// Somebody else in the lobby.
#[derive(Clone, Debug, Default)]
pub struct Other {
    pub pid: String,
    pub name: String,
    pub squad: u64,
    /// In a match (cannot be asked now).
    pub busy: bool,
}

/// Where a friend is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Where {
    #[default]
    Off,
    Lobby,
    Match,
    /// With us.
    Squad,
}

/// What the master last told us.
#[derive(Clone, Debug, Default)]
pub struct PartyView {
    /// Heard from the master at all (and the last error, if the last call failed).
    pub ok: bool,
    pub error: Option<String>,
    pub me: String,
    pub leader: String,
    pub mode: String,
    pub members: Vec<Member>,
    /// Where the squad was sent, and the number of that order.
    pub go: Option<(String, u64)>,
    /// The squad's number for game servers (the same for all of it).
    pub tag: u64,
    /// The code others join the squad by.
    pub code: String,
    /// Strangers may fill its empty places.
    pub fill: bool,
    pub doing: Doing,
    /// The master finds servers for squads (`search`; it tells the squad's state). An
    /// older one does not: the game looks itself and sends the squad there (`go`).
    pub searches: bool,
    pub invites: Vec<Invite>,
    pub online: Vec<Other>,
    pub in_lobby: u64,
    /// The friends asked about: (pid, name if known, where).
    pub friends: Vec<(String, Option<String>, Where)>,
    /// What came of the last thing we did ("full", "slow", "no such code", "busy", "not
    /// ready"), and a note for us ("kicked").
    pub notice: Option<String>,
    pub note: Option<String>,
}

impl PartyView {
    pub fn leading(&self) -> bool {
        self.me == self.leader || self.members.len() <= 1
    }

    /// The others in the squad the leader's search waits for, as the master counts them:
    /// not ready, or away from the lobby (their names).
    pub fn not_ready(&self) -> Vec<String> {
        self.members
            .iter()
            .filter(|m| m.pid != self.me && !(m.ready && m.here))
            .map(|m| m.name.clone())
            .collect()
    }
}

/// What we tell about ourselves with every call.
#[derive(Clone, Debug, Default)]
pub struct Me {
    pub name: String,
    pub skin: u8,
    /// Playing on a server just now.
    pub busy: bool,
    /// The friends to ask about (pids).
    pub friends: Vec<String>,
}

#[derive(Clone)]
pub struct PartyClient {
    tx: Sender<Value>,
    pub view: Arc<Mutex<PartyView>>,
    pub me: Arc<Mutex<Me>>,
}

impl PartyClient {
    /// Starts talking to `master` (nothing happens when it is empty).
    pub fn start(master: &str, token: &str) -> Option<PartyClient> {
        let master = master.trim().to_string();
        if master.is_empty() {
            return None;
        }
        let (tx, rx) = channel::<Value>();
        let view: Arc<Mutex<PartyView>> = Default::default();
        let me: Arc<Mutex<Me>> = Default::default();
        let (v2, me2, token) = (view.clone(), me.clone(), token.to_string());
        let _ = std::thread::Builder::new()
            .name("party".into())
            .spawn(move || {
                let mut next = Instant::now();
                loop {
                    let wait = next.saturating_duration_since(Instant::now());
                    let op = match rx.recv_timeout(wait) {
                        Ok(op) => op,
                        Err(RecvTimeoutError::Timeout) => json!({"op": "poll"}),
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                    let mut body = op;
                    {
                        let m = me2.lock().unwrap_or_else(|e| e.into_inner());
                        body["token"] = json!(token);
                        body["name"] = json!(m.name);
                        body["skin"] = json!(m.skin);
                        body["busy"] = json!(m.busy);
                        body["friends"] = json!(m.friends);
                        body["protocol"] = json!(toon_shared::consts::PROTOCOL_VERSION);
                    }
                    let answer = toon_server::party::call_master(&master, &body);
                    let mut v = v2.lock().unwrap_or_else(|e| e.into_inner());
                    match answer {
                        Ok(a) if a["error"].is_null() => {
                            let notice = v.notice.take();
                            *v = parse(&a);
                            // (a notice stays until it is read)
                            if v.notice.is_none() {
                                v.notice = notice;
                            }
                            next = Instant::now() + Duration::from_millis(1500);
                        }
                        Ok(a) => {
                            v.error = Some(a["error"].as_str().unwrap_or("?").to_string());
                            next = Instant::now() + Duration::from_secs(5);
                        }
                        Err(e) => {
                            v.ok = false;
                            v.error = Some(e);
                            next = Instant::now() + Duration::from_secs(5);
                        }
                    }
                }
            });
        Some(PartyClient { tx, view, me })
    }

    pub fn send(&self, op: Value) {
        let _ = self.tx.send(op);
    }

    pub fn view(&self) -> PartyView {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// What came of the last thing we did, once.
    pub fn take_notice(&self) -> Option<String> {
        self.view
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .notice
            .take()
    }

    pub fn set_friends(&self, friends: &[String]) {
        let mut m = self.me.lock().unwrap_or_else(|e| e.into_inner());
        if m.friends != friends {
            m.friends = friends.to_vec();
        }
    }

    pub fn set_me(&self, name: &str, skin: u8, busy: bool) {
        let mut m = self.me.lock().unwrap_or_else(|e| e.into_inner());
        if m.name != name || m.skin != skin || m.busy != busy {
            m.name = name.to_string();
            m.skin = skin;
            m.busy = busy;
        }
    }
}

fn parse(a: &Value) -> PartyView {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let p = &a["party"];
    PartyView {
        ok: true,
        error: None,
        me: s(&a["me"]),
        leader: s(&p["leader"]),
        mode: s(&p["mode"]),
        members: list(&p["members"])
            .iter()
            .map(|m| Member {
                pid: s(&m["pid"]),
                name: s(&m["name"]),
                skin: m["skin"].as_u64().unwrap_or(0).min(255) as u8,
                ready: m["ready"].as_bool().unwrap_or(false),
                busy: m["busy"].as_bool().unwrap_or(false),
                here: m["here"].as_bool().unwrap_or(true),
                ping: m["ping"].as_u64(),
            })
            .collect(),
        go: p["go"]["addr"]
            .as_str()
            .map(|a| (a.to_string(), p["go"]["seq"].as_u64().unwrap_or(0))),
        tag: u64::from_str_radix(p["tag"].as_str().unwrap_or("0"), 16).unwrap_or(0),
        code: s(&p["code"]),
        fill: p["fill"].as_bool().unwrap_or(true),
        doing: match p["state"].as_str() {
            Some("searching") => Doing::Searching(p["searching"].as_f64().unwrap_or(0.0) as f32),
            Some("nothing") => Doing::NothingFound(s(&p["why"])),
            _ => Doing::Idle,
        },
        searches: p["state"].is_string(),
        invites: list(&a["invites"])
            .iter()
            .map(|i| Invite {
                pid: s(&i["pid"]),
                name: s(&i["name"]),
                squad: i["squad"].as_u64().unwrap_or(1),
                mode: s(&i["mode"]),
                left: i["left"].as_u64().unwrap_or(0),
            })
            .collect(),
        online: list(&a["online"])
            .iter()
            .map(|i| Other {
                pid: s(&i["pid"]),
                name: s(&i["name"]),
                squad: i["squad"].as_u64().unwrap_or(1),
                busy: i["busy"].as_bool().unwrap_or(false),
            })
            .collect(),
        in_lobby: a["in_lobby"].as_u64().unwrap_or(0),
        friends: list(&a["friends"])
            .iter()
            .map(|f| {
                let at = match f["state"].as_str() {
                    Some("lobby") => Where::Lobby,
                    Some("match") => Where::Match,
                    Some("squad") => Where::Squad,
                    _ => Where::Off,
                };
                (s(&f["pid"]), f["name"].as_str().map(String::from), at)
            })
            .collect(),
        notice: a["notice"].as_str().map(String::from),
        note: a["note"].as_str().map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waits (up to 6 s) for the view to show what `ok` wants.
    fn until(p: &PartyClient, what: &str, ok: impl Fn(&PartyView) -> bool) -> PartyView {
        let t = Instant::now();
        loop {
            let v = p.view();
            if ok(&v) {
                return v;
            }
            assert!(t.elapsed() < Duration::from_secs(6), "{what}: {v:#?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A list that finds servers for squads tells the squad's state (and why it found
    /// nothing); an older one (v0.23) tells no state: the game knows to look itself.
    #[test]
    fn an_older_list_is_told_apart() {
        let new = parse(&json!({"party": {"state": "nothing", "why": "started"}}));
        assert!(new.searches);
        assert_eq!(new.doing, Doing::NothingFound("started".into()));
        let idle = parse(&json!({"party": {"state": "idle"}}));
        assert!(idle.searches);
        let old = parse(&json!({"party": {"leader": "x", "members": []}}));
        assert!(!old.searches);
        assert_eq!(old.doing, Doing::Idle);
    }

    /// Three games on one public list: a squad by invitation and by code, the leader's
    /// say over it, and friends.
    #[test]
    fn a_squad_through_the_public_list() {
        // (all on this machine: an HTTPS proxy in the environment would get in the way)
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
        let port = 30000 + (std::process::id() % 5000) as u16;
        std::thread::spawn(move || toon_server::master::run_master_with("127.0.0.1", port, true));
        std::thread::sleep(Duration::from_millis(300));
        let master = format!("127.0.0.1:{port}");
        let game = |name: &str, c: char| {
            let p = PartyClient::start(&master, &c.to_string().repeat(32)).unwrap();
            p.set_me(name, 0, false);
            p.send(json!({"op": "poll"}));
            until(&p, "in the lobby", |v| v.ok && !v.me.is_empty());
            p
        };
        let (ann, bob, cid) = (game("Ann", 'a'), game("Bob", 'b'), game("Cid", 'c'));
        let (pa, pb) = (ann.view().me, bob.view().me);
        // Ann asks Bob; he sees it (with her squad's mode) and says yes
        ann.send(json!({"op": "invite", "to": pb}));
        let v = until(&bob, "the invitation", |v| !v.invites.is_empty());
        assert_eq!(v.invites[0].pid, pa);
        bob.send(json!({"op": "accept", "from": pa}));
        let v = until(&ann, "Bob in the squad", |v| v.members.len() == 2);
        assert_eq!(v.leader, pa);
        assert!(v.members.iter().all(|m| m.here && !m.busy));
        // Cid by the code
        cid.send(json!({"op": "code", "code": v.code}));
        until(&ann, "Cid in the squad", |v| v.members.len() == 3);
        // no strangers; Bob sees it
        ann.send(json!({"op": "fill", "fill": false}));
        until(&bob, "a closed squad", |v| !v.fill);
        // a search waits for the others
        ann.send(json!({"op": "search"}));
        until(&ann, "not ready", |v| {
            v.notice.as_deref() == Some("not ready")
        });
        assert_eq!(ann.take_notice().as_deref(), Some("not ready"));
        assert!(ann.take_notice().is_none(), "a notice is read once");
        // Bob goes into a match: shown so, and not to be asked
        bob.set_me("Bob", 0, true);
        bob.send(json!({"op": "poll"}));
        until(&ann, "Bob in a match", |v| {
            v.members.iter().any(|m| m.pid == pb && m.busy)
        });
        // the leader puts Cid out; Cid is told
        let pc = cid.view().me;
        ann.send(json!({"op": "kick", "pid": pc}));
        until(&cid, "put out", |v| {
            v.members.len() == 1 && v.note.as_deref() == Some("kicked")
        });
        // friends: where they are
        cid.set_friends(&[pa.clone(), "0123456789abcdef".into()]);
        cid.send(json!({"op": "poll"}));
        let v = until(&cid, "friends", |v| v.friends.len() == 2);
        assert_eq!(v.friends[0].2, Where::Lobby);
        assert_eq!(v.friends[0].1.as_deref(), Some("Ann"));
        assert_eq!(v.friends[1].2, Where::Off);
    }
}

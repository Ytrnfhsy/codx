//! Squads in the main lobby, kept by the public list (`master.rs`): players who have not
//! picked a server yet find each other there, put a squad together and pick a mode; the
//! master finds a server with room for all of it (or the leader picks one) and the squad
//! goes there together. A squad lives here, not on a game server: it lasts from match to
//! match, through going back to the lobby and through a crash of the game.
//!
//! Everybody talks to it with one call (`POST /party`) a second or two apart, which also
//! says they are still there. Somebody silent for a few seconds is shown as gone (and a
//! leader who went hands the squad to the next one); after two minutes they drop out.
//! A player is known by a secret token their game made up (`token`); the others see only
//! an id made from it (`pid`), so nobody can act in their name.
//!
//! Every call says which `protocol` the game speaks: older games (that do not say, or
//! speak an older one) are answered with an error asking to update, which they show.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Shown as gone (and no longer leading) after this long without a call.
const AWAY_AFTER: Duration = Duration::from_secs(8);
/// Out of their squad and the lobby after this long without a call: a game that crashed
/// and comes back within it finds its squad as it was.
const FORGET_AFTER: Duration = Duration::from_secs(120);
/// "Go to this server" is passed on for this long.
const GO_FOR: Duration = Duration::from_secs(30);
/// An invitation stands this long.
const INVITE_FOR: Duration = Duration::from_secs(60);
/// A search with no server found gives up after this long.
const SEARCH_FOR: Duration = Duration::from_secs(30);
/// A note to a player ("you were put out of the squad") stands this long.
const NOTE_FOR: Duration = Duration::from_secs(20);
pub const PARTY_MAX: usize = 4;
const PER_IP: usize = 8;
const MAX_PEOPLE: usize = 4000;
/// How many of the others in the lobby a player is shown.
const ONLINE_SHOWN: usize = 30;
/// Invitations a player may send: one every this long, and this many a minute.
const INVITE_GAP: Duration = Duration::from_secs(2);
const INVITES_A_MINUTE: usize = 20;
/// Tries at a squad's code a minute: from one player, and from one address (guessing
/// codes would take years).
const CODES_A_MINUTE: usize = 5;
const CODES_A_MINUTE_IP: usize = 10;
/// The letters a squad's code is made of (none that look like another).
const CODE_LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
/// How many servers' pings a player may tell.
const PINGS_KEPT: usize = 32;

/// How many friends a player may ask about.
const FRIENDS_ASKED: usize = 50;
/// The oldest game the squads here are for: older ones are asked to update.
pub const OLDEST_PROTOCOL: u64 = 59;
/// What an older game is told. Those games cut it at byte 60 with `String::truncate`, which
/// panics inside a letter (a Cyrillic letter is two bytes), so it must fit in 60 bytes whole.
pub const UPDATE_THE_GAME: &str = "Онови гру (кнопка «Оновити») / Update";

pub const MODES: [&str; 3] = ["br", "tdm", "sab"];

struct Person {
    pid: String,
    name: String,
    skin: u8,
    ready: bool,
    /// Playing on a server just now (still in the squad), and which.
    busy: bool,
    at: String,
    party: u32,
    seen: Instant,
    ip: IpAddr,
    /// The protocol their game speaks (never older than `OLDEST_PROTOCOL`).
    protocol: u64,
    /// Who invited them (pid) and when.
    invites: Vec<(String, Instant)>,
    /// When they sent their latest invitations, and tried a squad's code.
    sent: VecDeque<Instant>,
    tries: VecDeque<Instant>,
    /// Their ping to servers they asked (address → ms).
    pings: HashMap<String, u64>,
    /// Something to tell them (and when it happened).
    note: Option<(&'static str, Instant)>,
}

impl Person {
    fn here(&self) -> bool {
        self.seen.elapsed() < AWAY_AFTER
    }
}

/// What a squad is doing.
#[derive(Clone, Debug, PartialEq)]
enum Doing {
    /// In the lobby (or playing).
    Idle,
    /// The master looks for a server for all of it.
    Searching(Instant),
    /// Nothing was found (the last search), and why (`why_none`): told until the next one.
    NothingFound(&'static str),
}

struct Party {
    /// Tokens, the leader first.
    members: Vec<String>,
    mode: String,
    /// Strangers may fill the empty places (a game server's decision, told by the tag).
    fill: bool,
    /// The code that lets anybody in (while there is room).
    code: String,
    doing: Doing,
    /// Where the leader took the squad: (address, a number that changes each time, when).
    go: Option<(String, u32, Instant)>,
    seq: u32,
}

/// A game server as the public list knows it (what it last announced).
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub addr: String,
    pub protocol: u64,
    pub mode: String,
    pub players: u64,
    pub max: u64,
    pub state: String,
    pub password: bool,
}

#[derive(Default)]
pub struct Parties {
    people: HashMap<String, Person>,
    parties: HashMap<u32, Party>,
    next: u32,
    /// Tries at squads' codes from each address lately.
    ip_tries: HashMap<IpAddr, VecDeque<Instant>>,
}

/// The id others see a player by.
pub fn pid_of(token: &str) -> String {
    let h = Sha256::digest(token.as_bytes());
    h.iter().take(5).map(|b| format!("{b:02x}")).collect()
}

fn clean_name(s: &str) -> String {
    let n: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(20)
        .collect::<String>()
        .trim()
        .to_string();
    if n.is_empty() {
        "?".into()
    } else {
        n
    }
}

/// A squad's code as typed: the letters only, upper case ("k7q-2mx" → "K7Q2MX").
fn clean_code(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(12)
        .collect()
}

/// A new squad's code: 6 letters.
fn new_code() -> String {
    let mut b = [0u8; 6];
    if getrandom::getrandom(&mut b).is_err() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| d.as_nanos());
        b.copy_from_slice(&n.to_le_bytes()[..6]);
    }
    b.iter()
        .map(|x| CODE_LETTERS[*x as usize % CODE_LETTERS.len()] as char)
        .collect()
}

/// Keeps the times within the last minute, and says whether there are `max` of them.
fn too_many(times: &mut VecDeque<Instant>, max: usize) -> bool {
    while times
        .front()
        .is_some_and(|t| t.elapsed() > Duration::from_secs(60))
    {
        times.pop_front();
    }
    times.len() >= max
}

impl Parties {
    fn new_party(&mut self, token: &str) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        while self.parties.contains_key(&self.next) {
            self.next = self.next.wrapping_add(1).max(1);
        }
        let mut code = new_code();
        while self.parties.values().any(|p| p.code == code) {
            code = new_code();
        }
        self.parties.insert(
            self.next,
            Party {
                members: vec![token.to_string()],
                mode: "br".into(),
                fill: true,
                code,
                doing: Doing::Idle,
                go: None,
                seq: 0,
            },
        );
        self.next
    }

    /// Takes a player out of their squad (the next one leads it if they did).
    fn leave_party(&mut self, token: &str) {
        let Some(p) = self.people.get(token) else {
            return;
        };
        let pid = p.party;
        if let Some(party) = self.parties.get_mut(&pid) {
            party.members.retain(|m| m != token);
            party.doing = Doing::Idle;
            if party.members.is_empty() {
                self.parties.remove(&pid);
            }
        }
    }

    /// Out of their squad into one of their own.
    fn on_own(&mut self, token: &str) {
        self.leave_party(token);
        let p = self.new_party(token);
        if let Some(me) = self.people.get_mut(token) {
            me.party = p;
            me.ready = false;
        }
    }

    fn forget_old(&mut self) {
        let gone: Vec<String> = self
            .people
            .iter()
            .filter(|(_, p)| p.seen.elapsed() > FORGET_AFTER)
            .map(|(t, _)| t.clone())
            .collect();
        for t in gone {
            self.leave_party(&t);
            self.people.remove(&t);
        }
        // a leader who has gone quiet (the game closed or crashed) hands the squad to the
        // next one still here; they stay in it, and lead no more when they come back
        let people = &self.people;
        for party in self.parties.values_mut() {
            let here = |t: &String| people.get(t).is_some_and(|p| p.here());
            if !party.members.first().is_some_and(here) {
                if let Some(k) = party.members.iter().position(here) {
                    let leader = party.members.remove(k);
                    party.members.insert(0, leader);
                }
            }
        }
        self.ip_tries.retain(|_, t| {
            too_many(t, usize::MAX);
            !t.is_empty()
        });
    }

    fn token_of(&self, pid: &str) -> Option<String> {
        self.people
            .iter()
            .find(|(_, p)| p.pid == pid)
            .map(|(t, _)| t.clone())
    }

    fn leads(&self, token: &str) -> bool {
        let party = self.people.get(token).map(|p| p.party);
        party
            .and_then(|p| self.parties.get(&p))
            .is_some_and(|p| p.members.first().map(String::as_str) == Some(token))
    }

    /// The squad goes to `addr` (the leader picked it, or the master did): everyone follows,
    /// and nobody is "ready" any more.
    fn send_to(&mut self, party: u32, addr: String) {
        let Some(p) = self.parties.get_mut(&party) else {
            return;
        };
        p.seq = p.seq.wrapping_add(1);
        p.go = Some((addr, p.seq, Instant::now()));
        p.doing = Doing::Idle;
        for m in p.members.clone() {
            if let Some(p) = self.people.get_mut(&m) {
                p.ready = false;
            }
        }
    }

    /// Why no server fits a squad, the first that rules them all out: none listed at all
    /// (`no_servers`), none of the squad's game (`version`), none playing its mode
    /// (`mode`), all of them behind a password (`password`), none with room for all of it
    /// (`full`), every battle royale already under way (`started`). And whether looking
    /// on is worth it: room is made and a new round warms up within the minute; the rest
    /// does not change while a squad waits.
    fn why_none(&self, party: u32, servers: &[Seen]) -> (&'static str, bool) {
        let Some(p) = self.parties.get(&party) else {
            return ("no_servers", false);
        };
        let members: Vec<&Person> = p
            .members
            .iter()
            .filter_map(|t| self.people.get(t))
            .collect();
        let protocol = members.first().map_or(0, |m| m.protocol);
        let n = members.len() as u64;
        let ours: Vec<&Seen> = servers.iter().filter(|s| s.protocol == protocol).collect();
        let moded: Vec<&&Seen> = ours.iter().filter(|s| s.mode == p.mode).collect();
        let open: Vec<&&&Seen> = moded.iter().filter(|s| !s.password).collect();
        let room: Vec<&&&&Seen> = open
            .iter()
            .filter(|s| s.max == 0 || s.players + n <= s.max)
            .collect();
        if servers.is_empty() {
            ("no_servers", false)
        } else if ours.is_empty() {
            ("version", false)
        } else if moded.is_empty() {
            ("mode", false)
        } else if open.is_empty() {
            ("password", false)
        } else if room.is_empty() {
            ("full", true)
        } else {
            ("started", true)
        }
    }

    /// The best server for a squad, from what the list knows: its mode and game, no
    /// password, room for all of it, a battle royale not under way; the one whose worst
    /// ping in the squad is lowest (when they told their pings), the busier the better.
    fn pick(&self, party: u32, servers: &[Seen]) -> Option<String> {
        let p = self.parties.get(&party)?;
        let members: Vec<&Person> = p
            .members
            .iter()
            .filter_map(|t| self.people.get(t))
            .collect();
        let protocol = members.first().map_or(0, |m| m.protocol);
        let n = members.len() as u64;
        servers
            .iter()
            .filter(|s| s.mode == p.mode && !s.password)
            .filter(|s| s.protocol == protocol)
            .filter(|s| s.max == 0 || s.players + n <= s.max)
            .filter(|s| p.mode != "br" || s.state == "Warmup" || s.state == "PreRound")
            .map(|s| {
                let told: Vec<u64> = members
                    .iter()
                    .filter_map(|m| m.pings.get(&s.addr).copied())
                    .collect();
                // (a server nobody in the squad reached comes after any that somebody did)
                let worst = if told.is_empty() {
                    if members.iter().any(|m| !m.pings.is_empty()) {
                        5000
                    } else {
                        0
                    }
                } else {
                    told.iter().copied().max().unwrap_or(0) as i64
                };
                let mut score = worst - s.players.min(12) as i64 * 15;
                if s.players == 0 {
                    score += 150;
                }
                (score, s)
            })
            .min_by_key(|(score, _)| *score)
            .map(|(_, s)| s.addr.clone())
    }

    /// One call from a player: `v` has their `token`, `name`, `skin` and an `op` with its
    /// arguments; the answer is what they see of the lobby (or an error). `servers`: what
    /// the public list knows of the game servers, to find one for a squad.
    pub fn call(&mut self, ip: IpAddr, v: &Value, servers: &[Seen]) -> Value {
        self.forget_old();
        let token = v["token"].as_str().unwrap_or("");
        if !(16..=64).contains(&token.len()) || !token.chars().all(|c| c.is_ascii_hexdigit()) {
            return json!({"error": "token"});
        }
        let token = token.to_string();
        if v["protocol"].as_u64().unwrap_or(0) < OLDEST_PROTOCOL {
            return json!({"error": UPDATE_THE_GAME, "code": "old"});
        }
        if !self.people.contains_key(&token) {
            let from_ip = self.people.values().filter(|p| p.ip == ip).count();
            if from_ip >= PER_IP || self.people.len() >= MAX_PEOPLE {
                return json!({"error": "busy"});
            }
            let party = self.new_party(&token);
            self.people.insert(
                token.clone(),
                Person {
                    pid: pid_of(&token),
                    name: String::new(),
                    skin: 0,
                    ready: false,
                    busy: false,
                    at: String::new(),
                    party,
                    seen: Instant::now(),
                    ip,
                    protocol: 0,
                    invites: Vec::new(),
                    sent: VecDeque::new(),
                    tries: VecDeque::new(),
                    pings: HashMap::new(),
                    note: None,
                },
            );
        }
        {
            let me = self.people.get_mut(&token).expect("just made");
            me.seen = Instant::now();
            me.ip = ip;
            if let Some(n) = v["name"].as_str() {
                me.name = clean_name(n);
            }
            if let Some(s) = v["skin"].as_u64() {
                me.skin = s.min(255) as u8;
            }
            me.busy = v["busy"].as_bool().unwrap_or(false);
            me.at = v["at"]
                .as_str()
                .filter(|a| me.busy && a.len() < 128)
                .unwrap_or("")
                .to_string();
            if let Some(p) = v["protocol"].as_u64() {
                me.protocol = p;
            }
            // (playing: invitations wait, and count from when they are back in the lobby)
            if me.busy {
                for i in &mut me.invites {
                    i.1 = Instant::now();
                }
            }
            me.invites.retain(|i| i.1.elapsed() < INVITE_FOR);
            me.note = me.note.filter(|n| n.1.elapsed() < NOTE_FOR);
        }
        // (the leader may have gone and come back: who leads is as `forget_old` left it)
        let my_pid = self.people[&token].pid.clone();
        let my_party = self.people[&token].party;
        let leader = self.leads(&token);
        let arg = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let mut notice: Option<&str> = None;
        match v["op"].as_str().unwrap_or("poll") {
            "invite" => {
                let me = self.people.get_mut(&token).expect("me");
                let last = me.sent.back().copied();
                if too_many(&mut me.sent, INVITES_A_MINUTE)
                    || last.is_some_and(|t| t.elapsed() < INVITE_GAP)
                {
                    notice = Some("slow");
                } else if let Some(to) = self.token_of(&arg("to")).filter(|t| *t != token) {
                    // (only somebody in the lobby: not in the middle of a match; one who
                    // goes into a match before answering sees it when back)
                    let there = &self.people[&to];
                    if there.busy || !there.here() {
                        notice = Some("busy");
                    } else {
                        self.invite(&token, &to, &my_pid, my_party);
                    }
                }
            }
            "decline" => {
                let from = arg("from");
                if let Some(me) = self.people.get_mut(&token) {
                    me.invites.retain(|i| i.0 != from);
                }
            }
            "accept" => {
                let from = arg("from");
                let invited = self.people[&token].invites.iter().any(|i| i.0 == from);
                if let (true, Some(ft)) = (invited, self.token_of(&from)) {
                    let target = self.people[&ft].party;
                    if !self.join(&token, target) {
                        notice = Some("full");
                    }
                    if let Some(me) = self.people.get_mut(&token) {
                        me.invites.retain(|i| i.0 != from);
                    }
                }
            }
            "code" => {
                // a squad by its code (limited: codes cannot be guessed by trying)
                let by_ip = self.ip_tries.entry(ip).or_default();
                let ip_over = too_many(by_ip, CODES_A_MINUTE_IP);
                let me = self.people.get_mut(&token).expect("me");
                if ip_over || too_many(&mut me.tries, CODES_A_MINUTE) {
                    notice = Some("slow");
                } else {
                    me.tries.push_back(Instant::now());
                    self.ip_tries
                        .entry(ip)
                        .or_default()
                        .push_back(Instant::now());
                    let code = clean_code(&arg("code"));
                    let target = self
                        .parties
                        .iter()
                        .find(|(_, p)| !code.is_empty() && p.code == code)
                        .map(|(k, _)| *k);
                    notice = match target {
                        None => Some("no such code"),
                        Some(t) if t == my_party => None,
                        Some(t) => (!self.join(&token, t)).then_some("full"),
                    };
                }
            }
            "leave" => {
                if self
                    .parties
                    .get(&my_party)
                    .is_some_and(|p| p.members.len() > 1)
                {
                    self.on_own(&token);
                }
            }
            "kick" => {
                let who = self.token_of(&arg("pid"));
                if let Some(t) = who.filter(|t| leader && *t != token) {
                    if self.people[&t].party == my_party {
                        self.on_own(&t);
                        if let Some(p) = self.people.get_mut(&t) {
                            p.note = Some(("kicked", Instant::now()));
                        }
                    }
                }
            }
            "lead" => {
                let who = self.token_of(&arg("pid"));
                if let (true, Some(t), Some(p)) = (leader, who, self.parties.get_mut(&my_party)) {
                    if let Some(k) = p.members.iter().position(|m| *m == t) {
                        let next = p.members.remove(k);
                        p.members.insert(0, next);
                    }
                }
            }
            "ready" => {
                let r = v["ready"].as_bool().unwrap_or(false);
                if let Some(me) = self.people.get_mut(&token) {
                    me.ready = r;
                }
            }
            "mode" => {
                let m = arg("mode");
                if let Some(p) = self.parties.get_mut(&my_party) {
                    if leader && MODES.contains(&m.as_str()) {
                        p.mode = m;
                        p.doing = Doing::Idle;
                    }
                }
            }
            "fill" => {
                let on = v["fill"].as_bool().unwrap_or(true);
                if let (true, Some(p)) = (leader, self.parties.get_mut(&my_party)) {
                    p.fill = on;
                }
            }
            "pings" => {
                // {"pings": {"1.2.3.4:27015": 38, ...}}
                if let (Some(me), Some(map)) = (self.people.get_mut(&token), v["pings"].as_object())
                {
                    me.pings = map
                        .iter()
                        .filter(|(a, _)| a.len() < 128)
                        .filter_map(|(a, ms)| Some((a.clone(), ms.as_u64()?.min(9999))))
                        .take(PINGS_KEPT)
                        .collect();
                }
            }
            "search" => {
                // the leader, with everybody here ready
                let all_ready = self.parties.get(&my_party).is_some_and(|p| {
                    p.members
                        .iter()
                        .skip(1)
                        .all(|m| self.people.get(m).is_some_and(|x| x.ready && x.here()))
                });
                if let (true, Some(p)) = (leader, self.parties.get_mut(&my_party)) {
                    if all_ready {
                        p.doing = Doing::Searching(Instant::now());
                    } else {
                        notice = Some("not ready");
                    }
                }
            }
            "cancel" => {
                if let (true, Some(p)) = (leader, self.parties.get_mut(&my_party)) {
                    p.doing = Doing::Idle;
                }
            }
            "go" => {
                let addr = arg("addr");
                if leader && !addr.is_empty() && addr.len() < 128 {
                    self.send_to(my_party, addr);
                }
            }
            _ => {}
        }
        // a search on: a server now, or nothing (at once when waiting would not help, or
        // after a while) and why
        let my_party = self.people[&token].party;
        if let Some(Doing::Searching(since)) = self.parties.get(&my_party).map(|p| p.doing.clone())
        {
            if let Some(addr) = self.pick(my_party, servers) {
                self.send_to(my_party, addr);
            } else {
                let (why, worth_waiting) = self.why_none(my_party, servers);
                if !worth_waiting || since.elapsed() > SEARCH_FOR {
                    if let Some(p) = self.parties.get_mut(&my_party) {
                        p.doing = Doing::NothingFound(why);
                    }
                }
            }
        }
        // (friends: pids, as the game keeps them)
        let friends: Vec<String> = v["friends"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|f| f.as_str())
                    .filter(|f| f.len() <= 64)
                    .take(FRIENDS_ASKED)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let mut answer = self.view(&token, &friends);
        if let Some(n) = notice {
            answer["notice"] = json!(n);
        }
        answer
    }

    /// `token` (`pid`, in squad `party`) asks `to` into their squad.
    fn invite(&mut self, token: &str, to: &str, pid: &str, party: u32) {
        if let Some(me) = self.people.get_mut(token) {
            me.sent.push_back(Instant::now());
        }
        let Some(p) = self.people.get_mut(to) else {
            return;
        };
        if p.party != party && !p.invites.iter().any(|i| i.0 == pid) {
            p.invites.push((pid.to_string(), Instant::now()));
            p.invites.truncate(8);
        }
    }

    /// Into squad `target` if there is room (out of theirs).
    fn join(&mut self, token: &str, target: u32) -> bool {
        let room = self
            .parties
            .get(&target)
            .is_some_and(|p| p.members.len() < PARTY_MAX);
        let mine = self.people.get(token).map(|p| p.party);
        if !room || mine == Some(target) {
            return mine == Some(target);
        }
        self.leave_party(token);
        if let Some(p) = self.parties.get_mut(&target) {
            p.members.push(token.to_string());
            p.doing = Doing::Idle;
        }
        if let Some(me) = self.people.get_mut(token) {
            me.party = target;
            me.ready = false;
        }
        true
    }

    /// What a player sees: themselves, their squad, invitations (back in the lobby), who
    /// else is around and where their `friends` are.
    fn view(&self, token: &str, friends: &[String]) -> Value {
        let me = &self.people[token];
        let party = &self.parties[&me.party];
        let member = |t: &String| {
            let p = &self.people[t];
            // (their ping to the best server they asked)
            let ping = p.pings.values().min().copied();
            json!({
                "pid": p.pid, "name": p.name, "skin": p.skin, "ready": p.ready, "busy": p.busy,
                "here": p.here(), "at": p.at, "ping": ping,
            })
        };
        let go = party
            .go
            .as_ref()
            .filter(|g| g.2.elapsed() < GO_FOR)
            .map(|g| json!({"addr": g.0, "seq": g.1}));
        let (state, since, why) = match &party.doing {
            Doing::Idle => ("idle", 0.0, ""),
            Doing::Searching(t) => ("searching", t.elapsed().as_secs_f32(), ""),
            Doing::NothingFound(why) => ("nothing", 0.0, *why),
        };
        let invites: Vec<Value> = me
            .invites
            .iter()
            .filter(|_| !me.busy)
            .filter_map(|(pid, at)| {
                let t = self.token_of(pid)?;
                let from = &self.people[&t];
                let p = self.parties.get(&from.party)?;
                Some(json!({
                    "pid": pid, "name": from.name, "squad": p.members.len(), "mode": p.mode,
                    "left": (INVITE_FOR.saturating_sub(at.elapsed())).as_secs(),
                }))
            })
            .collect();
        let mut online: Vec<&Person> = self
            .people
            .iter()
            .filter(|(t, p)| *t != token && p.party != me.party && !p.name.is_empty() && p.here())
            .map(|(_, p)| p)
            .collect();
        online.sort_by_key(|p| p.name.to_lowercase());
        let online: Vec<Value> = online
            .iter()
            .take(ONLINE_SHOWN)
            .map(|p| {
                let size = self.parties.get(&p.party).map_or(1, |x| x.members.len());
                json!({"pid": p.pid, "name": p.name, "squad": size, "busy": p.busy})
            })
            .collect();
        // (one pass over everybody for the friends)
        let found: HashMap<&str, &Person> = if friends.is_empty() {
            HashMap::new()
        } else {
            let want: std::collections::HashSet<&str> =
                friends.iter().map(String::as_str).collect();
            self.people
                .values()
                .filter(|p| want.contains(p.pid.as_str()))
                .map(|p| (p.pid.as_str(), p))
                .collect()
        };
        json!({
            "me": me.pid,
            "party": {
                "leader": self.people[&party.members[0]].pid,
                "mode": party.mode,
                "members": party.members.iter().map(member).collect::<Vec<_>>(),
                "go": go,
                "tag": format!("{:x}", me.party as u64 * 2654435761 % 0xffff_ffff),
                "code": party.code,
                "fill": party.fill,
                "state": state,
                "searching": since,
                "why": why,
            },
            "invites": invites,
            "online": online,
            "in_lobby": self.people.values().filter(|p| p.here()).count(),
            "friends": friends.iter().map(|pid| {
                let p = found.get(pid.as_str());
                let state = match p {
                    None => "off",
                    Some(p) if !p.here() => "off",
                    Some(p) if p.party == me.party => "squad",
                    Some(p) if p.busy => "match",
                    Some(_) => "lobby",
                };
                json!({"pid": pid, "state": state, "name": p.map(|p| &p.name)})
            }).collect::<Vec<_>>(),
            "note": me.note.map(|n| n.0),
        })
    }
}

/// The game's side: one call to the master's lobby (a few seconds at most).
pub fn call_master(master: &str, body: &Value) -> Result<Value, String> {
    let url = format!("{}/party", crate::master::base_url(master));
    let text = crate::outbound::agent(Duration::from_secs(4))
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// A new secret token for a player (32 hex digits).
pub fn new_token() -> String {
    let mut b = [0u8; 16];
    if getrandom::getrandom(&mut b).is_err() {
        // (no system randomness: the clock is still better than nothing)
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos());
        b = n.to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(ps: &mut Parties, token: &str, name: &str, op: Value) -> Value {
        let mut v = op;
        v["token"] = json!(token);
        v["name"] = json!(name);
        if v["protocol"].is_null() {
            v["protocol"] = json!(toon_shared::consts::PROTOCOL_VERSION);
        }
        ps.call("10.0.0.1".parse().unwrap(), &v, &[])
    }

    #[test]
    fn an_older_game_is_asked_to_update() {
        let mut ps = Parties::default();
        let a = "a".repeat(32);
        // (one from before squads said their protocol, and one that says an older one)
        for p in [json!(null), json!(OLDEST_PROTOCOL - 1)] {
            let mut v = json!({"token": a, "name": "Ann"});
            v["protocol"] = p;
            let r = ps.call("10.0.0.1".parse().unwrap(), &v, &[]);
            assert_eq!(r["error"], UPDATE_THE_GAME);
        }
        assert!(ps.people.is_empty(), "an older game got into the lobby");
        // (they cut it at byte 60 and would fall over inside a letter: v0.23.2 did)
        assert!(UPDATE_THE_GAME.len() <= 60);
        assert!(call(&mut ps, &a, "Ann", json!({}))["error"].is_null());
    }

    #[test]
    fn only_somebody_in_the_lobby_is_asked_and_a_match_keeps_it_waiting() {
        let mut ps = Parties::default();
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        let pa = call(&mut ps, &a, "Ann", json!({}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        let pb = call(&mut ps, &b, "Bob", json!({"busy": true}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        // Bob is in a match: not asked
        let v = call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}));
        assert_eq!(v["notice"], "busy");
        assert!(ps.people[&b].invites.is_empty());
        // Cid asks Ann in the lobby; Ann goes into a match before answering
        call(&mut ps, &c, "Cid", json!({}));
        let pc = ps.people[&c].pid.clone();
        ps.people.get_mut(&c).unwrap().sent.clear();
        call(&mut ps, &c, "Cid", json!({"op": "invite", "to": pa}));
        let v = call(&mut ps, &a, "Ann", json!({"busy": true}));
        assert!(
            v["invites"].as_array().unwrap().is_empty(),
            "shown in a match"
        );
        // a long match: the invitation waits, and is shown back in the lobby
        ps.people.get_mut(&a).unwrap().invites[0].1 -= INVITE_FOR * 3;
        call(&mut ps, &a, "Ann", json!({"busy": true}));
        let v = call(&mut ps, &a, "Ann", json!({}));
        assert_eq!(v["invites"][0]["pid"], pc);
        assert!(v["invites"][0]["left"].as_u64().unwrap() > 50);
        // and still says yes then
        let v = call(&mut ps, &a, "Ann", json!({"op": "accept", "from": pc}));
        assert_eq!(size(&v), 2);
    }

    #[test]
    fn friends_are_found_where_they_are() {
        let mut ps = Parties::default();
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        let pb = call(&mut ps, &b, "Bob", json!({"busy": true}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        let pc = call(&mut ps, &c, "Cid", json!({}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        let v = call(
            &mut ps,
            &a,
            "Ann",
            json!({"friends": [pb, pc, "0123456789abcdef"]}),
        );
        let at: Vec<(&str, &str)> = v["friends"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["state"].as_str().unwrap(),
                    f["name"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(at, [("match", "Bob"), ("lobby", "Cid"), ("off", "")]);
    }

    #[test]
    fn a_squad_comes_together_and_goes() {
        let mut ps = Parties::default();
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        let va = call(&mut ps, &a, "Ann", json!({}));
        let vb = call(&mut ps, &b, "Bob", json!({}));
        call(&mut ps, &c, "Cid", json!({}));
        let (pa, pb) = (
            va["me"].as_str().unwrap(),
            vb["me"].as_str().unwrap().to_string(),
        );
        assert_eq!(va["party"]["members"].as_array().unwrap().len(), 1);
        // Ann asks Bob; Bob sees it and says yes
        call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}));
        let vb = call(&mut ps, &b, "Bob", json!({}));
        assert_eq!(vb["invites"][0]["pid"], pa);
        let vb = call(&mut ps, &b, "Bob", json!({"op": "accept", "from": pa}));
        assert_eq!(vb["party"]["members"].as_array().unwrap().len(), 2);
        assert_eq!(vb["party"]["leader"], pa);
        // only the leader picks the mode and the server
        call(&mut ps, &b, "Bob", json!({"op": "mode", "mode": "tdm"}));
        let va = call(&mut ps, &a, "Ann", json!({"op": "mode", "mode": "sab"}));
        assert_eq!(va["party"]["mode"], "sab");
        call(&mut ps, &b, "Bob", json!({"op": "go", "addr": "1.2.3.4:5"}));
        assert!(call(&mut ps, &b, "Bob", json!({}))["party"]["go"].is_null());
        call(
            &mut ps,
            &a,
            "Ann",
            json!({"op": "go", "addr": "1.2.3.4:27015"}),
        );
        let vb = call(&mut ps, &b, "Bob", json!({}));
        assert_eq!(vb["party"]["go"]["addr"], "1.2.3.4:27015");
        // the third one only sees them in the list, as a squad of two
        let vc = call(&mut ps, &c, "Cid", json!({}));
        let online = vc["online"].as_array().unwrap();
        assert!(online.iter().all(|o| o["squad"] == 2), "{online:?}");
        // an invitation nobody sent cannot be taken
        let vc = call(&mut ps, &c, "Cid", json!({"op": "accept", "from": pa}));
        assert_eq!(vc["party"]["members"].as_array().unwrap().len(), 1);
        // Bob leaves: on his own again, Ann still leads hers
        let vb = call(&mut ps, &b, "Bob", json!({"op": "leave"}));
        assert_eq!(vb["party"]["members"].as_array().unwrap().len(), 1);
        let va = call(&mut ps, &a, "Ann", json!({}));
        assert_eq!(va["party"]["members"].as_array().unwrap().len(), 1);
    }

    /// Ann and Bob in one squad, Ann leading.
    fn two(ps: &mut Parties) -> (String, String, String, String) {
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        let pa = call(ps, &a, "Ann", json!({}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        let pb = call(ps, &b, "Bob", json!({}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        call(ps, &a, "Ann", json!({"op": "invite", "to": pb}));
        call(ps, &b, "Bob", json!({"op": "accept", "from": pa}));
        (a, b, pa, pb)
    }

    fn size(v: &Value) -> usize {
        v["party"]["members"].as_array().unwrap().len()
    }

    #[test]
    fn the_leader_puts_out_and_hands_over() {
        let mut ps = Parties::default();
        let (a, b, pa, pb) = two(&mut ps);
        // only the leader puts somebody out, and not themselves
        call(&mut ps, &b, "Bob", json!({"op": "kick", "pid": pa}));
        assert_eq!(
            size(&call(&mut ps, &a, "Ann", json!({"op": "kick", "pid": pa}))),
            2
        );
        // the leader hands the squad over
        let v = call(&mut ps, &a, "Ann", json!({"op": "lead", "pid": pb}));
        assert_eq!(v["party"]["leader"], pb);
        let v = call(&mut ps, &b, "Bob", json!({"op": "kick", "pid": pa}));
        assert_eq!(size(&v), 1);
        let v = call(&mut ps, &a, "Ann", json!({}));
        assert_eq!((size(&v), v["note"].as_str()), (1, Some("kicked")));
    }

    #[test]
    fn a_leader_gone_quiet_hands_the_squad_on() {
        let mut ps = Parties::default();
        let (a, b, pa, pb) = two(&mut ps);
        ps.people.get_mut(&a).unwrap().seen -= AWAY_AFTER + Duration::from_secs(1);
        let v = call(&mut ps, &b, "Bob", json!({}));
        assert_eq!(v["party"]["leader"], pb);
        assert_eq!(v["party"]["members"][1]["here"], false);
        assert_eq!(v["in_lobby"], 1);
        // back within two minutes: still in the squad, no longer leading it
        let v = call(&mut ps, &a, "Ann", json!({}));
        assert_eq!(
            (size(&v), v["party"]["leader"].as_str()),
            (2, Some(pb.as_str()))
        );
        // gone for good: out of it
        ps.people.get_mut(&a).unwrap().seen -= FORGET_AFTER;
        assert_eq!(size(&call(&mut ps, &b, "Bob", json!({}))), 1);
        assert!(ps.token_of(&pa).is_none());
    }

    #[test]
    fn a_squad_by_its_code_and_no_guessing() {
        let mut ps = Parties::default();
        let (a, c) = ("a".repeat(32), "c".repeat(32));
        let code = call(&mut ps, &a, "Ann", json!({}))["party"]["code"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(code.len(), 6);
        // typed as shown (XXX-XXX), in any case
        let typed = format!("{}-{}", &code[..3], &code[3..]).to_lowercase();
        let v = call(&mut ps, &c, "Cid", json!({"op": "code", "code": typed}));
        assert_eq!((size(&v), v["notice"].as_str()), (2, None));
        // a wrong one says so, and five tries a minute is all
        let d = "d".repeat(32);
        for _ in 0..CODES_A_MINUTE {
            let v = call(&mut ps, &d, "Dan", json!({"op": "code", "code": "zzzzzz"}));
            assert_eq!(v["notice"], "no such code");
        }
        let v = call(&mut ps, &d, "Dan", json!({"op": "code", "code": code}));
        assert_eq!((size(&v), v["notice"].as_str()), (1, Some("slow")));
    }

    #[test]
    fn invitations_are_not_a_flood() {
        let mut ps = Parties::default();
        let (a, b) = ("a".repeat(32), "b".repeat(32));
        call(&mut ps, &a, "Ann", json!({}));
        let pb = call(&mut ps, &b, "Bob", json!({}))["me"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}))["notice"].is_null());
        assert_eq!(
            call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}))["notice"],
            "slow"
        );
        ps.people.get_mut(&a).unwrap().sent = (0..INVITES_A_MINUTE)
            .map(|k| Instant::now() - Duration::from_secs(50 - k as u64))
            .collect();
        assert_eq!(
            call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}))["notice"],
            "slow"
        );
        ps.people.get_mut(&a).unwrap().sent.clear();
        assert!(call(&mut ps, &a, "Ann", json!({"op": "invite", "to": pb}))["notice"].is_null());
    }

    #[test]
    fn the_master_finds_a_server_for_the_squad() {
        let mut ps = Parties::default();
        let (a, b, _, _) = two(&mut ps);
        let server = |addr: &str, mode: &str, players: u64, state: &str| Seen {
            addr: addr.into(),
            protocol: toon_shared::consts::PROTOCOL_VERSION as u64,
            mode: mode.into(),
            players,
            max: 16,
            state: state.into(),
            password: false,
        };
        let list = vec![
            server("tdm:1", "tdm", 3, "Live"),
            server("full:1", "br", 15, "Warmup"),
            server("flying:1", "br", 6, "Live"),
            server("empty:1", "br", 0, "Warmup"),
            server("busy:1", "br", 8, "Warmup"),
            server("far:1", "br", 9, "Warmup"),
        ];
        let go = |ps: &mut Parties, t: &str, op: Value| {
            let mut v = op;
            v["token"] = json!(t);
            v["protocol"] = json!(toon_shared::consts::PROTOCOL_VERSION);
            ps.call("10.0.0.1".parse().unwrap(), &v, &list)
        };
        // not before everybody is ready
        assert_eq!(
            go(&mut ps, &a, json!({"op": "search"}))["notice"],
            "not ready"
        );
        go(&mut ps, &b, json!({"op": "ready", "ready": true}));
        go(
            &mut ps,
            &a,
            json!({"op": "pings", "pings": {"busy:1": 40, "far:1": 300}}),
        );
        go(
            &mut ps,
            &b,
            json!({"op": "pings", "pings": {"busy:1": 60, "far:1": 290}}),
        );
        let v = go(&mut ps, &a, json!({"op": "search"}));
        assert_eq!(v["party"]["go"]["addr"], "busy:1", "{v}");
        assert_eq!(v["party"]["state"], "idle");
        let v = go(&mut ps, &b, json!({}));
        assert_eq!(
            (
                v["party"]["go"]["addr"].as_str(),
                v["party"]["members"][1]["ready"].as_bool()
            ),
            (Some("busy:1"), Some(false))
        );
        // no server of that mode at all: nothing at once, and why
        go(&mut ps, &a, json!({"op": "mode", "mode": "sab"}));
        go(&mut ps, &b, json!({"op": "ready", "ready": true}));
        let v = go(&mut ps, &a, json!({"op": "search"}));
        assert_eq!(
            (v["party"]["state"].as_str(), v["party"]["why"].as_str()),
            (Some("nothing"), Some("mode"))
        );
    }

    /// Nothing fits: the squad hears why; at once when waiting would not help (no server,
    /// none of its game or mode, all behind a password), after a while when it might (no
    /// room yet, every round already under way).
    #[test]
    fn nothing_found_says_why() {
        let tok = |k: u32| format!("{:032x}", k + 1);
        let server = |mode: &str, players: u64, state: &str, protocol: u64| Seen {
            addr: format!("{mode}{players}{state}:1"),
            protocol,
            mode: mode.into(),
            players,
            max: 8,
            state: state.into(),
            password: false,
        };
        let v = toon_shared::consts::PROTOCOL_VERSION as u64;
        let search = |list: &[Seen], back: Duration| {
            let mut ps = Parties::default();
            let t = tok(0);
            let call = |ps: &mut Parties, op: Value| {
                let mut op = op;
                op["token"] = json!(t);
                op["protocol"] = json!(v);
                ps.call("10.0.0.1".parse().unwrap(), &op, list)
            };
            call(&mut ps, json!({"op": "mode", "mode": "br"}));
            let first = call(&mut ps, json!({"op": "search"}));
            let k = ps.people[&t].party;
            if let Some(p) = ps.parties.get_mut(&k) {
                if let Doing::Searching(_) = p.doing {
                    p.doing = Doing::Searching(Instant::now() - back);
                }
            }
            let later = call(&mut ps, json!({}));
            let state = |a: &Value| {
                (
                    a["party"]["state"].as_str().unwrap_or("").to_string(),
                    a["party"]["why"].as_str().unwrap_or("").to_string(),
                )
            };
            (state(&first), state(&later))
        };
        let nothing = |why: &str| ("nothing".to_string(), why.to_string());
        let searching = ("searching".to_string(), String::new());
        // waiting would not help: told at once (and a solo player waits for nobody)
        assert_eq!(search(&[], Duration::ZERO).0, nothing("no_servers"));
        let old = [server("br", 0, "Warmup", v - 1)];
        assert_eq!(search(&old, Duration::ZERO).0, nothing("version"));
        let tdm = [server("tdm", 0, "Live", v)];
        assert_eq!(search(&tdm, Duration::ZERO).0, nothing("mode"));
        let mut locked = server("br", 0, "Warmup", v);
        locked.password = true;
        assert_eq!(search(&[locked], Duration::ZERO).0, nothing("password"));
        // waiting might: searching, then told why
        let full = [server("br", 8, "Warmup", v)];
        assert_eq!(
            search(&full, Duration::ZERO),
            (searching.clone(), searching.clone())
        );
        assert_eq!(search(&full, SEARCH_FOR * 2).1, nothing("full"));
        let started = [server("br", 3, "Live", v)];
        assert_eq!(search(&started, SEARCH_FOR * 2).1, nothing("started"));
        // and one that fits is taken at once
        let fits = [server("br", 3, "Warmup", v)];
        assert_eq!(search(&fits, Duration::ZERO).0 .0, "idle");
    }

    #[test]
    fn bad_tokens_are_refused() {
        let mut ps = Parties::default();
        assert!(call(&mut ps, "short", "X", json!({}))["error"].is_string());
        assert!(call(&mut ps, &"z".repeat(32), "X", json!({}))["error"].is_string());
        for k in 0..PER_IP {
            let t = format!("{k:032x}");
            assert!(call(&mut ps, &t, "X", json!({}))["error"].is_null());
        }
        assert!(call(&mut ps, &format!("{:032x}", 999), "X", json!({}))["error"].is_string());
    }
}

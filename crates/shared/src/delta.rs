//! Snapshot deltas: the server tells each client only what changed since a snapshot the
//! client says it has (`InputState::snap_ack`), and the client puts the whole snapshot
//! back together from that one. With nothing to tell it against (nothing acknowledged
//! yet, or that one too old), everything is told: a lost packet breaks nothing, the next
//! one is told against what did arrive.
//!
//! `diff(base, new)` and `apply(base, delta)` are exact: `apply(base, diff(base, new))`
//! is `new`, field for field.

use crate::protocol::*;
use serde::{Deserialize, Serialize};

/// A snapshot, told against an earlier one (`base`; 0: against nothing).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SnapDelta {
    pub tick: u32,
    /// The tick of the snapshot this one is told against; 0: none, everything is here.
    pub base: u32,
    /// The match's state, clock and score, when any of it changed.
    pub head: Option<Head>,
    /// Players that are new or changed.
    pub players: Vec<PlayerDelta>,
    /// Players no longer in it.
    pub players_gone: Vec<u8>,
    /// The players' order, when putting them together would not give it.
    pub players_order: Option<Vec<u8>>,
    pub me: Option<MeSnap>,
    /// Things that are new or changed (whole).
    pub ents: Vec<EntSnap>,
    /// Things no longer in it (by `key`).
    pub ents_gone: Vec<(u8, u16)>,
    /// The things' order, when putting them together would not give it.
    pub ents_order: Option<Vec<(u8, u16)>>,
    pub bomb: Option<Option<BombSnap>>,
    /// Shots are what happened this tick, not state: always all of them.
    pub shots: Vec<ShotFx>,
    pub br: Option<Option<BrSnap>>,
    pub ready: Option<Option<(u8, u8, bool, u16)>>,
    pub pings: Option<Vec<PingSnap>>,
    pub lobby: Option<Option<LobbySnap>>,
}

/// The few numbers at the top of a snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub state: MatchState,
    pub time_left: f32,
    pub scores: [i32; 2],
    pub overtime: bool,
}

/// Players' positions go on a grid of 1/64 m (1.6 cm) and their look on one of 1/65536
/// of a turn, so that a step is told in a byte or two (`PlayerDelta`). The server puts
/// them there itself (`grid_pos`, `grid_angle`), so a snapshot put together is exactly
/// the one made.
pub const POS_STEPS: f32 = 64.0;
const ANGLE_STEP: f32 = std::f32::consts::TAU / 65536.0;

fn pos_q(v: f32) -> i32 {
    if v.is_finite() {
        (v * POS_STEPS).round() as i32
    } else {
        0
    }
}

fn pos_of(q: i32) -> f32 {
    q as f32 / POS_STEPS
}

fn angle_q(a: f32) -> i32 {
    if a.is_finite() {
        (a / ANGLE_STEP).round() as i32
    } else {
        0
    }
}

fn angle_of(q: i32) -> f32 {
    q as f32 * ANGLE_STEP
}

/// A player's position on the grid deltas tell (a broken one: the origin).
pub fn grid_pos(p: V3) -> V3 {
    p.map(|v| pos_of(pos_q(v)))
}

/// An angle on the grid deltas tell (turned into -π..π first, so it stays exact).
pub fn grid_angle(a: f32) -> f32 {
    angle_of(angle_q(crate::wrap_angle(a)))
}

/// One player against the same player in the base: what changed (a new one: everything).
/// Position and look in grid steps (`POS_STEPS`), from the base's (a new one: from 0) —
/// small numbers, a byte each for a step of up to 2 m.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerDelta {
    pub id: u8,
    pub pos: Option<[i32; 3]>,
    pub look: Option<(i32, i32)>,
    /// Everything else, which seldom changes.
    pub rest: Option<PlayerRest>,
}

/// The seldom-changing part of a player.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerRest {
    pub team: crate::Team,
    pub alive: bool,
    pub stance: u8,
    pub weapon: crate::weapons::WeaponId,
    pub flags: u8,
    pub skin: u8,
    pub squad: u8,
}

/// What tells a thing from the others: its kind and its number.
pub fn key(e: &EntSnap) -> (u8, u16) {
    let kind = match e {
        EntSnap::Grenade { .. } => 0,
        EntSnap::Fire { .. } => 1,
        EntSnap::Smoke { .. } => 2,
        EntSnap::Heli { .. } => 3,
        EntSnap::Plane { .. } => 4,
        EntSnap::Vehicle { .. } => 5,
        EntSnap::Drop { .. } => 6,
        EntSnap::Weapon { .. } => 7,
        EntSnap::Loot { .. } => 8,
        EntSnap::DeathBox { .. } => 9,
        EntSnap::AirDrop { .. } => 10,
        EntSnap::Car { .. } => 11,
    };
    (kind, e.id())
}

/// The order `apply` puts things in: the base's (less the gone), then the new ones as
/// they come; None when it is `want` already.
fn reorder<K: PartialEq + Copy>(
    base: &[K],
    gone: &[K],
    told: impl Iterator<Item = K>,
    want: &[K],
) -> Option<Vec<K>> {
    let mut got: Vec<K> = base.iter().filter(|k| !gone.contains(k)).copied().collect();
    for k in told {
        if !got.contains(&k) {
            got.push(k);
        }
    }
    (got != want).then(|| want.to_vec())
}

/// `items` in `order` (by `key_of`).
fn put_in_order<T, K: PartialEq>(items: &mut Vec<T>, order: &[K], key_of: impl Fn(&T) -> K) {
    let mut rest: Vec<Option<T>> = std::mem::take(items).into_iter().map(Some).collect();
    for k in order {
        if let Some(slot) = rest
            .iter_mut()
            .find(|t| t.as_ref().is_some_and(|t| key_of(t) == *k))
        {
            items.extend(slot.take());
        }
    }
    items.extend(rest.into_iter().flatten());
}

fn rest_of(p: &PlayerSnap) -> PlayerRest {
    PlayerRest {
        team: p.team,
        alive: p.alive,
        stance: p.stance,
        weapon: p.weapon,
        flags: p.flags,
        skin: p.skin,
        squad: p.squad,
    }
}

/// `new` if it differs from `old`.
fn changed<T: PartialEq + Clone>(old: Option<&T>, new: &T) -> Option<T> {
    (old != Some(new)).then(|| new.clone())
}

/// `new`, told against `base` (None: against nothing, everything is told).
pub fn diff(base: Option<(u32, &Snapshot)>, new: &Snapshot) -> SnapDelta {
    let b = base.map(|b| b.1);
    let head = Head {
        state: new.state,
        time_left: new.time_left,
        scores: new.scores,
        overtime: new.overtime,
    };
    let old_head = b.map(|b| Head {
        state: b.state,
        time_left: b.time_left,
        scores: b.scores,
        overtime: b.overtime,
    });
    let mut players = Vec::new();
    for p in &new.players {
        let old = b.and_then(|b| b.players.iter().find(|o| o.id == p.id));
        let pos = p.pos.map(pos_q);
        let was = old.map_or([0; 3], |o| o.pos.map(pos_q));
        let look = (angle_q(p.yaw), angle_q(p.pitch));
        let looked = old.map_or((0, 0), |o| (angle_q(o.yaw), angle_q(o.pitch)));
        let d = PlayerDelta {
            id: p.id,
            pos: (old.is_none() || pos != was).then(|| {
                [
                    pos[0].wrapping_sub(was[0]),
                    pos[1].wrapping_sub(was[1]),
                    pos[2].wrapping_sub(was[2]),
                ]
            }),
            look: (old.is_none() || look != looked)
                .then(|| (look.0.wrapping_sub(looked.0), look.1.wrapping_sub(looked.1))),
            rest: changed(old.map(rest_of).as_ref(), &rest_of(p)),
        };
        if old.is_none() || d.pos.is_some() || d.look.is_some() || d.rest.is_some() {
            players.push(d);
        }
    }
    let players_gone = b.map_or(Vec::new(), |b| {
        b.players
            .iter()
            .filter(|o| !new.players.iter().any(|p| p.id == o.id))
            .map(|o| o.id)
            .collect()
    });
    let ids = |s: &Snapshot| s.players.iter().map(|p| p.id).collect::<Vec<_>>();
    let players_order = reorder(
        &b.map_or(Vec::new(), ids),
        &players_gone,
        players.iter().map(|p| p.id),
        &ids(new),
    );
    let mut ents = Vec::new();
    for e in &new.ents {
        let old = b.and_then(|b| b.ents.iter().find(|o| key(o) == key(e)));
        if old != Some(e) {
            ents.push(e.clone());
        }
    }
    let keys = |s: &Snapshot| s.ents.iter().map(key).collect::<Vec<_>>();
    let new_keys = keys(new);
    let ents_gone: Vec<(u8, u16)> = b.map_or(Vec::new(), |b| {
        keys(b)
            .into_iter()
            .filter(|k| !new_keys.contains(k))
            .collect()
    });
    let ents_order = reorder(
        &b.map_or(Vec::new(), keys),
        &ents_gone,
        ents.iter().map(key),
        &new_keys,
    );
    SnapDelta {
        tick: new.tick,
        base: base.map_or(0, |b| b.0),
        head: changed(old_head.as_ref(), &head),
        players,
        players_gone,
        players_order,
        me: changed(b.map(|b| &b.me), &new.me),
        ents,
        ents_gone,
        ents_order,
        bomb: changed(b.map(|b| &b.bomb), &new.bomb),
        shots: new.shots.clone(),
        br: changed(b.map(|b| &b.br), &new.br),
        ready: changed(b.map(|b| &b.ready), &new.ready),
        pings: changed(b.map(|b| &b.pings), &new.pings),
        lobby: changed(b.map(|b| &b.lobby), &new.lobby),
    }
}

/// The snapshot `d` tells, put together on `base` (the snapshot of tick `d.base`; None
/// when `d.base` is 0). None if it cannot be: something it leaves out is missing.
pub fn apply(base: Option<&Snapshot>, d: &SnapDelta) -> Option<Snapshot> {
    let b = match (d.base, base) {
        (0, _) => None,
        (t, Some(b)) if b.tick == t => Some(b),
        _ => return None,
    };
    let head = pick(
        &d.head,
        b.map(|b| Head {
            state: b.state,
            time_left: b.time_left,
            scores: b.scores,
            overtime: b.overtime,
        }),
    )?;
    // players: the base's, less the gone, with the changes; in the order sent
    let mut players: Vec<PlayerSnap> = b.map_or(Vec::new(), |b| {
        b.players
            .iter()
            .filter(|o| !d.players_gone.contains(&o.id))
            .cloned()
            .collect()
    });
    for p in &d.players {
        match players.iter_mut().find(|o| o.id == p.id) {
            Some(o) => {
                if let Some(step) = p.pos {
                    let was = o.pos.map(pos_q);
                    o.pos = [0, 1, 2].map(|k| pos_of(was[k].wrapping_add(step[k])));
                }
                if let Some((dy, dp)) = p.look {
                    o.yaw = angle_of(angle_q(o.yaw).wrapping_add(dy));
                    o.pitch = angle_of(angle_q(o.pitch).wrapping_add(dp));
                }
                if let Some(r) = &p.rest {
                    set_rest(o, r);
                }
            }
            None => {
                // a new one: all of it is here
                let (pos, (yaw, pitch), r) = (p.pos?, p.look?, p.rest.as_ref()?);
                let mut o = PlayerSnap {
                    id: p.id,
                    team: r.team,
                    alive: r.alive,
                    pos: pos.map(pos_of),
                    yaw: angle_of(yaw),
                    pitch: angle_of(pitch),
                    stance: 0,
                    weapon: r.weapon,
                    flags: 0,
                    skin: 0,
                    squad: 0,
                };
                set_rest(&mut o, r);
                players.push(o);
            }
        }
    }
    if let Some(order) = &d.players_order {
        put_in_order(&mut players, order, |p| p.id);
    }
    let mut ents: Vec<EntSnap> = b.map_or(Vec::new(), |b| {
        b.ents
            .iter()
            .filter(|o| !d.ents_gone.contains(&key(o)))
            .cloned()
            .collect()
    });
    for e in &d.ents {
        match ents.iter_mut().find(|o| key(o) == key(e)) {
            Some(o) => *o = e.clone(),
            None => ents.push(e.clone()),
        }
    }
    if let Some(order) = &d.ents_order {
        put_in_order(&mut ents, order, key);
    }
    Some(Snapshot {
        tick: d.tick,
        state: head.state,
        time_left: head.time_left,
        scores: head.scores,
        overtime: head.overtime,
        players,
        me: pick(&d.me, b.map(|b| b.me.clone()))?,
        ents,
        bomb: pick(&d.bomb, b.map(|b| b.bomb.clone()))?,
        shots: d.shots.clone(),
        br: pick(&d.br, b.map(|b| b.br.clone()))?,
        ready: pick(&d.ready, b.map(|b| b.ready))?,
        pings: pick(&d.pings, b.map(|b| b.pings.clone()))?,
        lobby: pick(&d.lobby, b.map(|b| b.lobby.clone()))?,
    })
}

/// What a delta tells (`new`), or what the base had.
fn pick<T: Clone>(new: &Option<T>, old: Option<T>) -> Option<T> {
    new.clone().or(old)
}

fn set_rest(o: &mut PlayerSnap, r: &PlayerRest) {
    o.team = r.team;
    o.alive = r.alive;
    o.stance = r.stance;
    o.weapon = r.weapon;
    o.flags = r.flags;
    o.skin = r.skin;
    o.squad = r.squad;
}

/// How many snapshots each side keeps to tell deltas against: about a second.
pub const KEEP: usize = 32;

/// The server's side, one per client: the snapshots it sent lately (`KEEP`), to tell the
/// next one against the one the client says it has.
#[derive(Default)]
pub struct Sender {
    sent: std::collections::VecDeque<Snapshot>,
}

impl Sender {
    /// How many snapshots it keeps now (never more than `KEEP`).
    pub fn kept(&self) -> usize {
        self.sent.len()
    }

    /// `snap`, told against the snapshot of tick `ack` if that one is still kept (the
    /// client may say anything: one it never got, one from the future, rubbish — then
    /// everything is told).
    pub fn delta(&mut self, ack: u32, mut snap: Snapshot) -> SnapDelta {
        // (time went back: nothing kept counts any more)
        if self.sent.back().is_some_and(|b| b.tick >= snap.tick) {
            self.sent.clear();
        }
        let base = (ack != 0)
            .then(|| self.sent.iter().find(|s| s.tick == ack))
            .flatten();
        let d = diff(base.map(|b| (b.tick, b)), &snap);
        // (shots are not told against anything)
        snap.shots.clear();
        self.sent.push_back(snap);
        while self.sent.len() > KEEP {
            self.sent.pop_front();
        }
        d
    }
}

/// The client's side: the snapshots it put together lately (`KEEP`), for deltas told
/// against them.
#[derive(Default)]
pub struct Receiver {
    have: std::collections::VecDeque<Snapshot>,
}

impl Receiver {
    /// The snapshot `d` tells, if its base is still here (else it is dropped: the server
    /// tells the next one against what we say we have).
    pub fn receive(&mut self, d: &SnapDelta) -> Option<Snapshot> {
        let base = match d.base {
            0 => None,
            t => Some(self.have.iter().find(|s| s.tick == t)?),
        };
        let snap = apply(base, d)?;
        // (time went far back — a new server: what we kept is no use)
        if self.newest().is_some_and(|n| n > snap.tick + 1000) {
            self.have.clear();
        }
        if !self.have.iter().any(|s| s.tick == snap.tick) {
            let mut kept = snap.clone();
            kept.shots.clear();
            let at = self.have.partition_point(|s| s.tick < kept.tick);
            self.have.insert(at, kept);
            while self.have.len() > KEEP {
                self.have.pop_front();
            }
        }
        Some(snap)
    }

    /// How many snapshots it keeps now (never more than `KEEP`).
    pub fn kept(&self) -> usize {
        self.have.len()
    }

    fn newest(&self) -> Option<u32> {
        self.have.back().map(|s| s.tick)
    }

    /// What to tell the server we have: the newest snapshot kept (0: none).
    pub fn ack(&self) -> u32 {
        self.newest().unwrap_or(0)
    }

    /// Forget everything (a new connection).
    pub fn clear(&mut self) {
        self.have.clear();
    }
}

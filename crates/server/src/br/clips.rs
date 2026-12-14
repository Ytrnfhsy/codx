//! Replays of the battle royale's moments, recorded by the server: a player's game sees
//! only what is near them, so a kill on the far side of the island is replayed from here.
//!
//! Every tick of a round the server keeps the last `RING_SECS` of what a camera could
//! show (players, vehicles, grenades, fires, smoke, shots, kills). A moment is cut out
//! `TAIL` after it happens: the seconds around it, with only what is within `REACH` of
//! the one who made it and the one it happened to, encoded and squeezed with LZ4. At the
//! match's end the best few are picked (the main one first) and sent to the players
//! watching the results a little at a time (`RATE` a second each), the main one first;
//! whatever has not arrived when the next match starts is shown as a card.

use super::*;
use crate::game::Player;
use std::collections::{HashMap, VecDeque};
use toon_shared::protocol::{BrMoment, Clip, ClipFrame, ClipKill, EntSnap, MomentKind, S2C};

/// Seconds of history kept.
pub const RING_SECS: f64 = 10.0;
/// A clip starts this long before its moment...
pub const LEAD: f64 = 4.0;
/// ...and ends this long after it.
pub const TAIL: f64 = 1.6;
/// What is in a clip: within this many metres of its two players (on the ground).
pub const REACH: f32 = 150.0;
/// Clips at a match's end, at most.
pub const SHOWN: usize = 6;
/// Bytes a second of clips to each player watching the results.
pub const RATE: f32 = 16_000.0;
/// Bytes in a piece of a clip.
pub const PART: usize = 1000;
/// Kills in a streak at least, each within this many seconds of the one before.
pub const STREAK: usize = 3;
pub const STREAK_GAP: f64 = 6.0;

/// A cut clip, squeezed and in pieces, and how big it was before.
#[derive(Clone, Debug)]
pub struct CutClip {
    pub parts: Vec<Vec<u8>>,
    pub raw: usize,
}

/// What the recording cost and sent (the server log at the match's end, the bench).
#[derive(Clone, Debug, Default)]
pub struct ClipStats {
    /// Clips cut, their bytes before and after squeezing.
    pub cut: usize,
    pub raw: usize,
    pub packed: usize,
    /// Bytes sent to all the players watching, and the most to one of them.
    pub sent: usize,
    pub sent_most: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Clips {
    pub ring: VecDeque<ClipFrame>,
    pub kills: VecDeque<ClipKill>,
    /// Each moment's clip (by its index in `BrState::moments`) once cut.
    pub cut: HashMap<usize, CutClip>,
    /// Moments to cut once their tail is recorded.
    pub pending: Vec<usize>,
    /// Kills in a row by each player (times), for streaks.
    pub runs: HashMap<u8, Vec<f64>>,
    /// The moments shown at the end (indices into `BrState::moments`), the main one first.
    pub shown: Vec<usize>,
    /// What each player watching has been sent: (clip, its next piece, bytes they may
    /// be sent now, bytes sent).
    pub sending: HashMap<u8, (usize, usize, f32, usize)>,
    /// When the sending began (the match's end), and who has had all of it (told in the
    /// server log once).
    pub since: f64,
    pub done: Vec<u8>,
    pub stats: ClipStats,
}

impl Clips {
    /// Bytes the history takes (roughly: what its frames hold).
    pub fn ring_bytes(&self) -> usize {
        self.ring
            .iter()
            .map(|f| {
                size_of::<ClipFrame>()
                    + f.players.capacity() * size_of::<toon_shared::protocol::PlayerSnap>()
                    + f.ents.capacity() * size_of::<EntSnap>()
                    + f.shots.capacity() * size_of::<toon_shared::protocol::ShotFx>()
            })
            .sum()
    }
}

/// Where a thing in a clip is, on the ground.
fn ent_pos(e: &EntSnap) -> Option<Vec3> {
    let p = match e {
        EntSnap::Grenade { pos, .. }
        | EntSnap::Fire { pos, .. }
        | EntSnap::Smoke { pos, .. }
        | EntSnap::Car { pos, .. }
        | EntSnap::Vehicle { pos, .. } => pos,
        _ => return None,
    };
    Some(Vec3::from_array(*p))
}

/// How much a moment is worth showing, the last shot above all.
fn worth(kind: MomentKind, value: f32) -> f32 {
    match kind {
        MomentKind::LastShot => 1e9,
        MomentKind::SquadWipe => 400.0 + value * 10.0,
        MomentKind::Streak => 300.0 + value * 50.0,
        MomentKind::LongKill => value,
        MomentKind::ReviveUnderFire => 250.0,
    }
}

impl Game {
    /// Keeps this tick for the replays (a round on, and the seconds after it).
    pub(crate) fn br_clip_record(&mut self) {
        let recording =
            self.mode == Mode::Br && (self.br.running || self.state == MatchState::PostMatch);
        if !recording {
            return;
        }
        let _p = toon_shared::prof::scope("br: moment replays");
        let players = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.team.is_playing() && !p.in_plane && (p.alive || p.downed))
            .map(|p| self.player_snap(p, toon_shared::Team::Spectator, u8::MAX, false))
            .collect();
        let mut ents: Vec<EntSnap> = self.car_snaps().collect();
        for g in &self.grenades {
            ents.push(EntSnap::Grenade {
                id: g.id,
                pos: g.pos.to_array(),
                smoke: g.smoke,
                kind: g.kind,
            });
        }
        for f in &self.fires {
            ents.push(EntSnap::Fire {
                id: f.id,
                pos: f.pos.to_array(),
                radius: f.radius,
            });
        }
        for &(id, pos, born) in &self.smokes {
            ents.push(EntSnap::Smoke {
                id,
                pos: pos.to_array(),
                age: (self.time - born) as f32,
            });
        }
        let now = self.time;
        let c = &mut self.br.clips;
        c.ring.push_back(ClipFrame {
            t: now,
            players,
            ents,
            shots: self.shots.clone(),
        });
        while c.ring.front().is_some_and(|f| f.t < now - RING_SECS) {
            c.ring.pop_front();
        }
        while c.kills.front().is_some_and(|k| k.t < now - RING_SECS) {
            c.kills.pop_front();
        }
        // the moments whose tail is in
        let due: Vec<usize> = c
            .pending
            .iter()
            .copied()
            .filter(|&i| self.br.moments.get(i).is_some_and(|m| m.t + TAIL <= now))
            .collect();
        self.br.clips.pending.retain(|i| !due.contains(i));
        for i in due {
            self.br_clip_cut(i);
        }
        self.br_clip_send();
    }

    /// A kill, for the replays.
    pub(crate) fn br_clip_kill(&mut self, k: ClipKill) {
        if self.mode == Mode::Br && self.br.running {
            self.br.clips.kills.push_back(k);
        }
    }

    /// A moment to cut once its tail is in (again, if it grew: a streak).
    pub(crate) fn br_clip_later(&mut self, moment: usize) {
        let c = &mut self.br.clips;
        if !c.pending.contains(&moment) {
            c.pending.push(moment);
        }
    }

    /// Cuts out a moment's replay.
    fn br_clip_cut(&mut self, i: usize) {
        let Some(m) = self.br.moments.get(i) else {
            return;
        };
        let (t0, t1) = (m.t0 - LEAD, m.t + TAIL);
        let centres = m.at.clone();
        let near = |q: Vec3| {
            centres
                .iter()
                .any(|c| vec2(q.x - c.x, q.z - c.z).length_squared() < REACH * REACH)
        };
        let c = &self.br.clips;
        let frames: Vec<ClipFrame> = c
            .ring
            .iter()
            .filter(|f| f.t >= t0 && f.t <= t1)
            .map(|f| ClipFrame {
                t: f.t,
                players: f
                    .players
                    .iter()
                    .filter(|p| {
                        p.id == m.who || Some(p.id) == m.whom_id || near(Vec3::from_array(p.pos))
                    })
                    .cloned()
                    .collect(),
                ents: f
                    .ents
                    .iter()
                    .filter(|e| ent_pos(e).is_some_and(near))
                    .cloned()
                    .collect(),
                shots: f
                    .shots
                    .iter()
                    .filter(|s| near(Vec3::from_array(s.from)) || near(Vec3::from_array(s.to)))
                    .cloned()
                    .collect(),
            })
            .collect();
        let ids: Vec<u8> = {
            let mut v: Vec<u8> = frames
                .iter()
                .flat_map(|f| f.players.iter().map(|p| p.id))
                .collect();
            v.sort();
            v.dedup();
            v
        };
        let clip = Clip {
            t: m.t,
            who: m.who,
            whom: m.whom_id,
            kills: c
                .kills
                .iter()
                .filter(|k| k.t >= t0 && k.t <= t1 && ids.contains(&k.victim))
                .cloned()
                .collect(),
            names: ids
                .iter()
                .filter_map(|id| self.p(*id))
                .map(|p| (p.id, p.name.clone(), p.team))
                .collect(),
            frames,
        };
        let (packed, raw) = clip.pack();
        let st = &mut self.br.clips.stats;
        st.cut += 1;
        st.raw += raw;
        st.packed += packed.len();
        let parts = packed.chunks(PART).map(|c| c.to_vec()).collect();
        self.br.clips.cut.insert(i, CutClip { parts, raw });
    }

    /// The moments shown at the match's end: the last shot first, then the best of the
    /// rest (one per kill: a long kill that was also the last shot is the last shot);
    /// bots' left out when bots are hidden.
    pub fn br_pick_moments(&mut self) -> Vec<BrMoment> {
        let hide = self.hide_bots();
        let ms = &self.br.moments;
        let mut order: Vec<usize> = (0..ms.len()).filter(|&i| !(hide && ms[i].bot)).collect();
        order.sort_by(|&a, &b| {
            worth(ms[b].kind, ms[b].value).total_cmp(&worth(ms[a].kind, ms[a].value))
        });
        let mut shown: Vec<usize> = Vec::new();
        for i in order {
            let m = &ms[i];
            // (the same kill told twice: keep the better)
            let twice = shown.iter().any(|&j| {
                let o = &ms[j];
                o.who == m.who && o.whom == m.whom && (o.t - m.t).abs() < 0.5
            });
            if !twice {
                shown.push(i);
            }
            if shown.len() == SHOWN {
                break;
            }
        }
        // (the last shot's tail is still being recorded: it is cut shortly)
        for &i in &shown {
            if !self.br.clips.cut.contains_key(&i) {
                self.br_clip_later(i);
            }
        }
        let t0 = self.br.plane_t0;
        let out = shown
            .iter()
            .map(|&i| {
                let m = &self.br.moments[i];
                BrMoment {
                    kind: m.kind,
                    who: m.who,
                    who_name: m.name.clone(),
                    whom: m.whom.clone(),
                    value: m.value,
                    weapon: m.weapon,
                    clock: (m.t - t0).max(0.0) as f32,
                    bot: m.bot,
                    clip: true,
                }
            })
            .collect();
        self.br.clips.shown = shown;
        self.br.clips.sending.clear();
        self.br.clips.since = self.time;
        self.br.clips.done.clear();
        out
    }

    /// Sends the players watching the results the next pieces of the clips, the main one
    /// first, `RATE` bytes a second each at most.
    fn br_clip_send(&mut self) {
        if self.state != MatchState::PostMatch || self.br.clips.shown.is_empty() {
            return;
        }
        let watching: Vec<u8> = self
            .players
            .iter()
            .flatten()
            .filter(|p: &&Player| !p.is_bot())
            .map(|p| p.id)
            .collect();
        let dt = toon_shared::consts::TICK_DT;
        let mut out = Vec::new();
        let c = &mut self.br.clips;
        c.sending.retain(|id, _| watching.contains(id));
        for id in watching {
            let s = c.sending.entry(id).or_insert((0, 0, 0.0, 0));
            s.2 = (s.2 + RATE * dt).min(RATE);
            while s.0 < c.shown.len() {
                // (a clip not cut yet holds up the ones after it: the main one first)
                let Some(clip) = c.cut.get(&c.shown[s.0]) else {
                    break;
                };
                let Some(part) = clip.parts.get(s.1) else {
                    s.0 += 1;
                    s.1 = 0;
                    continue;
                };
                if (part.len() as f32) > s.2 {
                    break;
                }
                s.2 -= part.len() as f32;
                s.3 += part.len();
                out.push((
                    id,
                    S2C::ClipPart {
                        clip: s.0 as u8,
                        part: s.1 as u16,
                        parts: clip.parts.len() as u16,
                        data: part.clone(),
                    },
                ));
                s.1 += 1;
            }
        }
        let sent: usize = out
            .iter()
            .map(|(_, m)| match m {
                S2C::ClipPart { data, .. } => data.len(),
                _ => 0,
            })
            .sum();
        c.stats.sent += sent;
        c.stats.sent_most = c.sending.values().map(|s| s.3).max().unwrap_or(0);
        for (id, m) in out {
            self.send(id, m);
        }
        // (the log tells when each had them all: what it takes on a real server)
        let c = &self.br.clips;
        let finished: Vec<(u8, usize)> = c
            .sending
            .iter()
            .filter(|(id, s)| s.0 >= c.shown.len() && !c.done.contains(id))
            .map(|(id, s)| (*id, s.3))
            .collect();
        let sizes: Vec<String> = c
            .shown
            .iter()
            .map(|i| {
                c.cut.get(i).map_or("—".into(), |k| {
                    let packed: usize = k.parts.iter().map(Vec::len).sum();
                    format!("{:.1}/{:.1}", packed as f32 / 1024.0, k.raw as f32 / 1024.0)
                })
            })
            .collect();
        let secs = self.time - c.since;
        for (id, bytes) in finished {
            self.br.clips.done.push(id);
            let name = self.p(id).map(|p| p.name.clone()).unwrap_or_default();
            self.logf(format!(
                "Повтори моментів: {name} має всі {} за {secs:.1} с, {:.1} КБ (КБ стиснено/до: {})",
                sizes.len(),
                bytes as f32 / 1024.0,
                sizes.join(", ")
            ));
        }
    }
}

//! Domination: three points, each taken by standing on it without an enemy there; the
//! points a side holds score for it all the time. First to the limit, or ahead when the
//! time is up, wins.

use crate::game::{Dest, Game};
use toon_shared::arcade::{PointInfo, POINT_HEIGHT, POINT_RADIUS};
use toon_shared::lang::t;
use toon_shared::protocol::S2C;
use toon_shared::{tr, vec2, Team, Vec3};

/// Seconds one player takes a neutral point in (an enemy's is made neutral first).
const TAKE_TIME: f32 = 7.0;
/// Seconds between points scored.
const SCORE_EVERY: f64 = 5.0;
/// Score for whoever stands on a point as it is taken.
const SCORE_TAKE: i32 = 15;

#[derive(Clone, Debug, Default)]
pub struct Point {
    pub pos: Vec3,
    pub owner: Option<Team>,
    pub taker: Option<Team>,
    /// How far the taker is, 0..1.
    pub progress: f32,
    pub contested: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Dom {
    pub points: [Point; 3],
    next_score: f64,
}

pub fn letter(k: usize) -> char {
    ['A', 'B', 'C'][k.min(2)]
}

impl Game {
    /// The points stand where Sabotage has its sites and its bomb: open, reachable places
    /// made for fighting over, one by each side and one in the middle.
    pub(crate) fn dom_reset(&mut self) {
        let at = [self.map.sites[0], self.map.bomb, self.map.sites[1]];
        self.dom = Dom::default();
        for (p, pos) in self.dom.points.iter_mut().zip(at) {
            let floor = self.world.floor_below(pos + Vec3::Y, 4.0).unwrap_or(pos.y);
            p.pos = Vec3::new(pos.x, floor, pos.z);
        }
    }

    pub(crate) fn dom_info(&self) -> Vec<PointInfo> {
        self.dom
            .points
            .iter()
            .map(|p| PointInfo {
                pos: p.pos.to_array(),
                owner: p.owner,
                taker: p.taker,
                // (in steps of five: the screen fills the rest in)
                progress: ((p.progress * 20.0) as u8).min(20) * 5,
                contested: p.contested,
            })
            .collect()
    }

    fn on_point(&self, k: usize, team: Team) -> impl Iterator<Item = u8> + '_ {
        let at = self.dom.points[k].pos;
        self.players
            .iter()
            .flatten()
            .filter(move |p| {
                let d = p.body.pos - at;
                p.alive
                    && p.team == team
                    && p.driving.is_none()
                    && vec2(d.x, d.z).length() < POINT_RADIUS
                    && d.y.abs() < POINT_HEIGHT
            })
            .map(|p| p.id)
    }

    pub(crate) fn update_dom(&mut self, dt: f32) {
        for k in 0..self.dom.points.len() {
            let here = [Team::Allies, Team::Axis].map(|t| self.on_point(k, t).count());
            let p = &mut self.dom.points[k];
            p.contested = here[0] > 0 && here[1] > 0;
            let alone = match here {
                [n, 0] if n > 0 => Some((Team::Allies, n)),
                [0, n] if n > 0 => Some((Team::Axis, n)),
                _ => None,
            };
            let Some((team, n)) = alone else {
                // left alone, a point goes back to how it was
                if !p.contested {
                    p.progress -= dt / TAKE_TIME;
                    if p.progress <= 0.0 {
                        p.progress = 0.0;
                        p.taker = None;
                    }
                }
                continue;
            };
            if p.owner == Some(team) {
                p.progress = 0.0;
                p.taker = None;
                continue;
            }
            if p.taker != Some(team) {
                p.taker = Some(team);
                p.progress = 0.0;
            }
            // two take it half as quick again, three twice; more help no further
            p.progress += dt / TAKE_TIME * (1.0 + 0.5 * (n.min(3) - 1) as f32);
            if p.progress < 1.0 {
                continue;
            }
            p.progress = 0.0;
            // an enemy's point becomes nobody's first
            if p.owner.take().is_some() {
                continue;
            }
            p.owner = Some(team);
            p.taker = None;
            self.point_taken(k, team);
        }
        if self.time >= self.dom.next_score {
            self.dom.next_score = self.time + SCORE_EVERY;
            for k in 0..self.dom.points.len() {
                if let Some(t) = self.dom.points[k].owner {
                    self.scores[t.index()] += 1;
                }
            }
            let limit = self.cfg.dom.score_limit;
            let [a, b] = self.scores;
            if a.max(b) >= limit && a != b {
                let w = if a > b { Team::Allies } else { Team::Axis };
                self.end_match(Some(w), ("Досягнуто ліміту очок", "Score limit reached"));
            }
        }
    }

    fn point_taken(&mut self, k: usize, team: Team) {
        let who: Vec<u8> = self.on_point(k, team).collect();
        for id in who {
            if let Some(p) = self.pm(id) {
                p.score += SCORE_TAKE;
            }
            self.say(Dest::One(id), || S2C::ScorePopup {
                points: SCORE_TAKE,
                text: t("Точку взято", "Point taken").into(),
            });
        }
        let l = letter(k);
        self.say(Dest::Team(team), || S2C::Center {
            text: tr!("Точка {l} наша!", "Point {l} is ours!"),
            secs: 2.0,
        });
        self.say(Dest::Team(team.enemy()), || S2C::Center {
            text: tr!("Ворог узяв точку {l}", "The enemy took point {l}"),
            secs: 2.0,
        });
    }

    /// Where a bot goes: the nearest point its side does not hold (each bot weighs them
    /// its own way, so they split up), else one of ours to guard. And whether it stands
    /// on it taking it.
    pub(crate) fn dom_goal(&self, id: u8, team: Team, pos: Vec3) -> (Vec3, bool) {
        let weigh = |k: usize| {
            let p = &self.dom.points[k];
            let own = if p.owner == Some(team) && p.taker.is_none() {
                60.0
            } else {
                0.0
            };
            // (its liking for a point changes with every twenty seconds)
            let taste = (id as usize * 7 + k * 5 + (self.time / 20.0) as usize) % 4;
            pos.distance(p.pos) + own + taste as f32 * 12.0
        };
        let k = (0..self.dom.points.len())
            .min_by(|a, b| weigh(*a).total_cmp(&weigh(*b)))
            .unwrap_or(1);
        let p = &self.dom.points[k];
        let taking = p.owner != Some(team) && pos.distance(p.pos) < POINT_RADIUS * 1.5;
        (p.pos, taking)
    }
}

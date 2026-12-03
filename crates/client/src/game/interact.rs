//! What the use key works on: things on the ground, cars, doors, the bomb.

use super::*;
use toon_shared::interact as reach;
use toon_shared::interact::{self, Interactable, Kind, Reacher, Target};

impl GameClient {
    /// What the use key works on now (`interact::choose`: in reach, looked at, not
    /// through a wall; the last choice kept unless another is clearly better).
    pub(super) fn find_pickup(&self) -> Option<(u16, Pick)> {
        let things = self.usable_things();
        let list: Vec<Interactable> = things.iter().map(|t| t.0).collect();
        let who = Reacher {
            feet: self.body.pos,
            eye: self.eye(),
            look: look_dir(self.yaw, self.pitch),
        };
        let last = self.pickup_target.map(|(id, p)| Target {
            kind: kind_of(p),
            id,
        });
        let chosen = interact::choose(&who, &list, last, &self.world)?;
        things
            .iter()
            .find(|t| t.0.target() == chosen.target())
            .map(|t| (chosen.id, t.1))
    }

    /// What the use key would be held on now: a knocked-down squadmate; the enemy site,
    /// carrying the bomb; the bomb planted on our site. (`interact::choose` too: in reach,
    /// not through a wall, the last one kept.)
    pub(super) fn find_hold(&self) -> Option<Interactable> {
        let mut list = Vec::new();
        if let Some(br) = &self.br {
            for m in &br.squad {
                if m.id != self.my_id && m.alive && m.downed {
                    list.push(Interactable {
                        kind: Kind::Revive,
                        id: m.id as u16,
                        pos: Vec3::from_array(m.pos),
                    });
                }
            }
        }
        // landed supply crates, shut
        for e in &self.ents {
            if let EntSnap::AirDrop {
                id,
                pos,
                landed: true,
            } = e
            {
                list.push(Interactable {
                    kind: Kind::SupplyDrop,
                    id: *id,
                    pos: Vec3::from_array(*pos),
                });
            }
        }
        if let (Mode::Sab, Some(b)) = (self.mode, &self.bomb) {
            let me = self.team;
            if b.carrier == Some(self.my_id) {
                let site = me.enemy();
                list.push(Interactable {
                    kind: Kind::BombSite { defuse: false },
                    id: site.index() as u16,
                    pos: self.map.sites[site.index()],
                });
            } else if b.planted_at == Some(me) {
                list.push(Interactable {
                    kind: Kind::BombSite { defuse: true },
                    id: me.index() as u16,
                    pos: Vec3::from_array(b.pos),
                });
            }
        }
        let who = Reacher {
            feet: self.body.pos,
            eye: self.eye(),
            look: look_dir(self.yaw, self.pitch),
        };
        interact::choose(&who, &list, self.holding, &self.world)
    }

    /// What the use key works on now, as the world outlines it: the supply crate a hold
    /// would open, or else what a tap would take (as `update_actions` decides: the bomb
    /// and a site or a knocked-down squadmate come first, and are not outlined).
    pub fn use_target(&self) -> Option<(Kind, u16)> {
        if let Some(h) = self.hold_target {
            return (h.kind == Kind::SupplyDrop).then_some((h.kind, h.id));
        }
        let (id, pick) = self.pickup_target.filter(|_| !self.near_objective())?;
        Some((kind_of(pick), id))
    }

    /// Whether taking `pick` would replace a gun in hand (a gun, and no free hand: the
    /// battle royale's empty slots, elsewhere a gun with no rounds left) and so wants the
    /// key held (`swap_hold`; not with `Settings::instant_swap`).
    pub fn swap_needed(&self, pick: Pick) -> bool {
        if !matches!(pick, Pick::Weapon(_)) || self.swap_hold <= 0.0 {
            return false;
        }
        let free = match &self.br {
            Some(b) => b.empty & 0b11 != 0,
            None => self.weapons.iter().any(|w| w.1 == 0 && w.2 == 0),
        };
        !free
    }

    /// Everything around that the use key could work on, and what the hint calls it:
    /// guns we do not carry, supplies, death boxes, cars with a free seat, doors.
    fn usable_things(&self) -> Vec<(Interactable, Pick)> {
        // (the battle royale's empty slots hold a placeholder pistol)
        let empty = self.br.as_ref().map_or(0, |b| b.empty);
        let at = |kind: Kind, id: u16, pos: &[f32; 3]| Interactable {
            kind,
            id,
            pos: Vec3::from_array(*pos),
        };
        let taking = self
            .taking
            .filter(|(_, until)| self.now < *until)
            .map(|(id, _)| id);
        let mut out: Vec<(Interactable, Pick)> = self
            .ents
            .iter()
            .filter(|e| Some(e.id()) != taking)
            .filter_map(|e| match e {
                EntSnap::Weapon {
                    id, weapon, pos, ..
                } => {
                    let have = self
                        .weapons
                        .iter()
                        .enumerate()
                        .any(|(k, w)| w.0 == *weapon && empty & (1 << k) == 0);
                    (!have).then(|| (at(Kind::Weapon, *id, pos), Pick::Weapon(*weapon)))
                }
                EntSnap::Loot {
                    id,
                    kind,
                    amount,
                    pos,
                } => Some((at(Kind::Loot, *id, pos), Pick::Loot(*kind, *amount))),
                EntSnap::DeathBox { id, pos } => {
                    Some((at(Kind::DeathBox, *id, pos), Pick::DeathBox))
                }
                EntSnap::Car {
                    id,
                    kind,
                    pos,
                    yaw,
                    seats,
                    ..
                } if seats.contains(&255) => {
                    // (the seat the server will give us: the free one nearest to us)
                    let state = toon_shared::cars::CarState {
                        pos: Vec3::from_array(*pos),
                        yaw: *yaw,
                        ..Default::default()
                    };
                    let free = std::array::from_fn(|k| seats[k] == 255);
                    let seat = state.seat_for(*kind, free, self.body.pos).unwrap_or(0) as u8;
                    Some((
                        at(Kind::Seat { change: false }, *id, pos),
                        Pick::Car(*kind, seat),
                    ))
                }
                _ => None,
            })
            .collect();
        // (a door twice when open: its panel and its doorway, the better one counts)
        for (k, d) in self.world.doors.iter().enumerate() {
            let open = self.world.door_open[k];
            let points = self.world.door_points(k).unwrap_or([d.centre(); 2]);
            for pos in &points[..if open { 2 } else { 1 }] {
                out.push((
                    Interactable {
                        kind: Kind::Door { open },
                        id: k as u16,
                        pos: *pos,
                    },
                    Pick::Door(open),
                ));
            }
        }
        out
    }

    /// Standing where F plants, defuses or picks up the bomb.
    pub fn near_objective(&self) -> bool {
        if self.mode != Mode::Sab {
            return false;
        }
        let me = self.body.pos;
        let flat = |p: Vec3| vec2(p.x - me.x, p.z - me.z).length();
        let bomb = self
            .bomb
            .as_ref()
            .map(|b| flat(Vec3::from_array(b.pos)) < reach::BOMB_NEAR);
        bomb.unwrap_or(false)
            || self
                .map
                .sites
                .iter()
                .any(|s| flat(*s) < reach::SITE_REACH + reach::SITE_NEAR_MARGIN)
    }
}

/// The kind of thing a hint is about.
pub fn kind_of(p: Pick) -> Kind {
    match p {
        Pick::Weapon(_) => Kind::Weapon,
        Pick::Loot(..) => Kind::Loot,
        Pick::DeathBox => Kind::DeathBox,
        Pick::Car(..) => Kind::Seat { change: false },
        Pick::Door(open) => Kind::Door { open },
    }
}

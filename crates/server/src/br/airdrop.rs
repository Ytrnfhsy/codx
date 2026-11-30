//! Supply drops: launching, landing and filling them.

use super::*;

impl Game {
    /// Supply crates: a new one now and then, falling ones come down, landed ones wait to
    /// be opened.
    pub(super) fn br_airdrops(&mut self, dt: f32) {
        let time = self.time;
        if time >= self.br.next_drop {
            self.br.next_drop = time + DROP_EVERY;
            if self.br.launched < DROPS {
                self.br_launch_drop();
            }
        }
        let mut landed = Vec::new();
        for (i, d) in self.br.drops.iter_mut().enumerate() {
            if !d.landed {
                d.pos.y -= DROP_SINK * dt;
                if d.pos.y <= d.ground {
                    d.pos.y = d.ground;
                    d.landed = true;
                    landed.push(i);
                }
            }
        }
        for i in landed {
            self.br_fill_drop(i);
        }
        self.br_open_drops();
    }

    /// Landed crates stay shut (their smoke rising) until someone holds the key on one for
    /// `SUPPLY_DROP_HOLD` seconds; then it is a box everyone may search.
    fn br_open_drops(&mut self) {
        use toon_shared::interact::{Kind, SUPPLY_DROP_HOLD};
        let time = self.time;
        let ids: Vec<u8> = self.players.iter().flatten().map(|p| p.id).collect();
        let mut i = 0;
        while i < self.br.drops.len() {
            let d = &self.br.drops[i];
            if !d.landed {
                i += 1;
                continue;
            }
            let (drop_id, at) = (d.id, d.pos);
            // (bots do not open crates yet: they learn to in a later step)
            let holder = ids
                .iter()
                .copied()
                .find(|&p| self.holding(p, Kind::SupplyDrop, drop_id, at, 0.0));
            let Some(who) = holder else {
                self.br.drops[i].opening = None;
                i += 1;
                continue;
            };
            let start = match self.br.drops[i].opening {
                Some((w, s)) if w == who => s,
                _ => {
                    self.br.drops[i].opening = Some((who, time));
                    time
                }
            };
            let k = ((time - start) as f32 / SUPPLY_DROP_HOLD).min(1.0);
            if let Some(p) = self.pm(who) {
                p.progress = k;
            }
            if k < 1.0 {
                i += 1;
                continue;
            }
            // open: what was inside becomes a box
            let d = self.br.drops.remove(i);
            let id = self.new_ent_id();
            if let Some(p) = self.pm(who) {
                p.hold = None;
                p.progress = 0.0;
                p.open_box = Some(id);
            }
            self.br.boxes.push(crate::boxes::DeathBox {
                id,
                owner: u8::MAX,
                name: t("Скидання припасів", "Supply drop").into(),
                pos: d.pos,
                items: d.items,
                guns: d.guns,
                born: time,
            });
        }
    }

    /// (Testing, `drop here`) a crate that comes down a few metres above `at` (on the
    /// ground below it) and lands in a second or two. Its id.
    pub fn br_drop_at(&mut self, at: Vec3) -> u16 {
        let ground = self
            .world
            .floor_below(at + vec3(0.0, 2.0, 0.0), 30.0)
            .or_else(|| self.world.ground(at.x, at.z))
            .unwrap_or(at.y);
        let id = self.new_ent_id();
        self.br.drops.push(AirDrop {
            id,
            pos: vec3(at.x, ground + 8.0, at.z),
            ground,
            landed: false,
            items: Vec::new(),
            guns: Vec::new(),
            opening: None,
        });
        id
    }

    /// Where the next crate comes down: dry, walkable ground inside the next circle.
    fn br_launch_drop(&mut self) {
        let z = self.br.zone;
        let mut spot = None;
        for _ in 0..40 {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let r = self.rng.range(0.0, z.to_r.max(30.0) * 0.7);
            let q = z.to_c + vec2(a.cos(), a.sin()) * r;
            let Some(n) = self.nav.snap(vec3(q.x, 400.0, q.y)) else {
                continue;
            };
            let dry = self
                .world
                .terrain
                .as_ref()
                .is_none_or(|t| t.height(n.x, n.z) > t.water + 0.5);
            // in the open (not on a roof or inside a house)
            let open = self
                .world
                .ground(n.x, n.z)
                .is_none_or(|g| (n.y - g).abs() < 0.5);
            if dry && open {
                spot = Some(n);
                break;
            }
        }
        let Some(at) = spot else { return };
        let id = self.new_ent_id();
        self.br.drops.push(AirDrop {
            id,
            pos: vec3(at.x, at.y + 170.0, at.z),
            ground: at.y,
            landed: false,
            items: Vec::new(),
            guns: Vec::new(),
            opening: None,
        });
        self.br.launched += 1;
        self.center_all(
            || {
                t(
                    "Скидання припасів! Позначено на карті",
                    "Supply drop! Marked on the map",
                )
                .into()
            },
            3.0,
        );
    }

    /// A crate has landed: the rare gear is packed inside (`br_open_drops` opens it).
    fn br_fill_drop(&mut self, i: usize) {
        let mut items: Vec<(LootKind, u16)> = vec![
            (LootKind::Sight(4), 1),
            (LootKind::Medkit, 3),
            (LootKind::Mod(MOD_SUPPRESSOR), 1),
        ];
        let gear = [
            LootKind::Armor(3),
            LootKind::Helmet(3),
            LootKind::Backpack(3),
        ];
        let skip = self.rng.below(3);
        for (k, g) in gear.into_iter().enumerate() {
            if k != skip {
                items.push((
                    g,
                    if matches!(g, LootKind::Backpack(_)) {
                        1
                    } else {
                        100
                    },
                ));
            }
        }
        // (the rare and heavy ones: the anti-materiel rifles only come from the sky)
        let guns = [
            WeaponId::Barrett,
            WeaponId::Alligator,
            WeaponId::Negev,
            WeaponId::Rpg7,
            WeaponId::Awm,
        ];
        let gun = guns[self.rng.below(guns.len())];
        let ammo = AmmoType::of(gun);
        items.push((LootKind::Ammo(ammo), ammo.box_size() * 3));
        let mag = self.tuning.weapon(gun).mag;
        let d = &mut self.br.drops[i];
        d.items = items;
        d.guns = vec![WState {
            id: gun,
            mag,
            reserve: 0,
        }];
    }

    pub fn br_drop_snaps(&self) -> impl Iterator<Item = EntSnap> + '_ {
        self.br.drops.iter().map(|d| EntSnap::AirDrop {
            id: d.id,
            pos: d.pos.to_array(),
            landed: d.landed,
        })
    }
}

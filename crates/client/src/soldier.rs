//! Third-person soldiers: an animated character (see `character.rs`) with the aim, the
//! stance and a gun held in both hands on top of the walk/run cycle.

use crate::character::{clip, rig, zombie, Body, Detail, Light, Moment, Rig, Xf, SCALE};
use crate::mesh::{trs, ToonMesh};
use crate::models::{add_gun_ex, fore_grip, gun_mag, muzzle, team_ink};
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};
use toon_shared::physics::Stance;
use toon_shared::weapons::WeaponId;
use toon_shared::Team;

/// Hips go down this much when crouching (metres).
pub const CROUCH_DROP: f32 = 0.2;
/// The same for bodies of their own: their legs are shorter.
const OWN_CROUCH_DROP: f32 = 0.15;
/// How high a soldier lying down is over the ground (m).
const PRONE_LIFT: f32 = 0.16;
/// Gait cycles per walk-phase cycle (the phase turns 2.2 rad per metre). The chibi legs
/// are short, so matching their stride exactly would play the clips several times too
/// fast; the feet slide a little instead and the steps stay calm.
const GAIT_CYCLES: f32 = 0.75;
/// How much of the clips' up-and-down body bob is kept.
const BOB: f32 = 0.5;
/// How much of the stride's shoulder sway the gun ignores (the arms absorb it).
const STEADY: f32 = 0.75;
/// Silhouette width up close (metres).
pub const OUTLINE: f32 = 0.022;

/// Silhouette width for a soldier `dist` metres away: it widens with distance so the
/// team colour stays readable far away.
pub fn outline_at(dist: f32) -> f32 {
    (OUTLINE + dist * 0.0011).min(0.07)
}

const TONES: [[u8; 3]; 6] = [
    [255, 214, 178],
    [246, 196, 150],
    [222, 168, 120],
    [192, 138, 96],
    [150, 102, 70],
    [112, 76, 54],
];

pub struct SoldierPose {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub stance: Stance,
    pub team: Team,
    pub weapon: WeaponId,
    /// Picks the model and skin tone (the player id).
    pub look: u8,
    /// Clock for the idle breathing (seconds).
    pub time: f32,
    /// Walk cycle phase (radians).
    pub phase: f32,
    /// 0..1 amount of walking.
    pub walk: f32,
    /// 0..1 how far into the sprint pose (gun lowered across the body).
    pub sprint: f32,
    pub has_bomb: bool,
    /// Third-person melee swing 0..1.
    pub melee: f32,
    /// Seconds into a reload (None = not reloading).
    pub reload: Option<f32>,
    /// Team silhouette width (metres).
    pub outline: f32,
    /// Leaning with the car they sit in: a turn in the world about their feet.
    pub tilt: Quat,
    /// The weapon put away: no gun, the arms hang and swing with the walk.
    pub bare: bool,
    pub detail: Detail,
    /// Just hit: how far through the flinch, 0..1 (0: not).
    pub flinch: f32,
    /// A character outlined in their side's colour (a siege's squad among its enemies).
    pub sided: bool,
}

thread_local! {
    /// Battle royale character of every player id (0: team uniform), from the snapshots.
    static SKIN_OF: std::cell::RefCell<[u8; 256]> = const { std::cell::RefCell::new([0; 256]) };
}

/// (`--dress`) the character everybody with a body of their own is shown as.
pub static DRESS: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();

/// Remembers which character player `id` is (`toon_shared::skins`).
pub fn set_skin(id: u8, skin: u8) {
    let dress = DRESS.get().copied().flatten();
    let skin = dress
        .filter(|_| toon_shared::skins::own_body(skin))
        .unwrap_or(skin);
    SKIN_OF.with(|s| s.borrow_mut()[id as usize] = skin);
}

pub fn skin_of(id: u8) -> u8 {
    SKIN_OF.with(|s| s.borrow()[id as usize])
}

/// A siege's zombie: claws, no gun.
pub fn is_zombie(id: u8) -> bool {
    skin_of(id) == toon_shared::skins::ZOMBIE
}

/// Whether player `id` has a skeleton and a model of their own.
pub fn own_body(id: u8) -> bool {
    toon_shared::skins::own_body(skin_of(id))
}

/// That skeleton and model.
fn body_of(id: u8) -> Option<&'static Body> {
    own(skin_of(id))
}

/// The same of a character.
fn own(skin: u8) -> Option<&'static Body> {
    toon_shared::skins::own_body(skin).then(|| crate::character::body(skin))
}

/// Which hitboxes player `id` has.
pub fn build_of(id: u8) -> toon_shared::ray::Build {
    toon_shared::ray::Build::of(skin_of(id))
}

/// Model index of a skin's character (None for the uniform or if the pack lacks it).
pub fn skin_model(skin: u8) -> Option<usize> {
    let name = toon_shared::skins::model(skin)?;
    let r = rig();
    (0..r.models.len()).find(|&i| r.models[i].name == name)
}

/// Model index for a team and look (the player id): each team has its own uniforms,
/// unless the player wears a battle royale character.
pub fn model_for(team: Team, look: u8) -> usize {
    if let Some(m) = skin_model(skin_of(look)) {
        return m;
    }
    let r = rig();
    let prefix = match team {
        Team::Axis => "Soldier_",
        _ => "BlueSoldier_",
    };
    let list: Vec<usize> = (0..r.models.len())
        .filter(|&i| r.models[i].name.starts_with(prefix))
        .collect();
    if list.is_empty() {
        return 0;
    }
    list[look as usize % list.len()]
}

/// Colours of every material of a model.
pub fn colors(model: usize, look: u8) -> Vec<[u8; 3]> {
    let md = &rig().models[model];
    md.mats
        .iter()
        .map(|(name, c)| match name.as_str() {
            // the pack leaves human skin black for us to tint (a goblin is green already)
            "Skin" if (c[0] as u32 + c[1] as u32 + c[2] as u32) < 120 => {
                TONES[(look as usize / 2) % TONES.len()]
            }
            // the pack's eyes are white on dark skin; ours are dark on light skin
            "Face" => [44, 36, 46],
            // the pack is quite dark; lift it to the game's bright cartoon palette
            _ => {
                let lift = |v: u8| (v as f32 * 1.35 + 34.0).min(255.0) as u8;
                [lift(c[0]), lift(c[1]), lift(c[2])]
            }
        })
        .collect()
}

/// Sleeve and hand colours of a soldier (first-person arms).
pub fn arm_colors(team: Team, look: u8) -> ([u8; 3], [u8; 3]) {
    let skin = skin_of(look);
    if toon_shared::skins::own_body(skin) {
        return crate::character::body(skin).looks.arms;
    }
    let model = model_for(team, look);
    let md = &rig().models[model];
    let c = colors(model, look);
    // the uniform's sleeve, or a character's clothes
    let sleeve = ["Main", "Clothes", "Armor", "Shirt", "Pants"]
        .iter()
        .find_map(|n| md.mat(n))
        .map(|i| c[i])
        .unwrap_or([120, 120, 120]);
    let hand = md
        .mat("Skin")
        .map(|i| c[i])
        .unwrap_or(TONES[(look as usize / 2) % TONES.len()]);
    (sleeve, hand)
}

/// Turns a bone around the model's X axis (positive leans forward) and refreshes `g`.
fn bend(r: &Rig, local: &mut [Xf], g: &mut Vec<Xf>, bone: usize, angle: f32) {
    if angle != 0.0 {
        r.turn(local, g, bone, Quat::from_rotation_x(angle));
        *g = r.globals(local);
    }
}

/// Distance between two bones in the bind pose (model units).
fn bind_dist(r: &Rig, a: usize, b: usize) -> f32 {
    let p = |i: usize| r.bones[i].inv_bind.inverse().w_axis.truncate();
    p(a).distance(p(b))
}

/// How long a blow shows (s): a zombie's is its whole `Attack` clip.
pub fn melee_time(id: u8) -> f64 {
    if is_zombie(id) {
        // (as fast as makes its arms come down when the server's blow lands)
        let z = zombie();
        (z.rig.clips[z.attack].dur * toon_shared::arcade::CLAW_STRIKE / ARMS_DOWN) as f64
    } else {
        0.4
    }
}

/// A flinch lasts this long (s).
pub const FLINCH: f64 = 0.3;

/// When a zombie's arms have come down in its clip `Attack` (s).
const ARMS_DOWN: f32 = 0.48;

/// A swinging zombie leans back, and then forward, only this much of its clip `Attack`: its
/// head has to stay in its hitbox, which does not lean.
const LEAN: f32 = 0.3;
const SPINE: [&str; 4] = ["Abdomen", "Torso", "Neck", "Head"];

/// How far a player's legs turn with every metre (radians of `SoldierPose::phase`), at
/// `walk` of walking speed. A zombie's feet stay where they are put down.
pub fn phase_per_metre(id: u8, walk: f32) -> f32 {
    body_of(id).map_or(2.2, |b| TAU / b.stride(walk))
}

/// What somebody does with nobody to claw or shoot at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A zombie looks about and scratches itself, the rogue tosses a coin.
    Special,
    /// The cyber's drone flies about.
    Emote,
    /// The siege is theirs, or the match.
    Victory,
}

impl Act {
    fn clip(self, b: &Body) -> usize {
        match self {
            Act::Special => b.special,
            Act::Emote => b.emote,
            Act::Victory => b.victory,
        }
    }
    /// How long it takes this character (s).
    pub fn time(self, skin: u8) -> f32 {
        let b = crate::character::body(skin);
        b.rig.clips[self.clip(b)].dur
    }

    /// What character `skin` does in the lobby after `t` seconds there: every 20 s, if it
    /// has a thing to play with, `Special`, or `Emote` in turn if that is where it plays.
    pub fn in_lobby(skin: u8, t: f32) -> Option<(Act, f32)> {
        const EVERY: f32 = 20.0;
        let b = own(skin).filter(|b| b.shows(None))?;
        let round = (t / EVERY).floor();
        let emotes = b.shows(Some(b.emote)) && round.rem_euclid(2.0) == 0.0;
        let a = if emotes { Act::Emote } else { Act::Special };
        let since = t - round * EVERY - 8.0;
        (0.0..a.time(skin)).contains(&since).then_some((a, since))
    }

    /// Whether `skin`'s own spark goes off in the lobby between these two times.
    pub fn crackles(skin: u8, from: f32, to: f32) -> bool {
        let (Some(b), Some((a, t))) = (own(skin), Act::in_lobby(skin, to)) else {
            return false;
        };
        from < to && b.sparks(a.clip(b), t - (to - from), t)
    }

    /// The same as the clip of `b` and how far into it we are (over and over).
    fn moment(self, b: &Body, t: f32) -> (usize, f32) {
        let c = self.clip(b);
        (c, t.max(0.0) % b.rig.clips[c].dur)
    }

    /// What the best of the match does on the stand: cheers, and holds the gun in between.
    pub fn on_stand(skin: u8, t: f32) -> Option<(Act, f32)> {
        own(skin)?;
        let a = Act::Victory;
        let since = t.rem_euclid(a.time(skin) + 3.0);
        (since < a.time(skin)).then_some((a, since))
    }
}

/// The colour of what `skin` stands on, with the light of its spark on it.
pub fn shone_on(c: [u8; 3], skin: u8, act: Option<(Act, f32)>) -> [u8; 3] {
    let glow = |b: &Body| b.glow(act.map(|(a, t)| a.moment(b, t)));
    let k = own(skin).map_or(0.0, glow) * 0.35;
    std::array::from_fn(|i| {
        let (c, s) = (c[i] as f32, crate::mesh::SPARK[i] as f32);
        (c + (s - c) * k) as u8
    })
}

/// Moves `local` towards the pose `to`.
fn mix(local: &mut [Xf], to: &[Xf], k: f32) {
    for (a, b) in local.iter_mut().zip(to) {
        a.t = a.t.lerp(b.t, k);
        a.r = a.r.slerp(b.r, k);
    }
}

/// The pose of `act` after `t` seconds of it (over and over), eased in and out.
fn perform(b: &Body, local: &mut [Xf], act: Act, t: f32) {
    let (c, t) = act.moment(b, t);
    let dur = b.rig.clips[c].dur;
    let k = (t.min(dur - t) / 0.25).min(1.0);
    mix(local, &b.rig.sample(c, t, false), k);
}

/// A zombie: its own skeleton and clips, no gun. `act`: what it does, and for how long
/// already (over and over). Returns where its hands are.
pub fn add_zombie(m: &mut ToonMesh, p: &SoldierPose, act: Option<(Act, f32)>) -> Vec3 {
    let z = zombie();
    let r = &z.rig;
    let ids = &r.ids;
    let mut local = r.sample(z.idle, p.time + p.look as f32 * 0.37, true);
    let walk = p.walk.clamp(0.0, 1.4);
    if walk > 0.01 {
        let round = (p.phase / TAU + p.look as f32 * 0.31).fract();
        mix(&mut local, &z.stepping(walk, round), (walk * 8.0).min(1.0));
    }
    if let Some((a, t)) = act {
        perform(z, &mut local, a, t);
    }
    if p.melee > 0.0 {
        // (the legs walk on)
        let hit = r.sample(z.attack, p.melee * r.clips[z.attack].dur, false);
        let k = (p.melee * 8.0).min((1.0 - p.melee) * 5.0).clamp(0.0, 1.0);
        for (b, bone) in r.bones.iter().enumerate() {
            let below = ["Bone", "Body", "Hips"].contains(&bone.name.as_str());
            if !(below || bone.name.contains("Leg") || bone.name.contains("Foot")) {
                let k = if SPINE.contains(&bone.name.as_str()) {
                    k * LEAN
                } else {
                    k
                };
                local[b].r = local[b].r.slerp(hit[b].r, k);
            }
        }
    }
    flinch(z, &mut local, p.flinch);
    let mut g = r.globals(&local);
    bend(r, &mut local, &mut g, ids.neck, -p.pitch * 0.4);
    let world = zombie_place(p.pos, p.tilt, p.yaw);
    let ink = crate::mesh::OUTLINE;
    let at = act.map(|(a, t)| a.moment(z, t));
    draw_body(m, z, &g, world, p.outline, p.detail, ink, at);
    world.transform_point3((g[ids.fist[0]].t + g[ids.fist[1]].t) * 0.5)
}

/// Its clip `Hit`, `k` (0..1) through, on top of whatever it is doing.
fn flinch(z: &Body, local: &mut [Xf], k: f32) {
    if k > 0.0 {
        let from = z.rig.sample(z.hit, 0.0, false);
        let to = z.rig.sample(z.hit, k * z.rig.clips[z.hit].dur, false);
        for b in 0..local.len() {
            local[b].r = (local[b].r * from[b].r.inverse() * to[b].r).normalize();
        }
    }
}

fn zombie_place(pos: Vec3, tilt: Quat, yaw: f32) -> Mat4 {
    Mat4::from_translation(pos)
        * Mat4::from_quat(tilt)
        * trs(Vec3::ZERO, yaw, 0.0, 0.0)
        * Mat4::from_rotation_y(PI)
        * Mat4::from_scale(Vec3::splat(SCALE))
}

/// Somebody with a body of their own who died `age` seconds ago and falls as their clip
/// has it (`falls`).
pub fn add_fallen(m: &mut ToonMesh, look: u8, pos: Vec3, yaw: f32, age: f32) {
    let z = crate::character::body(skin_of(look));
    let g = z.rig.globals(&z.rig.sample(z.death, age, false));
    draw_body(
        m,
        z,
        &g,
        zombie_place(pos, Quat::IDENTITY, yaw),
        OUTLINE,
        Detail::Near,
        crate::mesh::OUTLINE,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_body(
    m: &mut ToonMesh,
    z: &Body,
    g: &[Xf],
    world: Mat4,
    outline: f32,
    detail: Detail,
    ink: [u8; 3],
    at: Moment,
) {
    let prev = m.ink.replace(ink);
    let spark = z.rig.light.filter(|_| z.glow(at) > 0.0);
    m.glow = spark.map(|b| (world.transform_point3(g[b].t), z.glow(at)));
    let light = if detail == Detail::Fine {
        Light::Soft
    } else {
        Light::Bold
    };
    z.rig
        .draw(m, z.model(detail), g, world, &[], outline, light, true, at);
    for extra in z.extras(at) {
        z.rig
            .draw(m, extra, g, world, &[], outline, light, true, at);
    }
    m.glow = None;
    m.ink = prev;
}

/// Zombies far away, built only now and then and moved along in between: at that distance
/// nobody sees that their legs move `RATE` times a second and not with every frame.
#[derive(Default)]
pub struct Crowd(std::collections::HashMap<u8, Stale>);

struct Stale {
    tick: i64,
    pos: Vec3,
    yaw: f32,
    detail: Detail,
    hands: Vec3,
    mesh: ToonMesh,
}

impl Crowd {
    const RATE: f64 = 15.0;

    /// As `add_soldier`, for a character with a body of its own, further off.
    pub fn add(&mut self, m: &mut ToonMesh, p: &SoldierPose, now: f64) -> Vec3 {
        // (each in its own turn, not all in one frame)
        let tick = (now * Self::RATE + p.look as f64 * 0.37).floor() as i64;
        let s = self.0.entry(p.look).or_insert_with(|| Stale {
            tick: i64::MIN,
            pos: p.pos,
            yaw: p.yaw,
            detail: p.detail,
            hands: p.pos,
            mesh: ToonMesh::new(),
        });
        let turned = (p.yaw - s.yaw + PI).rem_euclid(TAU) - PI;
        if s.tick != tick || turned.abs() > 0.3 || s.detail != p.detail {
            s.mesh.clear();
            s.hands = add_soldier(&mut s.mesh, p);
            (s.tick, s.pos, s.yaw, s.detail) = (tick, p.pos, p.yaw, p.detail);
        }
        m.add_moved(&s.mesh, p.pos - s.pos);
        s.hands + p.pos - s.pos
    }
}

/// Which way somebody with a body of their own falls when they die: 1 = on their face, -1 =
/// on their back.
pub fn falls(id: u8) -> Option<f32> {
    body_of(id).map(|b| b.falls)
}

/// Builds a soldier. Returns the world-space muzzle position.
pub fn add_soldier(m: &mut ToonMesh, p: &SoldierPose) -> Vec3 {
    add_acting(m, p, None)
}

/// As `add_soldier`. `act`: what a character with a body of their own does instead of
/// holding the gun, which is put away meanwhile, and for how long already.
pub fn add_acting(m: &mut ToonMesh, p: &SoldierPose, act: Option<(Act, f32)>) -> Vec3 {
    if is_zombie(p.look) {
        return add_zombie(m, p, act);
    }
    let body = body_of(p.look);
    let own = body.is_some();
    let r = body.map_or_else(rig, |b| &b.rig);
    let ids = &r.ids;

    // walk/run cycle over the idle breathing
    let idle_clip = body.map_or(clip::IDLE, |b| b.idle);
    let mut local = r.sample(idle_clip, p.time + p.look as f32 * 0.37, true);
    if own {
        // (somebody aiming does not sway like one with nothing to do: that would take a big
        // head out of its hitbox)
        for (b, bone) in r.bones.iter().enumerate() {
            if SPINE.contains(&bone.name.as_str()) {
                local[b].r = r.clips[idle_clip].keys[b].r.slerp(local[b].r, 0.3);
            }
        }
    }
    let idle = local.clone();
    let walk = p.walk.clamp(0.0, 1.0);
    let idle_body = local[ids.body].t;
    let moving = walk > 0.01 && p.stance != Stance::Prone;
    if let Some(b) = body.filter(|_| moving) {
        let round = (p.phase / TAU + p.look as f32 * 0.31).fract();
        let step = b.stepping(p.walk.min(1.4), round);
        let k = (walk * 8.0).min(1.0);
        for (a, b) in local.iter_mut().zip(&step) {
            a.t = a.t.lerp(b.t, k);
            a.r = a.r.slerp(b.r, k);
        }
    } else if moving {
        // one gait clock for both clips, so walking blends smoothly into running
        let gait = (p.phase / TAU * GAIT_CYCLES).fract();
        let walk_pose = r.sample(clip::WALK, gait * r.clips[clip::WALK].dur, true);
        let run_pose = r.sample(clip::RUN, gait * r.clips[clip::RUN].dur, true);
        let run = if p.stance == Stance::Crouch {
            0.0
        } else {
            let k = ((p.walk - 0.5) / 0.4).clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        };
        for ((a, w), rn) in local.iter_mut().zip(&walk_pose).zip(&run_pose) {
            let t = w.t.lerp(rn.t, run);
            let q = w.r.slerp(rn.r, run);
            a.t = a.t.lerp(t, walk);
            a.r = a.r.slerp(q, walk);
        }
    }
    // soften the bob: a jumpy body makes the whole soldier look jittery
    let bob = local[ids.body].t.y - idle_body.y;
    local[ids.body].t.y = idle_body.y + bob * BOB;
    // how far the stride moves the shoulders away from standing still
    let mid = |g: &[Xf]| (g[ids.upper_arm[0]].t + g[ids.upper_arm[1]].t) * 0.5;
    let standing = r.globals(&local);
    let sway = mid(&standing) - mid(&r.globals(&idle));
    if let Some(b) = body {
        flinch(b, &mut local, p.flinch);
    }

    let mut root = Mat4::from_translation(p.pos)
        * Mat4::from_quat(p.tilt)
        * Mat4::from_translation(-p.pos)
        * trs(p.pos, p.yaw, 0.0, 0.0);
    let mut lean = 0.0;
    let (over_ground, prone_look) = body.map_or((PRONE_LIFT, 0.0), |b| b.looks.prone);
    match p.stance {
        Stance::Crouch => {
            local[ids.body].t.y -= if own { OWN_CROUCH_DROP } else { CROUCH_DROP } / SCALE;
            lean = 0.35;
        }
        Stance::Prone => {
            root = root
                * Mat4::from_translation(vec3(0.0, over_ground, 0.75))
                * Mat4::from_rotation_x(-1.5);
        }
        Stance::Stand => {}
    }
    let world = root * Mat4::from_rotation_y(PI) * Mat4::from_scale(Vec3::splat(SCALE));
    let to_model = world.inverse();
    let mut g = r.globals(&local);

    // knees bend so the feet stay on the ground
    if p.stance == Stance::Crouch {
        for s in 0..2 {
            let side = if s == 0 { 1.0 } else { -1.0 };
            let len = bind_dist(r, ids.lower_leg[s], ids.foot[s]);
            let foot = standing[ids.foot[s]];
            r.reach(
                &mut local,
                &mut g,
                ids.upper_leg[s],
                ids.lower_leg[s],
                len,
                foot.t,
                vec3(side * 0.3, 0.0, 1.0),
            );
            if own {
                // (its feet hang on the shins and turned with them)
                let turned = Xf {
                    t: g[ids.foot[s]].t,
                    r: foot.r,
                };
                r.set_global(&mut local, &mut g, ids.foot[s], turned);
            }
        }
    }

    // aim: the spine and head follow the pitch
    let aim_pitch = p.pitch + (-0.7 - p.pitch) * p.sprint;
    let (reload_k, mag_drop) = match p.reload {
        Some(t) => {
            let k = (t / 0.25).min(1.0);
            let cyc = (t * 2.6).sin().abs();
            (k, cyc * 0.22)
        }
        None => (0.0, 0.0),
    };
    let aim_pitch = aim_pitch * (1.0 - reload_k) - 0.35 * reload_k;
    // lying down the body is already flat: the chest lifts to look ahead
    let prone_lift = if p.stance == Stance::Prone {
        -0.45
    } else {
        0.0
    };
    let prone_look = if p.stance == Stance::Prone {
        prone_look
    } else {
        0.0
    };
    bend(
        r,
        &mut local,
        &mut g,
        ids.abdomen,
        lean * 0.6 - p.pitch * 0.25 + prone_lift * 0.5,
    );
    bend(
        r,
        &mut local,
        &mut g,
        ids.torso,
        lean * 0.4 - p.pitch * 0.25 + prone_lift * 0.5,
    );
    bend(
        r,
        &mut local,
        &mut g,
        ids.neck,
        -lean * 0.6 - p.pitch * 0.2 - prone_lift * 0.4 - prone_look,
    );

    // gun at the shoulders, pitched with the aim
    // the gun stays steady while the body bobs under it; the arms take up the difference
    let shoulders_model = mid(&g) - sway * STEADY;
    let shoulders = world.transform_point3(shoulders_model);
    let melee_push = (p.melee * PI).sin() * 0.35;
    let gun_base = trs(shoulders, p.yaw, aim_pitch, 0.0)
        * Mat4::from_translation(vec3(0.12, -0.13, -0.2 - melee_push))
        * Mat4::from_rotation_y(0.7 * p.sprint)
        * Mat4::from_rotation_z(0.5 * reload_k)
        * Mat4::from_scale(Vec3::splat(1.2));
    let mag_off = vec3(0.0, -mag_drop, 0.0);
    let act = act.filter(|_| own);
    if !p.bare && act.is_none() {
        add_gun_ex(m, &gun_base, p.weapon, 0.02, mag_off);
    }

    // hands on the grips
    let right_hand = gun_base.transform_point3(vec3(0.0, -0.03, 0.02));
    let left_hand = if reload_k > 0.0 {
        let mag = gun_mag(p.weapon)
            .map(|g| g.0)
            .unwrap_or(vec3(0.0, 0.0, -0.3));
        gun_base
            .transform_point3(mag + mag_off + vec3(0.0, -0.06, 0.0))
            .lerp(
                gun_base.transform_point3(fore_grip(p.weapon)),
                1.0 - reload_k,
            )
    } else {
        gun_base.transform_point3(fore_grip(p.weapon))
    };
    // (empty hands: the arms keep the walk's swing)
    let hands: &[(usize, Vec3)] = if p.bare {
        &[]
    } else {
        &[(1usize, right_hand), (0, left_hand)]
    };
    for &(s, hand) in hands {
        let side = if s == 0 { 1.0 } else { -1.0 };
        let len = local[ids.fist[s]].t.length();
        let sh = g[ids.upper_arm[s]].t;
        let target = to_model.transform_point3(hand);
        // the wrist stops short of the grip so the fist wraps around it
        let target = target - (target - sh).normalize_or_zero() * 0.12;
        r.reach(
            &mut local,
            &mut g,
            ids.upper_arm[s],
            ids.lower_arm[s],
            len,
            target,
            vec3(side * 0.7, -1.0, -0.3),
        );
    }

    // (from the gun's place to the clip's and back, not in one jump)
    if let (Some(b), Some((a, t))) = (body, act) {
        perform(b, &mut local, a, t);
        g = r.globals(&local);
    }

    // characters have no side: a plain dark outline
    let ink = if skin_of(p.look) > 0 && !p.sided {
        crate::mesh::OUTLINE
    } else {
        team_ink(p.team)
    };
    let prev_ink = m.ink.replace(ink);
    if let Some(b) = body {
        let at = act.map(|(a, t)| a.moment(b, t));
        draw_body(m, b, &g, world, p.outline, p.detail, ink, at);
    } else {
        let model = model_for(p.team, p.look);
        let light = if p.detail == Detail::Fine {
            Light::Soft
        } else {
            Light::Bands
        };
        let c = colors(model, p.look);
        r.draw(m, model, &g, world, &c, p.outline, light, false, None);
    }
    if p.has_bomb {
        let back = world * g[ids.torso].mat();
        m.rounded(
            &(back
                * Mat4::from_translation(vec3(0.0, 0.25, -0.42))
                * Mat4::from_scale(Vec3::splat(1.0 / SCALE))),
            vec3(0.18, 0.18, 0.08),
            0.05,
            [220, 50, 40],
            p.outline,
            3,
        );
    }
    m.ink = prev_ink;
    gun_base.transform_point3(muzzle(p.weapon))
}

/// Ragdoll joints in world space.
pub struct RagdollJoints {
    pub head: Vec3,
    pub chest: Vec3,
    pub pelvis: Vec3,
    /// [left, right]
    pub shoulder: [Vec3; 2],
    pub knee: [Vec3; 2],
    pub foot: [Vec3; 2],
    pub hand: [Vec3; 2],
}

/// Draws a limp soldier following ragdoll joints.
pub fn add_ragdoll(m: &mut ToonMesh, team: Team, look: u8, j: &RagdollJoints) {
    let body = body_of(look);
    let r = body.map_or_else(rig, |b| &b.rig);
    let ids = &r.ids;
    // body frame: up along the spine, right across the shoulders; the model faces +Z
    let up = (j.chest - j.pelvis).normalize_or(Vec3::Y);
    let right = (j.shoulder[1] - j.shoulder[0]).normalize_or(Vec3::X);
    let fwd = up.cross(right).normalize_or(Vec3::NEG_Z);
    let right = fwd.cross(up).normalize();
    // model +X is the character's left
    let basis = Mat3::from_cols(-right, up, fwd);
    let idle = body.map_or(clip::IDLE, |b| b.idle);
    let mut local = r.sample(idle, 0.0, true);
    let mut g = r.globals(&local);
    let hips_model = g[ids.hips].t;
    let world = Mat4::from_translation(j.pelvis)
        * Mat4::from_mat3(basis)
        * Mat4::from_scale(Vec3::splat(SCALE))
        * Mat4::from_translation(-hips_model);
    let to_model = world.inverse();
    let mp = |v: Vec3| to_model.transform_point3(v);

    r.aim(&mut local, &mut g, ids.neck, mp(j.head));
    for s in 0..2 {
        let side = if s == 0 { 1.0 } else { -1.0 };
        let arm_len = local[ids.fist[s]].t.length();
        r.reach(
            &mut local,
            &mut g,
            ids.upper_arm[s],
            ids.lower_arm[s],
            arm_len,
            mp(j.hand[s]),
            vec3(side, -1.0, -0.5),
        );
        let leg_len = bind_dist(r, ids.lower_leg[s], ids.foot[s]);
        // the foot bones are separate (IK controls in the original rig): they follow the
        // shin, keeping their angle to it
        let foot_rel = g[ids.lower_leg[s]].r.inverse() * g[ids.foot[s]].r;
        r.aim(&mut local, &mut g, ids.upper_leg[s], mp(j.knee[s]));
        r.aim(&mut local, &mut g, ids.lower_leg[s], mp(j.foot[s]));
        let shin = g[ids.lower_leg[s]];
        let foot = Xf {
            t: shin.t + shin.r * Vec3::Y * leg_len,
            r: shin.r * foot_rel,
        };
        r.set_global(&mut local, &mut g, ids.foot[s], foot);
    }
    if let Some(b) = body {
        let ink = crate::mesh::OUTLINE;
        draw_body(m, b, &g, world, OUTLINE, Detail::Near, ink, None);
        return;
    }
    let model = model_for(team, look);
    let ink = if skin_of(look) > 0 {
        crate::mesh::OUTLINE
    } else {
        team_ink(team)
    };
    let prev_ink = m.ink.replace(ink);
    r.draw(
        m,
        model,
        &g,
        world,
        &colors(model, look),
        OUTLINE,
        Light::Bands,
        false,
        None,
    );
    m.ink = prev_ink;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soldier_mesh_budget() {
        let mut m = ToonMesh::new();
        for round in 0..3 {
            m.clear();
            let t0 = std::time::Instant::now();
            for k in 0..16u8 {
                let pose = SoldierPose {
                    pos: Vec3::ZERO,
                    yaw: 0.3,
                    pitch: 0.1,
                    stance: Stance::Stand,
                    team: if k % 2 == 0 { Team::Allies } else { Team::Axis },
                    weapon: WeaponId::Uar15,
                    look: k,
                    time: 1.0,
                    phase: 0.5 + k as f32,
                    walk: 1.0,
                    sprint: 0.0,
                    has_bomb: false,
                    melee: 0.0,
                    reload: None,
                    outline: OUTLINE,
                    tilt: Quat::IDENTITY,
                    bare: false,
                    detail: Detail::Near,
                    flinch: 0.0,
                    sided: false,
                };
                add_soldier(&mut m, &pose);
            }
            let verts: usize = m
                .fill
                .chunks
                .iter()
                .chain(m.outline.chunks.iter())
                .map(|c| c.verts.len())
                .sum();
            println!(
                "round {round}: 16 soldiers = {verts} verts in {:?}",
                t0.elapsed()
            );
        }
    }
}

#[cfg(test)]
mod fit {
    use super::*;

    /// The top of the model matches the top of the head hitbox in every stance.
    #[test]
    fn model_fits_hitboxes() {
        for stance in [Stance::Stand, Stance::Crouch, Stance::Prone] {
            let mut m = ToonMesh::new();
            let pose = SoldierPose {
                pos: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                stance,
                team: Team::Allies,
                weapon: WeaponId::Uar15,
                look: 0,
                time: 0.0,
                phase: 0.0,
                walk: 0.0,
                sprint: 0.0,
                has_bomb: false,
                melee: 0.0,
                reload: None,
                outline: OUTLINE,
                tilt: Quat::IDENTITY,
                bare: false,
                detail: Detail::Near,
                flinch: 0.0,
                sided: false,
            };
            add_soldier(&mut m, &pose);
            let top = m
                .fill
                .chunks
                .iter()
                .flat_map(|c| c.verts.iter())
                .map(|v| v.position.y)
                .fold(0.0f32, f32::max);
            let head = toon_shared::ray::hitboxes(Default::default(), stance)[0]
                .2
                .y;
            assert!(
                (top - head).abs() < 0.08,
                "{stance:?}: model {top}, hitbox {head}"
            );
        }
    }

    fn zombie_pose(walk: f32, detail: Detail) -> SoldierPose {
        const LOOK: u8 = 247;
        set_skin(LOOK, toon_shared::skins::ZOMBIE);
        SoldierPose {
            pos: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            stance: Stance::Stand,
            team: Team::Axis,
            weapon: WeaponId::Bizon,
            look: LOOK,
            time: 0.4,
            phase: 1.0,
            walk,
            sprint: 0.0,
            has_bomb: false,
            melee: 0.0,
            reload: None,
            outline: 0.0,
            tilt: Quat::IDENTITY,
            bare: true,
            detail,
            flinch: 0.0,
            sided: false,
        }
    }

    /// A zombie's boxes hold nearly all one sees of it, but for its hands and feet,
    /// standing and running, whichever of its models is drawn.
    #[test]
    fn a_zombie_fits_its_hitboxes() {
        let build = toon_shared::ray::Build::Big;
        let boxes = toon_shared::ray::hitboxes(build, Stance::Stand);
        for (walk, least) in [(0.0, 0.88), (0.4, 0.88), (1.0, 0.75)] {
            for detail in [Detail::Far, Detail::Near, Detail::Fine] {
                let mut m = ToonMesh::new();
                add_soldier(&mut m, &zombie_pose(walk, detail));
                let head: Vec<Vec3> = m
                    .skins
                    .iter()
                    .flat_map(|s| &s.1.chunks)
                    .chain(&m.fill.chunks)
                    .flat_map(|c| c.verts.iter())
                    .map(|v| v.position)
                    .filter(|p| p.y > 0.95)
                    .collect();
                assert!(head.len() > 100);
                let slack = Vec3::splat(0.02);
                let (_, lo, hi) = boxes[0];
                let inside = head
                    .iter()
                    .filter(|p| p.cmpge(lo - slack).all() && p.cmple(hi + slack).all())
                    .count() as f32
                    / head.len() as f32;
                assert!(inside > least, "{detail:?}, walk {walk}: {inside}");
            }
        }
    }

    /// Its head stays in its hitbox all through a swing, standing and running.
    #[test]
    fn a_swinging_zombie_keeps_its_head_in_the_box() {
        let build = toon_shared::ray::Build::Big;
        let (_, lo, hi) = toon_shared::ray::hitboxes(build, Stance::Stand)[0];
        let (lo, hi) = (lo - 0.02, hi + 0.02);
        let on_head = zombie().rig.on_bones(zombie().near, &["Head", "Jaw"]);
        for walk in [0.0, 0.86] {
            for step in 0..=20 {
                let mut pose = zombie_pose(walk, Detail::Near);
                pose.melee = step as f32 / 20.0;
                let mut m = ToonMesh::new();
                add_soldier(&mut m, &pose);
                let all = m.skins[0].1.chunks.iter().flat_map(|c| &c.verts);
                let head: Vec<Vec3> = all
                    .zip(&on_head)
                    .filter(|(_, on)| **on)
                    .map(|(v, _)| v.position)
                    .collect();
                let hit = |p: &&Vec3| p.cmpge(lo).all() && p.cmple(hi).all();
                let inside = head.iter().filter(hit).count() as f32 / head.len() as f32;
                assert!(inside > 0.84, "walk {walk}, {}: {inside}", pose.melee);
            }
        }
    }

    /// Every part of a big body stays in its hitbox standing, crouching and lying, with a
    /// gun in its hands (but for what is worn over it: the rogue's collar, coat and purse, and
    /// the tools on the electrician's belt, are wider than the body in them).
    #[test]
    fn a_big_body_fits_its_hitboxes_in_every_stance() {
        for skin in (0..toon_shared::skins::count()).filter(|s| toon_shared::skins::own_body(*s)) {
            fits_in_every_stance(skin);
        }
    }

    fn fits_in_every_stance(skin: u8) {
        let b = crate::character::body(skin);
        let on = |names: &[&str]| b.rig.on_bones(b.near, names);
        let parts = [
            on(&["Head", "Jaw", "HoodTip", "Helmet"]),
            on(&["Body", "Hips", "Abdomen", "Torso"]),
        ];
        for stance in [Stance::Stand, Stance::Crouch, Stance::Prone] {
            for (walk, time) in [(0.0, 0.0), (0.0, 1.0), (0.0, 2.0), (0.5, 0.0)] {
                let mut pose = zombie_pose(walk, Detail::Near);
                (pose.look, pose.time) = (244, time);
                set_skin(pose.look, skin);
                (pose.bare, pose.stance) = (false, stance);
                let mut m = ToonMesh::new();
                add_soldier(&mut m, &pose);
                let boxes = toon_shared::ray::hitboxes(build_of(pose.look), stance);
                let all = || m.skins[0].1.chunks.iter().flat_map(|c| &c.verts);
                assert!(all().all(|v| v.position.y > -0.08), "under the ground");
                for (part, (zone, lo, hi)) in parts.iter().zip(boxes) {
                    let clothes = [toon_shared::skins::ROGUE, toon_shared::skins::ELECTRO]
                        .contains(&skin)
                        && zone == toon_shared::ray::HitZone::Torso;
                    let least = if clothes { 0.6 } else { 0.85 };
                    let (lo, hi) = (lo - 0.03, hi + 0.03);
                    let (mut inside, mut n) = (0, 0);
                    for (v, _) in all().zip(part).filter(|x| *x.1) {
                        let p = v.position;
                        n += 1;
                        inside += (p.cmpge(lo).all() && p.cmple(hi).all()) as usize;
                    }
                    let k = inside as f32 / n as f32;
                    println!("{stance:?} {walk} {time} {zone:?}: {k:.2}");
                    assert!(k > least, "{skin} {stance:?} {walk} {zone:?}: {k}");
                }
            }
        }
    }

    /// The coin is there only while it is tossed, the drone only while it flies, and the
    /// gun is put away meanwhile.
    #[test]
    fn things_are_there_only_while_played_with() {
        use toon_shared::skins::{CYBER, ROGUE, SURVIVOR};
        let all = [Act::Special, Act::Emote, Act::Victory];
        for (skin, plays) in [
            (ROGUE, &all[..1]),
            (CYBER, &all[1..]),
            (SURVIVOR, &all[..0]),
        ] {
            let (body, gun) = drawn(skin, None);
            assert!(!gun.is_empty());
            for act in all {
                let (with, plain) = drawn(skin, Some((act, act.time(skin) / 2.0)));
                // (the coin is of plain colours, as the gun is)
                let coin = (skin, act) == (ROGUE, Act::Special);
                let want = if coin { 160 * 3 } else { 0 };
                assert_eq!(plain.len(), want, "{skin} {act:?}");
                assert_eq!(
                    with.len() + plain.len() > body.len(),
                    plays.contains(&act),
                    "{skin} {act:?}"
                );
            }
        }
        // the drone comes out of the back, up over the head, and hides there again
        let drone = |t| {
            let n = drawn(CYBER, None).0.len();
            let d = drawn(CYBER, Some((Act::Emote, t))).0.split_off(n);
            d.iter().sum::<Vec3>() / d.len() as f32
        };
        let (home, out, back) = (drone(0.1), drone(3.9), drone(4.9));
        assert!(home.y < 0.8 && back.distance(home) < 0.05, "{home} {back}");
        assert!(out.y > 1.8, "{out}");
    }

    /// Where the corners of all the triangles with a texture are, and of those without.
    fn drawn(skin: u8, act: Option<(Act, f32)>) -> (Vec<Vec3>, Vec<Vec3>) {
        let mut pose = zombie_pose(0.0, Detail::Fine);
        (pose.look, pose.bare) = (243, false);
        set_skin(pose.look, skin);
        let mut m = ToonMesh::new();
        add_acting(&mut m, &pose, act);
        let corners = |b: &crate::mesh::MeshBuilder| {
            let all = b.chunks.iter();
            all.flat_map(|c| c.idx.iter().map(|i| c.verts[*i as usize].position))
                .collect::<Vec<_>>()
        };
        let body = m.skins.iter().flat_map(|s| corners(&s.1)).collect();
        (body, corners(&m.fill))
    }

    /// The electrician: wires in hand, then bones instead of a body, twice and no oftener;
    /// and whenever that is cut short, the body is back at once.
    #[test]
    fn an_electric_shock_shows_the_bones() {
        use toon_shared::skins::ELECTRO;
        let usual = drawn(ELECTRO, None);
        // (what is seen: triangles with a texture, and those of plain colours: arcs, bones)
        let at = |t: f32| {
            let (body, plain) = drawn(ELECTRO, Some((Act::Emote, t)));
            (body.len() / 3, plain.len() / 3)
        };
        const BODY: usize = 17463;
        const HELMET: usize = 2100;
        const BONES: usize = 7000;
        const WIRES: usize = 360;
        const ARCS: usize = 968;
        assert_eq!(usual.0.len() / 3, BODY);
        for (t, seen) in [
            (0.5, (BODY, 0)),
            (1.5, (BODY + WIRES, 0)),
            (2.28, (BODY + WIRES, ARCS)),
            (2.4, (HELMET + WIRES, BONES + ARCS)),
            (2.58, (BODY + WIRES, ARCS)),
            (3.0, (HELMET + WIRES, BONES + ARCS)),
            (3.6, (BODY + WIRES, 0)),
            (5.6, (BODY, 0)),
        ] {
            assert_eq!(at(t), seen, "{t}");
            // a shot, a step, a death: nothing is played any more
            let after = drawn(ELECTRO, None);
            assert!(after == usual, "{t}");
        }
        // once a frame, all the clip long
        let b = crate::character::body(ELECTRO);
        let frames = (0..=360).map(|k| k as f32 / 60.0);
        let bones: Vec<bool> = frames.clone().map(|t| at(t).0 < BODY).collect();
        let times = bones.windows(2).filter(|w| !w[0] && w[1]).count();
        assert_eq!(times, 2);
        // the light comes on once, and never by a jump
        let glow: Vec<f32> = frames.map(|t| b.glow(Some((b.emote, t)))).collect();
        assert!(glow.windows(2).all(|w| (w[0] - w[1]).abs() < 0.15));
        let rises = glow.windows(2).filter(|w| w[0] == 0.0 && w[1] > 0.0);
        assert_eq!(rises.count(), 1);
        assert_eq!(b.glow(None), 0.0);
        // one crackle, in every other turn in the lobby
        let heard: Vec<usize> = (1..60 * 80)
            .filter(|k| Act::crackles(ELECTRO, (k - 1) as f32 / 60.0, *k as f32 / 60.0))
            .collect();
        let want = [8.0 + 2.267, 48.0 + 2.267].map(|t| (t * 60.0) as usize);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert!(heard.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1));
    }

    /// The lobby: the rogue tosses the coin every time, the cyber has the drone out every
    /// other time, whoever has no thing of their own stands with the gun.
    #[test]
    fn what_they_do_in_the_lobby() {
        use toon_shared::skins::{CYBER, ELECTRO, ROGUE, SURVIVOR};
        let acts = |skin| {
            let at = |k| Act::in_lobby(skin, k as f32 * 20.0 + 10.0).map(|a| a.0);
            [0, 1, 2].map(at)
        };
        let (s, e) = (Some(Act::Special), Some(Act::Emote));
        assert_eq!(acts(ROGUE), [s, s, s]);
        assert_eq!(acts(CYBER), [e, s, e]);
        assert_eq!(acts(ELECTRO), [e, s, e]);
        assert_eq!(acts(SURVIVOR), [None; 3]);
        assert_eq!(acts(2), [None; 3]);
        assert!(Act::in_lobby(CYBER, 2.0).is_none() && Act::on_stand(2, 1.0).is_none());
    }

    /// The arms are down on the victim when the server's blow lands.
    #[test]
    fn claws_come_down_with_the_blow() {
        let hands = |t: f32| {
            let mut pose = zombie_pose(0.0, Detail::Far);
            pose.melee = t / melee_time(pose.look) as f32;
            add_soldier(&mut ToonMesh::new(), &pose)
        };
        let strike = toon_shared::arcade::CLAW_STRIKE;
        let (up, down) = (hands(strike - 0.1), hands(strike));
        assert!(up.y > down.y + 0.4, "{up} {down}");
        assert!(down.z < -0.35, "{down}");
    }

    /// What a crowd costs the processor (docs/PERF.md): run by hand, in release.
    #[test]
    #[ignore]
    fn zombie_cost() {
        for k in 0..20 {
            set_skin(200 + k, toon_shared::skins::ZOMBIE);
        }
        for (name, detail, outline) in [
            ("near, outlined", Detail::Near, OUTLINE),
            ("far, outlined", Detail::Far, OUTLINE),
            ("far, no outline", Detail::Far, 0.0),
            ("fine (lobby)", Detail::Fine, OUTLINE),
        ] {
            let mut pose = zombie_pose(0.7, detail);
            pose.outline = outline;
            let mut m = ToonMesh::new();
            let mut best = f64::MAX;
            let mut tris = 0;
            for _ in 0..200 {
                m = ToonMesh::new();
                let t = std::time::Instant::now();
                for k in 0..20 {
                    pose.phase = k as f32;
                    add_soldier(&mut m, &pose);
                }
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            let skins = m.skins.iter().flat_map(|s| &s.1.chunks);
            for c in m.fill.chunks.iter().chain(&m.outline.chunks).chain(skins) {
                tris += c.idx.len() / 3;
            }
            println!("20 zombies, {name}: {best:.2} ms, {tris} triangles");
        }
        // armed players: a pack's character and a body of its own
        for (name, skin) in [
            ("Ninja", 2),
            ("Zombie", toon_shared::skins::ZOMBIE_PLAYER),
            ("Survivor", toon_shared::skins::SURVIVOR),
            ("Rogue", toon_shared::skins::ROGUE),
            ("Cyber", toon_shared::skins::CYBER),
            ("Electrician", toon_shared::skins::ELECTRO),
        ] {
            let mut pose = zombie_pose(0.7, Detail::Near);
            set_skin(pose.look, skin);
            (pose.outline, pose.bare) = (OUTLINE, false);
            let mut m = ToonMesh::new();
            let mut best = f64::MAX;
            for _ in 0..200 {
                m.clear();
                let t = std::time::Instant::now();
                for k in 0..20 {
                    pose.phase = k as f32;
                    add_soldier(&mut m, &pose);
                }
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            println!("20 players, {name}, armed: {best:.2} ms");
        }
        // the same far away, as the game draws them: 240 frames at 60 a second
        let (mut crowd, mut m) = (Crowd::default(), ToonMesh::new());
        let mut pose = zombie_pose(0.7, Detail::Far);
        pose.outline = OUTLINE;
        let mut all: Vec<f64> = (0..240)
            .map(|f| {
                m.clear();
                let t = std::time::Instant::now();
                for k in 0..20 {
                    pose.look = 200 + k;
                    crowd.add(&mut m, &pose, f as f64 / 60.0);
                }
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        for k in 0..20 {
            set_skin(200 + k, 0);
        }
        all.sort_by(f64::total_cmp);
        println!(
            "20 zombies, far crowd: median {:.2} ms, worst {:.2} ms",
            all[120], all[238]
        );
    }
}

#[cfg(test)]
mod smooth {
    use super::*;

    /// At walking and sprinting speed the clips play at most about twice as fast as
    /// authored, and the gun moves smoothly from frame to frame.
    #[test]
    fn running_is_calm() {
        let r = rig();
        for (speed, sprint) in [(5.2f32, 0.0f32), (7.6, 1.0)] {
            let phase_rate = speed * 2.2;
            let loops = phase_rate / TAU * GAIT_CYCLES;
            let authored = 1.0 / r.clips[clip::RUN].dur;
            assert!(
                loops / authored < 2.0,
                "speed {speed}: {:.2}x",
                loops / authored
            );

            let dt = 1.0 / 60.0;
            let mut prev: Vec<Vec3> = Vec::new();
            let mut worst = 0.0f32;
            for f in 0..120 {
                let t = f as f32 * dt;
                let mut m = ToonMesh::new();
                let pose = SoldierPose {
                    pos: Vec3::ZERO,
                    yaw: 0.0,
                    pitch: 0.0,
                    stance: Stance::Stand,
                    team: Team::Allies,
                    weapon: WeaponId::Uar15,
                    look: 0,
                    time: t,
                    phase: t * phase_rate,
                    walk: speed / 5.2,
                    sprint,
                    has_bomb: false,
                    melee: 0.0,
                    reload: None,
                    outline: OUTLINE,
                    tilt: Quat::IDENTITY,
                    bare: false,
                    detail: Detail::Near,
                    flinch: 0.0,
                    sided: false,
                };
                let muzzle = add_soldier(&mut m, &pose);
                prev.push(muzzle);
                if prev.len() >= 3 {
                    let n = prev.len();
                    // change of velocity between frames (jerkiness), metres per frame
                    let acc = (prev[n - 1] - prev[n - 2]) - (prev[n - 2] - prev[n - 3]);
                    worst = worst.max(acc.length());
                }
            }
            println!(
                "speed {speed}: {:.2}x authored, gun jerk {worst:.4} m",
                loops / authored
            );
            assert!(worst < 0.01, "gun jerk {worst}");
        }
    }
}

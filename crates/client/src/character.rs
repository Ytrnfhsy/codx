//! Animated characters from the Quaternius "Ultimate Animated Character Pack" (CC0),
//! converted by `tools/convert_characters.py`. One skeleton is shared by every model;
//! clips are resampled at 30 fps. Skinning runs on the CPU and bakes the toon light into
//! vertex colours, like the rest of the game, so weak GPUs only draw coloured triangles.
//!
//! A character may also come with a skeleton, clips and a texture of its own
//! (`tools/build_character.py`): the siege's zombie does. Bones are known by their names,
//! and any number of others (a jaw, a backpack) may be among them: the clips move those.

use crate::mesh::{shade, shade_bold, shade_soft, ToonMesh};
use macroquad::models::Vertex;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::sync::OnceLock;

const DATA: &[u8] = include_bytes!("../../../assets/characters/characters.bin");
const FPS: f32 = 30.0;

/// Model units to metres (the models are 3.27 units tall).
pub const SCALE: f32 = 0.566;

/// A bone transform (the pack never scales bones).
#[derive(Clone, Copy, Debug)]
pub struct Xf {
    pub t: Vec3,
    pub r: Quat,
}

impl Xf {
    pub const IDENTITY: Xf = Xf {
        t: Vec3::ZERO,
        r: Quat::IDENTITY,
    };
    pub fn mul(self, c: Xf) -> Xf {
        Xf {
            t: self.t + self.r * c.t,
            r: (self.r * c.r).normalize(),
        }
    }
    pub fn mat(self) -> Mat4 {
        Mat4::from_rotation_translation(self.r, self.t)
    }
}

pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub inv_bind: Mat4,
}

pub struct Clip {
    pub name: String,
    pub dur: f32,
    frames: usize,
    pub keys: Vec<Xf>,
}

/// A spot on the body: skinned once per frame, shared by the vertices of every material
/// and normal that meet there.
struct Spot {
    p: Vec3,
    /// Normal averaged over the spot (crack-free outline hull).
    on: Vec3,
    joints: [u8; 4],
    weights: [f32; 4],
    /// How much of the outline's width it has (none round eyes and teeth).
    ink: f32,
}

struct Vert {
    /// Which of the model's `sides` it is on.
    side: u16,
    mat: u8,
    /// Its own colour (`Skin::Vertices`).
    color: [u8; 3],
    /// Its place in the texture (`mesh::skin_uv`), or nothing.
    uv: Vec2,
}

/// Where a model's colours come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skin {
    /// One colour per material, given when it is drawn.
    Materials,
    Vertices,
    /// Number in `textures()`.
    Texture(usize),
    /// One colour per vertex, and no light falls on it: it glows.
    Glow,
}

/// A piece of a model that is seen at times and at times not.
struct Part {
    /// Its triangles in `idx` and in `hull_idx`.
    idx: Range<usize>,
    hull: Range<usize>,
    /// Whether it is seen as a rule, and when it is the other way round: in which clip,
    /// from what second to what second.
    seen: bool,
    except: Vec<(usize, Range<f32>)>,
}

impl Part {
    fn seen(&self, at: Moment) -> bool {
        let turned = |(c, t): (usize, f32)| {
            let mut e = self.except.iter();
            e.any(|(clip, time)| *clip == c && time.contains(&t))
        };
        self.seen != at.is_some_and(turned)
    }
}

/// The clip being played and how many seconds of it have passed; None for everything that
/// is not a clip played for show (all fighting).
pub type Moment = Option<(usize, f32)>;

pub struct Model {
    pub name: String,
    pub mats: Vec<(String, [u8; 3])>,
    spots: Vec<Spot>,
    /// Spots with a normal: vertices that differ only in colour or place in the texture
    /// (its seams) share one, and its light.
    sides: Vec<(u16, Vec3)>,
    verts: Vec<Vert>,
    idx: Vec<u16>,
    /// Triangles over spots (the outline hull).
    hull_idx: Vec<u16>,
    /// (one after another, all the triangles)
    parts: Vec<Part>,
    skin: Skin,
    /// Its number in `shapes`, for the graphics card to bend it.
    shape: usize,
}

/// Lists used again for every character drawn.
#[derive(Default)]
struct Scratch {
    bones: Vec<Mat4>,
    spots: Vec<(Mat4, Vec3)>,
    /// Place, normal, light on white.
    sides: Vec<(Vec3, Vec3, [u8; 4])>,
    /// Triangles of the parts that are seen.
    idx: Vec<u16>,
    hull_idx: Vec<u16>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::default();
}

/// How a character is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// The toon light's three bands.
    Bands,
    /// Smooth, with strong contrast.
    Bold,
    /// Smooth and gentle, for a character seen up close (the lobby).
    Soft,
}

/// How far behind the character its outline is drawn (m), where it is moved at all.
const OUTLINE_BACK: f32 = 0.2;

/// Most bones a character bent by the graphics card may have.
pub const MAX_BONES: usize = 27;

/// What the light falls on where a texture has the colour: it brightens by up to 255 / 220,
/// which `tools/build_character.py` left room for.
const WHITE: [u8; 3] = [220; 3];

/// How much work goes into drawing a character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Detail {
    /// In a crowd, further off.
    Far,
    #[default]
    Near,
    /// One or two of them up close (the lobby): the best model there is, softly lit.
    Fine,
}

impl Model {
    /// The model standing still, with what hangs on which bone in the places of its
    /// vertices that light and colour take otherwise (see `mesh::BEND`).
    fn packed(&self) -> [crate::mesh::Chunk; 2] {
        let on = |s: &Spot, n: Vec3, uv: Vec2| {
            // (the first weight is what the others leave)
            let w = [1, 2, 3].map(|k| (s.weights[k] * 255.0).round());
            Vertex {
                position: s.p,
                uv,
                color: s.joints,
                normal: n.extend(w[0] + w[1] * 256.0 + w[2] * 65536.0),
            }
        };
        let body = self.verts.iter().map(|v| {
            let (spot, n) = self.sides[v.side as usize];
            on(&self.spots[spot as usize], n, v.uv)
        });
        let hull = self.spots.iter().map(|s| on(s, s.on, vec2(s.ink, 0.0)));
        [
            crate::mesh::Chunk {
                verts: body.collect(),
                idx: self.idx.clone(),
            },
            crate::mesh::Chunk {
                verts: hull.collect(),
                idx: self.hull_idx.clone(),
            },
        ]
    }

    pub fn mat(&self, name: &str) -> Option<usize> {
        self.mats.iter().position(|m| m.0 == name)
    }
}

/// Indices of the bones the game moves by hand. `[left, right]` pairs.
pub struct Ids {
    pub body: usize,
    pub hips: usize,
    pub abdomen: usize,
    pub torso: usize,
    pub neck: usize,
    pub upper_arm: [usize; 2],
    pub lower_arm: [usize; 2],
    pub fist: [usize; 2],
    pub upper_leg: [usize; 2],
    pub lower_leg: [usize; 2],
    pub foot: [usize; 2],
}

pub struct Rig {
    pub bones: Vec<Bone>,
    pub clips: Vec<Clip>,
    pub models: Vec<Model>,
    pub ids: Ids,
    /// (PNG files)
    textures: Vec<&'static [u8]>,
    /// The bone from which what glows lights up the rest.
    pub light: Option<usize>,
}

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let b = &self.d[self.at..self.at + n];
        self.at += n;
        b
    }
    fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }
    fn i8(&mut self) -> f32 {
        self.bytes(1)[0] as i8 as f32 / 127.0
    }
    fn u16(&mut self) -> u16 {
        let b = self.bytes(2);
        u16::from_le_bytes([b[0], b[1]])
    }
    fn i16(&mut self) -> f32 {
        self.u16() as i16 as f32 / 32767.0
    }
    fn u32(&mut self) -> u32 {
        let b = self.bytes(4);
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }
    fn vec3(&mut self) -> Vec3 {
        vec3(self.f32(), self.f32(), self.f32())
    }
    fn quat(&mut self) -> Quat {
        Quat::from_xyzw(self.f32(), self.f32(), self.f32(), self.f32()).normalize()
    }
    fn mat4(&mut self) -> Mat4 {
        let mut m = [0.0f32; 16];
        for v in &mut m {
            *v = self.f32();
        }
        Mat4::from_cols_array(&m)
    }
    fn parent(&mut self, i: usize) -> Option<usize> {
        let p = Some(self.u8() as usize).filter(|p| *p != 255);
        assert!(
            p.is_none_or(|p| p < i),
            "bones must come after their parents"
        );
        p
    }
    fn weights(&mut self) -> [f32; 4] {
        std::array::from_fn(|_| self.u8() as f32 / 255.0)
    }
    fn joints(&mut self) -> [u8; 4] {
        std::array::from_fn(|_| self.u8())
    }
    fn normal(&mut self) -> Vec3 {
        vec3(self.i8(), self.i8(), self.i8()).normalize_or_zero()
    }
    fn str(&mut self) -> String {
        let n = self.u8() as usize;
        String::from_utf8_lossy(self.bytes(n)).into_owned()
    }
}

/// The soldiers' file (`tools/convert_characters.py`).
fn parse(d: &[u8]) -> Rig {
    let mut r = Reader { d, at: 0 };
    assert_eq!(r.bytes(4), b"TWC1", "characters: bad header");
    let nb = r.u8() as usize;
    let mut bones = Vec::with_capacity(nb);
    for i in 0..nb {
        let name = r.str();
        let parent = r.parent(i);
        let inv_bind = r.mat4();
        // rest pose (translation, rotation, scale): the clips key every bone
        r.bytes(40);
        bones.push(Bone {
            name,
            parent,
            inv_bind,
        });
    }
    let nc = r.u8() as usize;
    let mut clips = Vec::with_capacity(nc);
    for _ in 0..nc {
        let name = r.str();
        let dur = r.f32();
        let frames = r.u16() as usize;
        let mut keys = Vec::with_capacity(frames * nb);
        for _ in 0..frames * nb {
            let t = r.vec3();
            let q = r.quat();
            keys.push(Xf { t, r: q });
        }
        clips.push(Clip {
            name,
            dur,
            frames,
            keys,
        });
    }
    let nm = r.u8() as usize;
    let mut models = Vec::with_capacity(nm);
    for _ in 0..nm {
        let name = r.str();
        let nmat = r.u8() as usize;
        let mats: Vec<(String, [u8; 3])> = (0..nmat)
            .map(|_| {
                let n = r.str();
                let c = r.bytes(3);
                (n, [c[0], c[1], c[2]])
            })
            .collect();
        let ns = r.u16() as usize;
        let mut spots = Vec::with_capacity(ns);
        for _ in 0..ns {
            spots.push(Spot {
                p: r.vec3(),
                on: r.normal(),
                joints: r.joints(),
                weights: r.weights(),
                ink: 1.0,
            });
        }
        let nv = r.u16() as usize;
        let mut verts = Vec::with_capacity(nv);
        let mut sides = Vec::new();
        for _ in 0..nv {
            verts.push(Vert {
                side: side(&mut sides, r.u16(), r.normal()),
                mat: r.u8(),
                color: [0; 3],
                uv: Vec2::ZERO,
            });
        }
        let ni = r.u32() as usize;
        let idx: Vec<u16> = (0..ni).map(|_| r.u16()).collect();
        let hull_idx = hull(&spots, &sides, &verts, &idx);
        models.push(Model {
            skin: Skin::Materials,
            parts: vec![Part {
                idx: 0..idx.len(),
                hull: 0..hull_idx.len(),
                seen: true,
                except: Vec::new(),
            }],
            hull_idx,
            shape: usize::MAX,
            name,
            mats,
            spots,
            sides,
            verts,
            idx,
        });
    }
    let ids = Ids::of(&bones);
    Rig {
        bones,
        clips,
        models,
        ids,
        textures: Vec::new(),
        light: None,
    }
}

/// The number of this spot with this normal, new or not.
fn side(sides: &mut Vec<(u16, Vec3)>, spot: u16, n: Vec3) -> u16 {
    let at = sides
        .iter()
        .position(|s| s.0 == spot && s.1.dot(n) > 0.9995);
    at.unwrap_or_else(|| {
        sides.push((spot, n));
        sides.len() - 1
    }) as u16
}

/// The outline's triangles, over spots (but for those with no width anywhere).
fn hull(spots: &[Spot], sides: &[(u16, Vec3)], verts: &[Vert], idx: &[u16]) -> Vec<u16> {
    idx.as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| sides[verts[i as usize].side as usize].0))
        .filter(|t| t.iter().any(|&s| spots[s as usize].ink > 0.0))
        .flatten()
        .collect()
}

/// A character with a skeleton and clips of its own (`tools/build_character.py`); its
/// first texture is number `first` in `textures()`.
fn parse_own(d: &'static [u8], first: usize, shape: usize) -> Rig {
    let mut r = Reader { d, at: 0 };
    assert_eq!(r.bytes(4), b"TWC4", "character: bad header");
    let bones: Vec<Bone> = (0..r.u8() as usize)
        .map(|i| Bone {
            name: r.str(),
            parent: r.parent(i),
            inv_bind: r.mat4(),
        })
        .collect();
    let nb = bones.len();
    let mut clips = Vec::new();
    for _ in 0..r.u8() {
        let name = r.str();
        let dur = r.f32();
        let frames = r.u16() as usize;
        let mut keys = vec![Xf::IDENTITY; frames * nb];
        for b in 0..nb {
            let moves = r.u8() != 0;
            let mut t = Vec3::ZERO;
            for f in 0..frames {
                if moves || f == 0 {
                    t = r.vec3();
                }
                keys[f * nb + b].t = t;
            }
            for f in 0..frames {
                let q = Quat::from_xyzw(r.i16(), r.i16(), r.i16(), r.i16());
                keys[f * nb + b].r = q.normalize();
            }
        }
        clips.push(Clip {
            name,
            dur,
            frames,
            keys,
        });
    }
    let textures: Vec<&'static [u8]> = (0..r.u8())
        .map(|_| {
            r.str();
            let n = r.u32() as usize;
            r.bytes(n)
        })
        .collect();
    let mut models = Vec::new();
    for _ in 0..r.u8() {
        let name = r.str();
        let skin = match r.u8() {
            255 => Skin::Vertices,
            254 => Skin::Glow,
            t => Skin::Texture(first + t as usize),
        };
        let spots: Vec<Spot> = (0..r.u16())
            .map(|_| Spot {
                p: r.vec3(),
                on: r.normal(),
                joints: r.joints(),
                weights: r.weights(),
                ink: r.u8() as f32 / 255.0,
            })
            .collect();
        let mut sides = Vec::new();
        let verts: Vec<Vert> = (0..r.u16())
            .map(|_| {
                let side = side(&mut sides, r.u16(), r.normal());
                let (mut color, mut uv) = ([0; 3], Vec2::ZERO);
                if matches!(skin, Skin::Vertices | Skin::Glow) {
                    color = std::array::from_fn(|_| r.u8());
                } else {
                    uv = crate::mesh::skin_uv(vec2(r.u16() as f32, r.u16() as f32) / 65535.0);
                }
                Vert {
                    side,
                    mat: 0,
                    color,
                    uv,
                }
            })
            .collect();
        let idx: Vec<u16> = (0..r.u32()).map(|_| r.u16()).collect();
        let mut hull_idx = Vec::new();
        let mut from = 0;
        let parts = (0..r.u8())
            .map(|_| {
                let range = from..from + r.u32() as usize;
                from = range.end;
                let ink = hull_idx.len();
                hull_idx.extend(hull(&spots, &sides, &verts, &idx[range.clone()]));
                Part {
                    idx: range,
                    hull: ink..hull_idx.len(),
                    seen: r.u8() != 0,
                    except: (0..r.u8())
                        .map(|_| (r.u8() as usize, r.f32()..r.f32()))
                        .collect(),
                }
            })
            .collect();
        models.push(Model {
            hull_idx,
            parts,
            name,
            mats: Vec::new(),
            spots,
            sides,
            verts,
            idx,
            skin,
            shape: shape + models.len(),
        });
    }
    let ids = Ids::of(&bones);
    let light = Some(r.u8() as usize).filter(|b| *b < nb);
    Rig {
        bones,
        clips,
        models,
        ids,
        textures,
        light,
    }
}

impl Ids {
    /// Whichever order the bones are in and whatever others there are.
    fn of(bones: &[Bone]) -> Ids {
        let find = |n: &str| {
            bones
                .iter()
                .position(|b| b.name == n)
                .unwrap_or_else(|| panic!("character: no bone {n}"))
        };
        let pair = |n: &str| [find(&format!("{n}.L")), find(&format!("{n}.R"))];
        Ids {
            body: find("Body"),
            hips: find("Hips"),
            abdomen: find("Abdomen"),
            torso: find("Torso"),
            neck: find("Neck"),
            upper_arm: pair("UpperArm"),
            lower_arm: pair("LowerArm"),
            fist: pair("Fist"),
            upper_leg: pair("UpperLeg"),
            lower_leg: pair("LowerLeg"),
            foot: pair("Foot"),
        }
    }
}

/// Every character's texture (PNG files), loaded once with the materials.
pub fn textures() -> &'static [&'static [u8]] {
    static ALL: OnceLock<Vec<&'static [u8]>> = OnceLock::new();
    ALL.get_or_init(|| {
        let all = bodies().iter().flat_map(|b| &b.rig.textures);
        all.copied().collect()
    })
}

/// Models as the graphics card bends them itself (`mesh::Posed`), in the order of
/// `Model::shape`: the body, and the hull of its outline.
pub fn shapes() -> Vec<[crate::mesh::Chunk; 2]> {
    let models = bodies().iter().flat_map(|b| &b.rig.models);
    models.map(Model::packed).collect()
}

pub fn rig() -> &'static Rig {
    static RIG: OnceLock<Rig> = OnceLock::new();
    RIG.get_or_init(|| {
        let r = parse(DATA);
        assert!(
            r.clips.iter().map(|c| c.name.as_str()).eq(clip::NAMES),
            "characters.bin: clips"
        );
        r
    })
}

/// How much further than its clips a running zombie's legs swing: they are made for a
/// shuffle of about 1 m/s.
const LONG_STEPS: f32 = 2.2;

/// A character with a skeleton, clips and textures of its own (`skins::own_body`).
pub struct Body {
    pub rig: Rig,
    pub idle: usize,
    pub walk: usize,
    pub run: usize,
    /// (`Idle` for those without the clip: only zombies claw)
    pub attack: usize,
    pub hit: usize,
    pub death: usize,
    /// Which way it falls in that clip: 1 = on its face, -1 = on its back.
    pub falls: f32,
    pub special: usize,
    pub emote: usize,
    pub victory: usize,
    /// Metres that one round of `[walk, run]` covers with its feet not sliding, at `[no,
    /// all]` of `LONG_STEPS`.
    strides: [[f32; 2]; 2],
    pub near: usize,
    far: usize,
    fine: usize,
    /// What is seen only in some of its clips, and then only for a while (a coin, a drone,
    /// its bones in an electric shock).
    extras: Vec<usize>,
    pub looks: Looks,
}

impl Body {
    /// The extra things to draw at this moment.
    pub fn extras(&self, at: Moment) -> impl Iterator<Item = usize> + '_ {
        let seen = move |m: &usize| self.rig.models[*m].parts.iter().any(|p| p.seen(at));
        self.extras.iter().copied().filter(seen)
    }

    /// Whether it has something extra to show (in this clip; in any).
    pub fn shows(&self, clip: Option<usize>) -> bool {
        let mut parts = self.extras.iter().flat_map(|m| &self.rig.models[*m].parts);
        parts.any(|p| p.except.iter().any(|e| clip.is_none_or(|c| c == e.0)))
    }

    /// When something of it glows in this clip (s).
    fn glows(&self, clip: usize) -> impl Iterator<Item = &Range<f32>> {
        let models = self.extras.iter().map(|m| &self.rig.models[*m]);
        let parts = models
            .filter(|m| m.skin == Skin::Glow)
            .flat_map(|m| &m.parts);
        let times = parts.flat_map(|p| &p.except);
        times.filter(move |e| e.0 == clip).map(|e| &e.1)
    }

    /// How strongly it lights up what is near (0 to 1). It comes on and goes off gently
    /// and does not flicker: flashes harm some people.
    pub fn glow(&self, at: Moment) -> f32 {
        let Some((clip, t)) = at else { return 0.0 };
        let k = |g: &Range<f32>| ((t - g.start) / 0.15).min((g.end - t) / 0.3);
        self.glows(clip).map(k).fold(0.0, f32::max).min(1.0)
    }

    /// Whether something began to glow between these two seconds of a clip.
    pub fn sparks(&self, clip: usize, from: f32, to: f32) -> bool {
        self.glows(clip).any(|g| from < g.start && g.start <= to)
    }

    pub fn model(&self, d: Detail) -> usize {
        match d {
            Detail::Far => self.far,
            Detail::Near => self.near,
            Detail::Fine => self.fine,
        }
    }

    /// How far walking has turned into running, and how far the legs swing, at `walk` (a
    /// soldier's walking speed is 1).
    fn gait(walk: f32) -> (f32, f32) {
        let ease = |k: f32| {
            let k = k.clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        };
        (ease((walk - 0.15) / 0.4), ease((walk - 0.1) / 0.6))
    }

    /// Metres that a round of its legs covers at `walk`.
    pub fn stride(&self, walk: f32) -> f32 {
        let (run, long) = Self::gait(walk);
        let s = |c: [f32; 2]| c[0] + (c[1] - c[0]) * long;
        s(self.strides[0]) * (1.0 - run) + s(self.strides[1]) * run
    }

    /// The pose at `walk`, `round` (0..1) through a round of its legs.
    pub fn stepping(&self, walk: f32, round: f32) -> Vec<Xf> {
        let r = &self.rig;
        let (run, long) = Self::gait(walk);
        let mut local = r.sample(self.walk, round * r.clips[self.walk].dur, true);
        let q = r.sample(self.run, round * r.clips[self.run].dur, true);
        for (a, q) in local.iter_mut().zip(&q) {
            *a = Xf {
                t: a.t.lerp(q.t, run),
                r: a.r.slerp(q.r, run),
            };
        }
        self.swing(&mut local, long);
        local
    }

    /// Swings the legs further out of their place at rest.
    fn swing(&self, local: &mut [Xf], long: f32) {
        let rest = &self.rig.clips[self.idle].keys;
        for b in self.rig.ids.upper_leg {
            let (axis, angle) = (rest[b].r.inverse() * local[b].r).to_axis_angle();
            let angle = if angle > PI { angle - TAU } else { angle };
            let k = 1.0 + (LONG_STEPS - 1.0) * long;
            local[b].r = rest[b].r * Quat::from_axis_angle(axis, angle * k);
        }
    }

    /// Metres a round of clip `c` covers: how fast its foot goes back while it is lowest,
    /// which is when it stands on the ground.
    fn measure(&self, c: usize, long: f32) -> f32 {
        let r = &self.rig;
        const N: usize = 60;
        let feet: Vec<Vec3> = (0..=N)
            .map(|k| {
                let mut l = r.sample(c, k as f32 / N as f32 * r.clips[c].dur, true);
                self.swing(&mut l, long);
                r.globals(&l)[r.ids.foot[0]].t * SCALE
            })
            .collect();
        let ground = feet.iter().map(|f| f.y).fold(f32::MAX, f32::min);
        // (the foot goes back under a body that stands still)
        let (mut sum, mut n) = (0.0, 0.0f32);
        for k in 0..N {
            let back = feet[k].z - feet[k + 1].z;
            if back > 0.0 && feet[k].y < ground + 0.012 {
                (sum, n) = (sum + back, n + 1.0);
            }
        }
        (sum / n.max(1.0) * N as f32).max(0.2)
    }
}

/// A character with a body of its own: all there is to say of it here. Another one is its
/// file and a line in `KINDS`.
struct Kind {
    skin: u8,
    file: &'static [u8],
    looks: Looks,
}

/// What of a character cannot be read off its model.
#[derive(Clone, Copy)]
pub struct Looks {
    /// Sleeves and hands of the first-person arms.
    pub arms: ([u8; 3], [u8; 3]),
    /// Lying down: how high over the ground (m), and how far the head is thrown back to
    /// look ahead (radians).
    pub prone: (f32, f32),
}

const PRONE: (f32, f32) = (0.16, 0.45);

/// (the zombie first: it is also the siege's)
const KINDS: [Kind; 5] = [
    Kind {
        skin: toon_shared::skins::ZOMBIE_PLAYER,
        file: include_bytes!("../../../assets/characters/zombie.twc"),
        looks: Looks {
            arms: ([92, 101, 104], [152, 170, 126]),
            prone: PRONE,
        },
    },
    Kind {
        skin: toon_shared::skins::SURVIVOR,
        file: include_bytes!("../../../assets/characters/survivor.twc"),
        looks: Looks {
            arms: ([128, 112, 88], [240, 187, 161]),
            prone: PRONE,
        },
    },
    Kind {
        skin: toon_shared::skins::ROGUE,
        file: include_bytes!("../../../assets/characters/rogue.twc"),
        looks: Looks {
            arms: ([62, 60, 88], [235, 182, 162]),
            // (the purse on the belt would sink into the ground, and the hood stand up
            // over the cover they lie behind)
            prone: (0.2, 0.22),
        },
    },
    Kind {
        skin: toon_shared::skins::CYBER,
        file: include_bytes!("../../../assets/characters/cyber.twc"),
        looks: Looks {
            arms: ([44, 50, 74], [226, 172, 150]),
            prone: PRONE,
        },
    },
    Kind {
        skin: toon_shared::skins::ELECTRO,
        file: include_bytes!("../../../assets/characters/electro.twc"),
        looks: Looks {
            arms: ([36, 72, 118], [196, 146, 92]),
            // (so that the tools on the belt do not sink into the ground)
            prone: (0.2, 0.34),
        },
    },
];

/// The body of a character that has one of its own (any other `skin`: the zombie's).
pub fn body(skin: u8) -> &'static Body {
    let k = KINDS.iter().position(|k| k.skin == skin).unwrap_or(0);
    &bodies()[k]
}

pub fn zombie() -> &'static Body {
    &bodies()[0]
}

/// (in the order of `KINDS`)
fn bodies() -> &'static [Body; KINDS.len()] {
    static BODIES: OnceLock<[Body; KINDS.len()]> = OnceLock::new();
    BODIES.get_or_init(|| {
        let (mut textures, mut models) = (0, 0);
        KINDS.map(|k| {
            let rig = parse_own(k.file, textures, models);
            textures += rig.textures.len();
            models += rig.models.len();
            Body::new(rig, k.looks)
        })
    })
}

impl Body {
    fn new(rig: Rig, looks: Looks) -> Body {
        let find = |n: &str| rig.clips.iter().position(|c| c.name == n);
        let clip = |n: &str| find(n).unwrap_or_else(|| panic!("character: no clip {n}"));
        let model = |n: &str| rig.models.iter().position(|m| m.name == n);
        let mut z = Body {
            idle: clip("Idle"),
            walk: clip("Walk"),
            run: clip("Run"),
            attack: find("Attack").unwrap_or(clip("Idle")),
            hit: clip("Hit"),
            death: clip("Death"),
            falls: 0.0,
            special: clip("IdleSpecial"),
            emote: clip("Emote"),
            victory: clip("Victory"),
            strides: [[1.0; 2]; 2],
            near: model("Near").expect("character: no model"),
            far: model("Far").unwrap_or(0),
            fine: model("Fine").unwrap_or(0),
            extras: (0..rig.models.len())
                .filter(|m| rig.models[*m].parts.iter().all(|p| !p.seen))
                .collect(),
            looks,
            rig,
        };
        let lying = z.rig.globals(&z.rig.sample(z.death, f32::MAX, false));
        z.falls = lying[z.rig.ids.neck].t.z.signum();
        z.strides = [z.walk, z.run].map(|c| [0.0, 1.0].map(|long| z.measure(c, long)));
        z
    }
}

/// Clip numbers (same order as `CLIPS` in the converter).
pub mod clip {
    pub const IDLE: usize = 0;
    pub const WALK: usize = 1;
    pub const RUN: usize = 2;
    pub const NAMES: [&str; 3] = ["Idle", "Walk", "Run"];
}

impl Rig {
    /// Local bone transforms of `clip` at time `t` (seconds).
    pub fn sample(&self, clip: usize, t: f32, looped: bool) -> Vec<Xf> {
        let c = &self.clips[clip];
        let t = if looped {
            t.rem_euclid(c.dur.max(1e-3))
        } else {
            t.clamp(0.0, c.dur)
        };
        let f = t * FPS;
        let i0 = (f.floor() as usize).min(c.frames - 1);
        let i1 = (i0 + 1).min(c.frames - 1);
        let k = f - i0 as f32;
        let nb = self.bones.len();
        (0..nb)
            .map(|b| {
                let a = c.keys[i0 * nb + b];
                let z = c.keys[i1 * nb + b];
                Xf {
                    t: a.t.lerp(z.t, k),
                    r: a.r.slerp(z.r, k),
                }
            })
            .collect()
    }

    /// Model-space bone transforms.
    pub fn globals(&self, local: &[Xf]) -> Vec<Xf> {
        let mut g: Vec<Xf> = Vec::with_capacity(local.len());
        for (i, b) in self.bones.iter().enumerate() {
            let x = match b.parent {
                Some(p) => g[p].mul(local[i]),
                None => local[i],
            };
            g.push(x);
        }
        g
    }

    /// For every vertex of a model: does it hang mostly on one of these bones?
    #[cfg(test)]
    pub fn on_bones(&self, model: usize, names: &[&str]) -> Vec<bool> {
        let md = &self.models[model];
        let on = |v: &Vert| {
            let s = &md.spots[md.sides[v.side as usize].0 as usize];
            let part = |k: usize| {
                let named = names.contains(&self.bones[s.joints[k] as usize].name.as_str());
                f32::from(named) * s.weights[k]
            };
            (0..4).map(part).sum::<f32>() > 0.5
        };
        md.verts.iter().map(on).collect()
    }

    fn parent_rot(&self, g: &[Xf], bone: usize) -> Quat {
        self.bones[bone].parent.map_or(Quat::IDENTITY, |p| g[p].r)
    }

    /// Rotates a bone (and everything below it) by `q`, given in model space.
    pub fn turn(&self, local: &mut [Xf], g: &[Xf], bone: usize, q: Quat) {
        let pr = self.parent_rot(g, bone);
        local[bone].r = (pr.inverse() * q * g[bone].r).normalize();
    }

    /// Moves a bone (and everything below it) to a model-space transform.
    pub fn set_global(&self, local: &mut [Xf], g: &mut Vec<Xf>, bone: usize, x: Xf) {
        let parent = self.bones[bone].parent.map_or(Xf::IDENTITY, |p| g[p]);
        let inv = parent.r.inverse();
        local[bone] = Xf {
            t: inv * (x.t - parent.t),
            r: (inv * x.r).normalize(),
        };
        *g = self.globals(local);
    }

    /// Points a bone (local +Y runs along it) at `target` (model space) with the
    /// smallest turn, keeping its twist.
    pub fn aim(&self, local: &mut [Xf], g: &mut Vec<Xf>, bone: usize, target: Vec3) {
        let cur = g[bone].r * Vec3::Y;
        let dir = (target - g[bone].t).normalize_or_zero();
        if dir == Vec3::ZERO {
            return;
        }
        let q = Quat::from_rotation_arc(cur, dir);
        self.turn(local, g, bone, q);
        *g = self.globals(local);
    }

    /// Two-bone IK: bends `upper`/`lower` so the end of `lower` (the head of its child,
    /// `lower_len` away) reaches `target`; the middle joint bends towards `pole`.
    #[allow(clippy::too_many_arguments)]
    pub fn reach(
        &self,
        local: &mut [Xf],
        g: &mut Vec<Xf>,
        upper: usize,
        lower: usize,
        lower_len: f32,
        target: Vec3,
        pole: Vec3,
    ) {
        let a = local[lower].t.length();
        let b = lower_len;
        let s = g[upper].t;
        let to = target - s;
        let d = to.length().clamp(0.05, (a + b) * 0.999);
        let dir = to.normalize_or_zero();
        if dir == Vec3::ZERO {
            return;
        }
        let cos_a = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
        let side = (pole - dir * pole.dot(dir)).normalize_or_zero();
        let mid = s + dir * (cos_a * a) + side * (1.0 - cos_a * cos_a).sqrt() * a;
        let end = s + dir * d;
        self.aim(local, g, upper, mid);
        self.aim(local, g, lower, end);
    }

    /// Adds a skinned model to `m`. `world` maps model space to the world (scale
    /// included); `colors` gives one colour per material; `outline` is the silhouette
    /// width in metres (0 = none), drawn in `m.ink` or black. `tidy`: only the
    /// character's edge is outlined, not every fold inside it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        m: &mut ToonMesh,
        model: usize,
        g: &[Xf],
        world: Mat4,
        colors: &[[u8; 3]],
        outline: f32,
        light: Light,
        tidy: bool,
        at: Moment,
    ) {
        // (a match for every vertex, not a function pointer: that is not inlined, and made
        // a zombie half as dear again)
        let lit = |c, n| match light {
            Light::Bands => shade(c, n),
            Light::Bold => shade_bold(c, n),
            Light::Soft => shade_soft(c, n),
        };
        let near = m.glow;
        let glowing = |c: [u8; 4], p: Vec3, n: Vec3| match near {
            Some((at, k)) => crate::mesh::glowing(c, p, n, at, k),
            None => c,
        };
        let md = &self.models[model];
        let whole = md.parts.iter().all(|p| p.seen(at));
        let gpu = m.gpu_bones && whole;
        if let (true, Skin::Texture(texture), Light::Bold) = (gpu, md.skin, light) {
            let mut bones = [Vec4::ZERO; 3 * MAX_BONES];
            let all = g.iter().zip(&self.bones);
            for (rows, (x, b)) in bones.as_chunks_mut::<3>().0.iter_mut().zip(all) {
                let t = (world * x.mat() * b.inv_bind).transpose();
                *rows = [t.x_axis, t.y_axis, t.z_axis];
            }
            let ink = m.ink.unwrap_or(crate::mesh::OUTLINE);
            m.posed.push(crate::mesh::Posed {
                shape: md.shape,
                texture,
                bones,
                ink: Vec3::from(ink.map(f32::from)).extend(outline),
                back: if tidy { OUTLINE_BACK } else { 0.0 },
            });
            return;
        }
        SCRATCH.with_borrow_mut(
            |Scratch {
                 bones,
                 spots,
                 sides,
                 idx: some,
                 hull_idx: some_hull,
             }| {
                // (the vertices of what is not seen stay: no triangle needs them)
                let (mut idx, mut hull_idx) = (&md.idx, &md.hull_idx);
                if !whole {
                    some.clear();
                    some_hull.clear();
                    for p in md.parts.iter().filter(|p| p.seen(at)) {
                        some.extend(&md.idx[p.idx.clone()]);
                        some_hull.extend(&md.hull_idx[p.hull.clone()]);
                    }
                    (idx, hull_idx) = (some, some_hull);
                }
                bones.clear();
                bones.extend(
                    g.iter()
                        .zip(&self.bones)
                        .map(|(x, b)| world * x.mat() * b.inv_bind),
                );
                // every spot is skinned once; its blended matrix also turns the normals there
                spots.clear();
                spots.extend(md.spots.iter().map(|v| {
                    let first = bones[v.joints[0] as usize];
                    // (most spots hang on one bone alone)
                    let mm = if v.weights[0] == 1.0 {
                        first
                    } else {
                        let mut mm = first * v.weights[0];
                        for k in 1..4 {
                            if v.weights[k] > 0.0 {
                                mm += bones[v.joints[k] as usize] * v.weights[k];
                            }
                        }
                        mm
                    };
                    (mm, mm.transform_point3(v.p))
                }));
                sides.clear();
                sides.extend(md.sides.iter().map(|&(spot, n)| {
                    let (mm, p) = &spots[spot as usize];
                    let n = mm.transform_vector3(n).normalize_or_zero();
                    (*p, n, glowing(lit(WHITE, n), *p, n))
                }));
                let fill = match md.skin {
                    Skin::Texture(t) => m.skin(t),
                    _ => &mut m.fill,
                };
                fill.add_vertices(
                    idx,
                    md.verts.iter().map(|v| {
                        let (p, n, white) = sides[v.side as usize];
                        let color = match md.skin {
                            Skin::Materials => {
                                let c = colors.get(v.mat as usize).copied();
                                lit(c.unwrap_or([255, 0, 255]), n)
                            }
                            Skin::Vertices => glowing(lit(v.color, n), p, n),
                            Skin::Glow => [v.color[0], v.color[1], v.color[2], 255],
                            Skin::Texture(_) => white,
                        };
                        Vertex {
                            position: p,
                            uv: v.uv,
                            color,
                            // (without a normal there is no shadow on it either)
                            normal: if md.skin == Skin::Glow {
                                Vec4::ZERO
                            } else {
                                n.extend(0.0)
                            },
                        }
                    }),
                );
                if outline > 0.0 && !hull_idx.is_empty() {
                    let ink = m.ink.unwrap_or(crate::mesh::OUTLINE);
                    let ink = [ink[0], ink[1], ink[2], 255];
                    // (told to the shader by a texture place nothing else has)
                    let back = if tidy {
                        vec2(-1.0, OUTLINE_BACK)
                    } else {
                        Vec2::ZERO
                    };
                    m.outline.add_vertices(
                        hull_idx,
                        md.spots.iter().zip(spots.iter()).map(|(v, (mm, p))| {
                            let out = mm.transform_vector3(v.on).normalize_or_zero();
                            Vertex {
                                position: *p + out * (outline * v.ink),
                                uv: back,
                                color: ink,
                                normal: Vec4::ZERO,
                            }
                        }),
                    );
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_load() {
        let r = rig();
        assert_eq!(r.clips.len(), clip::NAMES.len());
        // the two soldiers and every battle royale character
        let pack = (1..toon_shared::skins::count()).filter(|k| !toon_shared::skins::own_body(*k));
        // (and those already replaced, until the last one is and the file goes)
        assert!(r.models.len() >= 2 + pack.clone().count());
        for k in pack {
            let name = toon_shared::skins::model(k).unwrap();
            assert!(r.models.iter().any(|m| m.name == name), "{name} missing");
        }
        // clip bone lengths agree with the bind pose the meshes were skinned in
        let local = r.sample(clip::IDLE, 0.0, true);
        for i in [
            r.ids.lower_arm[0],
            r.ids.fist[1],
            r.ids.lower_leg[0],
            r.ids.neck,
        ] {
            let p = r.bones[i].parent.unwrap();
            let bind = |b: usize| r.bones[b].inv_bind.inverse().w_axis.truncate();
            let len = bind(i).distance(bind(p));
            assert!(
                (len - local[i].t.length()).abs() < 1e-3,
                "{}",
                r.bones[i].name
            );
        }
        for md in &r.models {
            assert!(md.idx.iter().all(|i| (*i as usize) < md.verts.len()));
            assert!(md.sides.iter().all(|s| (s.0 as usize) < md.spots.len()));
            assert!(md.mat("Skin").is_some());
        }
    }

    #[test]
    fn bodies_of_their_own_load() {
        body_loads(zombie(), 3.22);
        body_loads(body(toon_shared::skins::SURVIVOR), 3.28);
        body_loads(body(toon_shared::skins::ROGUE), 3.27);
        body_loads(body(toon_shared::skins::CYBER), 3.27);
        body_loads(body(toon_shared::skins::ELECTRO), 3.26);
        for k in KINDS {
            assert!(toon_shared::skins::own_body(k.skin));
        }
        assert_eq!(textures().len(), 2 * bodies().len());
    }

    /// What the graphics card counts on (`mesh::BEND`): few enough bones, weights that make a whole (the
    /// first is left out), and models numbered as `shapes` lists them.
    #[test]
    fn the_graphics_card_can_bend_them() {
        let bodies = bodies();
        let models = bodies.iter().flat_map(|b| &b.rig.models);
        for (i, (md, [body, hull])) in models.zip(shapes()).enumerate() {
            assert_eq!(md.shape, i, "{}", md.name);
            assert_eq!(body.verts.len(), md.verts.len());
            assert_eq!(hull.verts.len(), md.spots.len());
            for s in &md.spots {
                let sum: f32 = s.weights.iter().map(|w| (w * 255.0).round()).sum();
                assert_eq!(sum, 255.0, "{}: {:?}", md.name, s.weights);
            }
        }
        assert!(bodies.iter().all(|b| b.rig.bones.len() <= MAX_BONES));
    }

    fn body_loads(z: &Body, tall: f32) {
        let tris = |d| z.rig.models[z.model(d)].idx.len() / 3;
        assert!(tris(Detail::Far) <= 1100, "{}", tris(Detail::Far));
        assert!(tris(Detail::Near) <= 4500, "{}", tris(Detail::Near));
        assert!(tris(Detail::Fine) > 2 * tris(Detail::Near));
        for md in z.rig.models.iter().filter(|m| m.parts[0].seen) {
            assert!(md.idx.iter().all(|i| (*i as usize) < md.verts.len()));
            assert!(md.sides.iter().all(|s| (s.0 as usize) < md.spots.len()));
            assert!(md
                .spots
                .iter()
                .all(|s| s.joints.iter().all(|j| (*j as usize) < z.rig.bones.len())));
            // all three are the same character: as tall, feet on the ground
            let y = |f: fn(f32, f32) -> f32, a| md.spots.iter().map(|s| s.p.y).fold(a, f);
            assert!(y(f32::min, 9.0).abs() < 0.05, "{}", md.name);
            assert!((y(f32::max, 0.0) - tall).abs() < 0.1, "{}", md.name);
        }
        // eyes, teeth and nose have no outline, the rest has
        for d in [Detail::Far, Detail::Near, Detail::Fine] {
            let s = &z.rig.models[z.model(d)].spots;
            let bare = s.iter().filter(|s| s.ink == 0.0).count();
            assert!(bare > 0 && bare < s.len() / 8, "{d:?}: {bare}");
        }
    }

    /// A character may have bones that others have not (a backpack, goggles): they load,
    /// move with their parents and change nothing else.
    #[test]
    fn bones_of_its_own() {
        const FILE: &[u8] = include_bytes!("../../../assets/characters/zombie.twc");
        let mut r = Reader { d: FILE, at: 4 };
        let nb = r.u8();
        let mut names = Vec::new();
        for i in 0..nb as usize {
            names.push(r.str());
            r.parent(i);
            r.mat4();
        }
        let mut more = FILE[..r.at].to_vec();
        more[4] += 2;
        for (name, on) in [("Backpack", "Torso"), ("Goggles", "Head")] {
            more.push(name.len() as u8);
            more.extend(name.bytes());
            more.push(names.iter().position(|n| n == on).unwrap() as u8);
            for v in Mat4::IDENTITY.to_cols_array() {
                more.extend(v.to_le_bytes());
            }
        }
        let nc = r.u8();
        more.push(nc);
        for _ in 0..nc {
            let from = r.at;
            r.str();
            r.f32();
            let frames = r.u16() as usize;
            for _ in 0..nb {
                let places = if r.u8() != 0 { frames } else { 1 };
                r.bytes(places * 12 + frames * 8);
            }
            more.extend(&FILE[from..r.at]);
            for _ in 0..2 {
                more.push(0);
                more.extend([0; 12]);
                for _ in 0..frames {
                    more.extend([0, 0, 0, 0, 0, 0, 0xff, 0x7f]);
                }
            }
        }
        more.extend(&FILE[r.at..]);
        let own = parse_own(more.leak(), 0, 0);
        let was = &zombie().rig;
        assert_eq!(own.bones.len(), was.bones.len() + 2);
        let c = zombie().attack;
        let (a, b) = (own.sample(c, 0.3, false), was.sample(c, 0.3, false));
        let (a, b) = (own.globals(&a), was.globals(&b));
        assert_eq!(a[own.ids.fist[1]].t, b[was.ids.fist[1]].t);
        assert_eq!(a[nb as usize].t, a[own.ids.torso].t);
        assert!(own.bones.iter().any(|b| b.name == "Jaw"));
    }

    /// Feet stay where they are put down, and legs do not blur.
    #[test]
    fn feet_do_not_slide() {
        bodies().iter().for_each(feet_stay);
    }

    fn feet_stay(z: &Body) {
        println!("strides {:?}", z.strides);
        // (walking speed is 5.2 m/s; an ordinary zombie goes at 0.86 of it)
        for walk in [0.2, 0.5, 0.86, 1.2] {
            let speed = walk * 5.2;
            let rate = speed / z.stride(walk);
            const N: usize = 240;
            let foot = |k: usize| {
                let l = z.stepping(walk, k as f32 / N as f32);
                z.rig.globals(&l)[z.rig.ids.foot[0]].t * SCALE
            };
            let feet: Vec<Vec3> = (0..=N).map(foot).collect();
            let low = feet.iter().map(|f| f.y).fold(f32::MAX, f32::min);
            // how fast a foot near the ground goes over it
            let slips: Vec<f32> = (0..N)
                .filter(|&k| feet[k].y < low + 0.012 && feet[k].z > feet[k + 1].z)
                .map(|k| speed - (feet[k].z - feet[k + 1].z) * N as f32 * rate)
                .collect();
            let slip = slips.iter().map(|s| s.abs()).sum::<f32>() / slips.len() as f32;
            println!("walk {walk}: {rate:.2} rounds/s, slides at {slip:.2} of {speed:.2} m/s");
            // (the shuffle's own foot speeds up and slows down as it stands, so only starting
            // and stopping zombies slide a little)
            let most = if walk < 0.4 { 0.45 } else { 0.1 };
            assert!(slip < most * speed, "walk {walk}: slides at {slip} m/s");
            assert!(rate < 4.0, "walk {walk}: {rate} rounds a second");
        }
    }

    #[test]
    fn reach_puts_the_hand_on_the_target() {
        let r = rig();
        let ids = &r.ids;
        let mut local = r.sample(clip::IDLE, 0.3, true);
        let mut g = r.globals(&local);
        let s = g[ids.upper_arm[1]].t;
        let target = s + vec3(0.1, -0.4, 0.6);
        let len = local[ids.fist[1]].t.length();
        r.reach(
            &mut local,
            &mut g,
            ids.upper_arm[1],
            ids.lower_arm[1],
            len,
            target,
            Vec3::NEG_Y,
        );
        assert!(g[ids.fist[1]].t.distance(target) < 0.01);
    }
}

//! Immediate-mode mesh building with baked toon lighting, plus the fog/outline materials.
//!
//! Lighting is baked into vertex colours (three flat bands), so the GPU work per pixel is
//! trivial — this keeps the game fast on weak integrated graphics.

use macroquad::miniquad::{
    BlendFactor, BlendState, BlendValue, Comparison, CullFace, Equation, PipelineParams,
};
use macroquad::models::Vertex;
use macroquad::prelude::*;

/// Vertices per submitted chunk (macroquad batches up to its draw-call capacity).
const CHUNK_VERTS: usize = 8000;
/// Indices per chunk: below the draw call's index capacity (36000, set in `main.rs`), or
/// macroquad silently drops the triangles that do not fit.
const CHUNK_INDICES: usize = 30000;

pub const LIGHT_DIR: Vec3 = Vec3::new(0.42, 0.82, 0.38);

/// Toon shading: quantize the diffuse term into three bands.
pub fn shade(c: [u8; 3], n: Vec3) -> [u8; 4] {
    let l = LIGHT_DIR.normalize();
    let d = n.dot(l);
    let k = if d > 0.55 {
        1.0
    } else if d > 0.1 {
        0.84
    } else {
        0.68
    };
    [
        (c[0] as f32 * k).min(255.0) as u8,
        (c[1] as f32 * k).min(255.0) as u8,
        (c[2] as f32 * k).min(255.0) as u8,
        255,
    ]
}

/// A smooth light with deep, bluish shade: the zombies in the game.
pub fn shade_bold(c: [u8; 3], n: Vec3) -> [u8; 4] {
    let wrap = (n.dot(LIGHT_DIR.normalize()) * 0.5 + 0.5).clamp(0.0, 1.0);
    let k = 0.56 + 0.60 * wrap * wrap;
    let sky = [0.90, 0.98, 1.10];
    let f = |i: usize| {
        let v = c[i] as f32 * k * (1.0 + (sky[i] - 1.0) * (1.0 - wrap));
        v.min(255.0) as u8
    };
    [f(0), f(1), f(2), 255]
}

/// The same light without bands, a little from the sky and along the edges: characters
/// shown up close (the lobby).
pub fn shade_soft(c: [u8; 3], n: Vec3) -> [u8; 4] {
    let wrap = (n.dot(LIGHT_DIR.normalize()) * 0.5 + 0.5).clamp(0.0, 1.0);
    // (the lobby's cameras look along +Z)
    let edge = (1.0 - n.z.abs()).powi(4) * n.y.max(0.0);
    let k = 0.55 + 0.5 * wrap * wrap;
    let sky = [0.94, 0.98, 1.08];
    let f = |i: usize| {
        let v = c[i] as f32 * k * (1.0 + (sky[i] - 1.0) * (1.0 - wrap)) + 38.0 * edge;
        v.min(255.0) as u8
    };
    [f(0), f(1), f(2), 255]
}

/// The blue of an electric spark.
pub const SPARK: [u8; 3] = [90, 215, 255];

/// A lit colour with a spark of strength `k` (0 to 1) at `at` shining on it too.
pub fn glowing(c: [u8; 4], p: Vec3, n: Vec3, at: Vec3, k: f32) -> [u8; 4] {
    let to = at - p;
    let d2 = to.length_squared();
    let k = k * (n.dot(to) / d2.sqrt().max(0.01) * 0.6 + 0.4).max(0.0) / (1.0 + 4.0 * d2);
    let mix = |i: usize| (c[i] as f32 * (1.0 - 0.2 * k) + SPARK[i] as f32 * 0.6 * k).min(255.0);
    [mix(0) as u8, mix(1) as u8, mix(2) as u8, c[3]]
}

/// One lit vertex (`flat_color`: unlit and unshadowed, for outlines and glows).
fn vert(p: Vec3, wn: Vec3, color: [u8; 3], alpha: u8, flat_color: bool) -> Vertex {
    let mut col = if flat_color {
        [color[0], color[1], color[2], 255]
    } else {
        shade(color, wn)
    };
    col[3] = alpha;
    Vertex {
        position: p,
        uv: Vec2::ZERO,
        color: col,
        normal: if flat_color {
            Vec4::ZERO
        } else {
            wn.extend(0.0)
        },
    }
}

#[derive(Default, Clone)]
pub struct Chunk {
    pub verts: Vec<Vertex>,
    pub idx: Vec<u16>,
}

/// A growing list of triangle chunks.
#[derive(Default, Clone)]
pub struct MeshBuilder {
    pub chunks: Vec<Chunk>,
    /// The chunks in the graphics card's own buffers, once the mesh is done (`freeze`):
    /// drawing then copies nothing.
    gpu: Option<std::rc::Rc<GpuMesh>>,
}

/// A finished mesh's chunks in the graphics card's buffers: (vertices, indices, index count).
pub struct GpuMesh(Vec<(miniquad::BufferId, miniquad::BufferId, usize)>);

impl Drop for GpuMesh {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // (a draw call gathered this frame may still name the buffers: send it first)
        flush_draws();
        // SAFETY: on the main thread, as for `quad_gl`
        let ctx = unsafe { get_internal_gl() }.quad_context;
        for (v, i, _) in self.0.drain(..) {
            ctx.delete_buffer(v);
            ctx.delete_buffer(i);
        }
    }
}

const BOX_FACES: [(Vec3, [Vec3; 4]); 6] = [
    // normal, 4 corners (CCW seen from outside) in unit cube [-1,1]
    (
        Vec3::X,
        [
            Vec3::new(1.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
        ],
    ),
    (
        Vec3::NEG_X,
        [
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(-1.0, 1.0, 1.0),
            Vec3::new(-1.0, 1.0, -1.0),
        ],
    ),
    (
        Vec3::Y,
        [
            Vec3::new(-1.0, 1.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(1.0, 1.0, -1.0),
            Vec3::new(-1.0, 1.0, -1.0),
        ],
    ),
    (
        Vec3::NEG_Y,
        [
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, -1.0, -1.0),
            Vec3::new(1.0, -1.0, 1.0),
            Vec3::new(-1.0, -1.0, 1.0),
        ],
    ),
    (
        Vec3::Z,
        [
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(-1.0, 1.0, 1.0),
        ],
    ),
    (
        Vec3::NEG_Z,
        [
            Vec3::new(1.0, -1.0, -1.0),
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(-1.0, 1.0, -1.0),
            Vec3::new(1.0, 1.0, -1.0),
        ],
    ),
];

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.gpu = None;
        for c in &mut self.chunks {
            c.verts.clear();
            c.idx.clear();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.iter().all(|c| c.verts.is_empty())
    }

    /// A chunk with room for `n` more vertices (and their indices: generated shapes use at
    /// most 3 per vertex).
    fn chunk_for(&mut self, n: usize) -> &mut Chunk {
        self.chunk_with(n, n * 3)
    }

    fn chunk_with(&mut self, n: usize, ni: usize) -> &mut Chunk {
        self.gpu = None;
        let need_new = match self
            .chunks
            .iter()
            .position(|c| c.verts.len() + n <= CHUNK_VERTS && c.idx.len() + ni <= CHUNK_INDICES)
        {
            Some(i) => return &mut self.chunks[i],
            None => true,
        };
        if need_new {
            self.chunks.push(Chunk::default());
        }
        self.chunks.last_mut().unwrap()
    }

    /// Box with transform `m` (applied to a cube with half extents `half`).
    pub fn add_box(&mut self, m: &Mat4, half: Vec3, color: [u8; 3]) {
        self.add_box_ex(m, half, color, 255, false);
    }

    /// `flat_color`: skip lighting (outlines, glowing things).
    pub fn add_box_ex(
        &mut self,
        m: &Mat4,
        half: Vec3,
        color: [u8; 3],
        alpha: u8,
        flat_color: bool,
    ) {
        self.add_box_full(m, half, color, alpha, flat_color, (0, 1.0));
    }

    /// Box with a detail texture `(tile, metres per repeat)` (see `textures.rs`).
    pub fn add_box_full(
        &mut self,
        m: &Mat4,
        half: Vec3,
        color: [u8; 3],
        alpha: u8,
        flat_color: bool,
        detail: (u8, f32),
    ) {
        let uv = vec2(detail.0 as f32, detail.1);
        let c = self.chunk_for(24);
        for (n, corners) in BOX_FACES.iter() {
            let wn = m.transform_vector3(*n).normalize_or_zero();
            let mut col = if flat_color {
                [color[0], color[1], color[2], 255]
            } else {
                shade(color, wn)
            };
            col[3] = alpha;
            let base = c.verts.len() as u16;
            // flat-coloured things (outlines, glows) never receive sun shadows
            let normal = if flat_color {
                Vec4::ZERO
            } else {
                wn.extend(0.0)
            };
            for k in corners {
                let p = m.transform_point3(*k * half);
                c.verts.push(Vertex {
                    position: p,
                    uv,
                    color: col,
                    normal,
                });
            }
            c.idx
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// A level outline box: flat-coloured, each corner remembering which way is "out"
    /// (in its normal), so the shader can widen far-away outlines to stay a pixel or so
    /// thick instead of breaking up into dashes.
    pub fn add_outline_box(&mut self, center: Vec3, half: Vec3, color: [u8; 3]) {
        let c = self.chunk_for(24);
        for (_, corners) in BOX_FACES.iter() {
            let base = c.verts.len() as u16;
            for k in corners {
                c.verts.push(Vertex {
                    position: center + *k * half,
                    uv: Vec2::ZERO,
                    color: [color[0], color[1], color[2], 255],
                    normal: k.extend(0.0),
                });
            }
            c.idx
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// Axis-aligned box from min/max (static level geometry).
    pub fn add_aabb(&mut self, min: Vec3, max: Vec3, color: [u8; 3], detail: (u8, f32)) {
        let m = Mat4::from_translation((min + max) * 0.5);
        self.add_box_full(&m, (max - min) * 0.5, color, 255, false, detail);
    }

    /// Low-poly UV sphere (ellipsoid via `m`).
    pub fn add_sphere(&mut self, m: &Mat4, r: f32, color: [u8; 3], seg: u32, rings: u32) {
        self.add_sphere_ex(m, r, color, seg, rings, 255, false);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_sphere_ex(
        &mut self,
        m: &Mat4,
        r: f32,
        color: [u8; 3],
        seg: u32,
        rings: u32,
        alpha: u8,
        flat_color: bool,
    ) {
        self.sphere_impl(m, r, color, seg, rings, alpha, flat_color);
    }

    #[allow(clippy::too_many_arguments)]
    fn sphere_impl(
        &mut self,
        m: &Mat4,
        r: f32,
        color: [u8; 3],
        seg: u32,
        rings: u32,
        alpha: u8,
        flat_color: bool,
    ) {
        let n_verts = ((seg + 1) * (rings + 1)) as usize;
        let c = self.chunk_for(n_verts);
        let base = c.verts.len() as u16;
        for j in 0..=rings {
            let phi = j as f32 / rings as f32 * std::f32::consts::PI;
            for i in 0..=seg {
                let th = i as f32 / seg as f32 * std::f32::consts::TAU;
                let n = Vec3::new(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
                let p = m.transform_point3(n * r);
                let wn = m.transform_vector3(n).normalize_or_zero();
                c.verts.push(vert(p, wn, color, alpha, flat_color));
            }
        }
        for j in 0..rings {
            for i in 0..seg {
                let a = base + (j * (seg + 1) + i) as u16;
                let b = a + (seg + 1) as u16;
                // CCW from outside
                c.idx.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
            }
        }
    }

    /// Box with rounded edges and corners (radius `r`), `n` subdivisions per face.
    #[allow(clippy::too_many_arguments)]
    pub fn add_rounded_box_ex(
        &mut self,
        m: &Mat4,
        half: Vec3,
        r: f32,
        color: [u8; 3],
        alpha: u8,
        flat_color: bool,
        n: u32,
    ) {
        self.rounded_impl(m, half, r, color, alpha, flat_color, n);
    }

    #[allow(clippy::too_many_arguments)]
    fn rounded_impl(
        &mut self,
        m: &Mat4,
        half: Vec3,
        r: f32,
        color: [u8; 3],
        alpha: u8,
        flat_color: bool,
        n: u32,
    ) {
        let n = n.max(1);
        let r = r.min(half.min_element()).max(0.0);
        let inner = half - Vec3::splat(r);
        let verts = 6 * ((n + 1) * (n + 1)) as usize;
        let c = self.chunk_for(verts);
        // more vertices near the edges, where the surface curves
        let warp = |t: f32| (((t * 2.0 - 1.0) * std::f32::consts::FRAC_PI_2).sin() + 1.0) * 0.5;
        for (fnorm, corners) in BOX_FACES.iter() {
            let base = c.verts.len() as u16;
            for j in 0..=n {
                let v = warp(j as f32 / n as f32);
                for i in 0..=n {
                    let u = warp(i as f32 / n as f32);
                    let a = corners[0].lerp(corners[1], u);
                    let b = corners[3].lerp(corners[2], u);
                    let q = a.lerp(b, v) * half;
                    let core = q.clamp(-inner, inner);
                    let d = q - core;
                    let dir = if d.length_squared() > 1e-10 {
                        d.normalize()
                    } else {
                        *fnorm
                    };
                    let p = m.transform_point3(core + dir * r);
                    let wn = m.transform_vector3(dir).normalize_or_zero();
                    c.verts.push(vert(p, wn, color, alpha, flat_color));
                }
            }
            let row = (n + 1) as u16;
            for j in 0..n as u16 {
                for i in 0..n as u16 {
                    let a = base + j * row + i;
                    let b = a + row;
                    c.idx.extend_from_slice(&[a, a + 1, b + 1, a, b + 1, b]);
                }
            }
        }
    }

    /// Flat quad (decals, shadows, sprites). Corners in order. Unlit and unshadowed.
    pub fn add_quad(&mut self, p: [Vec3; 4], color: [u8; 4]) {
        self.add_quad_ex(p, color, Vec3::ZERO, (0, 1.0));
    }

    /// Quad with a normal (receives sun shadows) and a detail texture.
    pub fn add_quad_ex(&mut self, p: [Vec3; 4], color: [u8; 4], n: Vec3, detail: (u8, f32)) {
        let c = self.chunk_for(4);
        let base = c.verts.len() as u16;
        for v in p {
            c.verts.push(Vertex {
                position: v,
                uv: vec2(detail.0 as f32, detail.1),
                color,
                normal: n.extend(0.0),
            });
        }
        c.idx
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Adds ready-made vertices and triangles (skinned characters), split across chunks
    /// when they do not fit into one.
    pub fn add_indexed(&mut self, verts: &[Vertex], idx: &[u16]) {
        if verts.len() <= CHUNK_VERTS && idx.len() <= CHUNK_INDICES {
            let c = self.chunk_with(verts.len(), idx.len());
            let base = c.verts.len() as u16;
            c.verts.extend_from_slice(verts);
            c.idx.extend(idx.iter().map(|i| base + i));
            return;
        }
        let mut remap = vec![u16::MAX; verts.len()];
        self.gpu = None;
        self.chunks.push(Chunk::default());
        for tri in idx.as_chunks::<3>().0 {
            let last = self.chunks.last().unwrap();
            if last.verts.len() + 3 > CHUNK_VERTS || last.idx.len() + 3 > CHUNK_INDICES {
                self.chunks.push(Chunk::default());
                remap.fill(u16::MAX);
            }
            let c = self.chunks.last_mut().unwrap();
            for &i in tri {
                let r = &mut remap[i as usize];
                if *r == u16::MAX {
                    *r = c.verts.len() as u16;
                    c.verts.push(verts[i as usize]);
                }
                c.idx.push(*r);
            }
        }
    }

    /// `add_indexed` straight into the chunk, for a mesh made on the spot.
    pub fn add_vertices(&mut self, idx: &[u16], verts: impl ExactSizeIterator<Item = Vertex>) {
        if verts.len() <= CHUNK_VERTS && idx.len() <= CHUNK_INDICES {
            let c = self.chunk_with(verts.len(), idx.len());
            let base = c.verts.len() as u16;
            c.verts.extend(verts);
            c.idx.extend(idx.iter().map(|i| base + i));
        } else {
            let verts: Vec<Vertex> = verts.collect();
            self.add_indexed(&verts, idx);
        }
    }

    /// All of `other`, moved by `by`.
    pub fn add_moved(&mut self, other: &MeshBuilder, by: Vec3) {
        for ch in other.chunks.iter().filter(|c| !c.verts.is_empty()) {
            self.add_vertices(
                &ch.idx,
                ch.verts.iter().map(|v| Vertex {
                    position: v.position + by,
                    ..*v
                }),
            );
        }
    }

    /// Submits all chunks with the currently bound material.
    pub fn draw(&self) {
        self.draw_tex(None);
    }

    /// Puts the finished mesh into the graphics card's own buffers: from now on drawing it
    /// sends nothing (a level's static geometry; changing the mesh later drops them).
    #[allow(unsafe_code)]
    pub fn freeze(&mut self) {
        use miniquad::{BufferSource, BufferType, BufferUsage};
        // SAFETY: on the main thread, as for `quad_gl`
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let parts = self
            .chunks
            .iter()
            .filter(|c| !c.idx.is_empty())
            .map(|c| {
                let v = ctx.new_buffer(
                    BufferType::VertexBuffer,
                    BufferUsage::Immutable,
                    BufferSource::slice(&c.verts),
                );
                let i = ctx.new_buffer(
                    BufferType::IndexBuffer,
                    BufferUsage::Immutable,
                    BufferSource::slice(&c.idx),
                );
                (v, i, c.idx.len())
            })
            .collect();
        self.gpu = Some(std::rc::Rc::new(GpuMesh(parts)));
    }

    /// Submits all chunks with `tex` bound as the shader's `Texture` (detail atlas).
    pub fn draw_tex(&self, tex: Option<&Texture2D>) {
        let gl = quad_gl();
        gl.texture(tex);
        gl.draw_mode(DrawMode::Triangles);
        if let Some(g) = &self.gpu {
            for &(v, i, n) in &g.0 {
                gl.static_geometry(v, i, n);
            }
            return;
        }
        for c in &self.chunks {
            if !c.verts.is_empty() {
                gl.geometry(&c.verts, &c.idx);
            }
        }
    }
}

/// Both the coloured mesh and its black inverted-hull outline.
#[derive(Default, Clone)]
pub struct ToonMesh {
    pub fill: MeshBuilder,
    pub outline: MeshBuilder,
    /// Flat ground paint (roads, pads), a few millimetres over its own height (paint over
    /// paint lies a little higher in the map itself).
    pub decals: MeshBuilder,
    /// Characters with a texture, by its number (`character::textures`).
    pub skins: Vec<(usize, MeshBuilder)>,
    /// Characters the graphics card bends itself, where `gpu_bones` asks for it.
    pub posed: Vec<Posed>,
    pub gpu_bones: bool,
    /// Level of detail for spheres (1 = coarse … 5+ = smooth).
    pub detail: u32,
    /// Outline colour override (characters get a team-coloured silhouette).
    pub ink: Option<[u8; 3]>,
    /// A spark by the character being drawn: where, and how strong (0 to 1).
    pub glow: Option<(Vec3, f32)>,
}

pub const OUTLINE: [u8; 3] = [24, 22, 30];

/// (`--bones cpu`) leave the graphics card out of bending characters.
pub static CPU_BONES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// A character for the graphics card to bend: which model, and where its bones are.
#[derive(Clone)]
pub struct Posed {
    /// Number in `character::shapes`.
    pub shape: usize,
    /// Number in `character::textures`.
    pub texture: usize,
    /// Three rows of a matrix for every bone: from the model standing still to the world.
    pub bones: [Vec4; 3 * crate::character::MAX_BONES],
    /// The outline's colour (0 to 255) and width (m, 0 = none).
    pub ink: Vec4,
    /// How far behind the character its outline is drawn (m).
    pub back: f32,
}

/// A place in a character's texture as the shader is told it: apart from the detail tiles
/// (from 1 up) and outlines (-1).
pub fn skin_uv(uv: Vec2) -> Vec2 {
    vec2(-2.0 - uv.x, uv.y)
}

/// A picture for characters, with smaller copies of it for the distance (mipmaps), which
/// macroquad's own textures have not: without them its details glitter as they move.
#[allow(unsafe_code)]
fn skin_texture(png: &[u8]) -> Texture2D {
    use miniquad::{MipmapFilterMode, TextureParams};
    let img = Image::from_file_with_format(png, Some(ImageFormat::Png)).expect("character texture");
    // SAFETY: on the main thread, as for `quad_gl`
    let ctx = unsafe { get_internal_gl() }.quad_context;
    let id = ctx.new_texture_from_data_and_format(
        &img.bytes,
        TextureParams {
            width: img.width as u32,
            height: img.height as u32,
            mipmap_filter: MipmapFilterMode::Linear,
            allocate_mipmaps: true,
            ..Default::default()
        },
    );
    ctx.texture_generate_mipmaps(id);
    Texture2D::from_miniquad_texture(id)
}

/// The thin light outline round what the use key would take (half see-through).
pub const TARGET_INK: [u8; 4] = [255, 246, 214, 165];

impl ToonMesh {
    /// This mesh as what the use key would take: into `m` as ever, and one more outline
    /// just round its own, thin, light and half see-through, into `ring` (drawn after
    /// `m`, whatever the outline setting; tested against depth like any outline, so it
    /// shows only where the thing itself does, never through a wall). It is as wide on
    /// the screen whatever the distance: `per_m` metres for every metre from `eye`.
    pub fn glow_into(
        &self,
        m: &mut ToonMesh,
        ring: &mut MeshBuilder,
        ink: [u8; 4],
        eye: Vec3,
        per_m: f32,
    ) {
        for ch in &self.fill.chunks {
            m.fill.add_indexed(&ch.verts, &ch.idx);
        }
        for ch in &self.decals.chunks {
            m.decals.add_indexed(&ch.verts, &ch.idx);
        }
        for ch in &self.outline.chunks {
            m.outline.add_indexed(&ch.verts, &ch.idx);
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for ch in &self.outline.chunks {
            for v in &ch.verts {
                lo = lo.min(v.position);
                hi = hi.max(v.position);
            }
        }
        if lo.x > hi.x {
            return;
        }
        // the hull grown by `band` on every side, whatever the thing's size
        let c = (lo + hi) * 0.5;
        let band = (eye.distance(c) * per_m).max(0.002);
        let s = Vec3::ONE + Vec3::splat(2.0 * band) / (hi - lo).max(Vec3::splat(0.05));
        for ch in &self.outline.chunks {
            let verts: Vec<Vertex> = ch
                .verts
                .iter()
                .map(|v| Vertex {
                    position: c + (v.position - c) * s,
                    color: ink,
                    ..*v
                })
                .collect();
            ring.add_indexed(&verts, &ch.idx);
        }
    }

    pub fn new() -> Self {
        Self::default()
    }
    /// All three parts into the graphics card's own buffers (`MeshBuilder::freeze`).
    pub fn freeze(&mut self) {
        self.fill.freeze();
        self.outline.freeze();
        self.decals.freeze();
    }
    pub fn clear(&mut self) {
        self.fill.clear();
        self.outline.clear();
        self.decals.clear();
        self.posed.clear();
        for (_, m) in &mut self.skins {
            m.clear();
        }
    }
    /// The part that wears a character's texture number `t`.
    pub fn skin(&mut self, t: usize) -> &mut MeshBuilder {
        let at = self.skins.iter().position(|s| s.0 == t);
        let at = at.unwrap_or_else(|| {
            self.skins.push((t, MeshBuilder::new()));
            self.skins.len() - 1
        });
        &mut self.skins[at].1
    }
    /// All of `other`, moved by `by`.
    pub fn add_moved(&mut self, other: &ToonMesh, by: Vec3) {
        self.fill.add_moved(&other.fill, by);
        self.outline.add_moved(&other.outline, by);
        self.decals.add_moved(&other.decals, by);
        for (t, m) in &other.skins {
            self.skin(*t).add_moved(m, by);
        }
    }
    /// Box plus outline of width `w` (0 = no outline).
    pub fn boxed(&mut self, m: &Mat4, half: Vec3, color: [u8; 3], w: f32) {
        self.fill.add_box(m, half, color);
        if w > 0.0 {
            self.outline.add_box_ex(
                m,
                half + Vec3::splat(w),
                self.ink.unwrap_or(OUTLINE),
                255,
                true,
            );
        }
    }
    /// Rounded box plus outline. `n` = subdivisions per face (level of detail).
    pub fn rounded(&mut self, m: &Mat4, half: Vec3, r: f32, color: [u8; 3], w: f32, n: u32) {
        self.fill
            .add_rounded_box_ex(m, half, r, color, 255, false, n);
        if w > 0.0 {
            self.outline.add_rounded_box_ex(
                m,
                half + Vec3::splat(w),
                r + w,
                self.ink.unwrap_or(OUTLINE),
                255,
                true,
                n.min(3),
            );
        }
    }
    /// Level of detail for spheres.
    fn lod(&self) -> u32 {
        if self.detail == 0 {
            5
        } else {
            self.detail
        }
    }
    pub fn sphere(&mut self, m: &Mat4, r: f32, color: [u8; 3], w: f32) {
        let (seg, rings) = match self.lod() {
            5.. => (10, 7),
            3 | 4 => (8, 5),
            _ => (6, 4),
        };
        self.fill.add_sphere(m, r, color, seg, rings);
        // tiny far-away bits don't need outlines
        if w > 0.0 && (self.lod() > 2 || r > 0.07) {
            self.outline.add_sphere_ex(
                m,
                r + w,
                self.ink.unwrap_or(OUTLINE),
                seg,
                rings,
                255,
                true,
            );
        }
    }
}

pub struct Materials {
    pub world: Material,
    pub outline: Material,
    /// Unlit, blended (particles, glows, shadows). Note: miniquad's GL backend turns the
    /// depth *test* off together with depth writes, so this must keep depth writes on —
    /// otherwise muzzle flashes and tracers would be visible through walls.
    pub fx: Material,
    /// Writes packed depth for the sun's shadow map.
    pub depth: Material,
    /// Allies seen through walls: drawn only behind what is nearer (depth test
    /// "greater"), blended, writing no depth.
    pub xray: Material,
    /// Rivers, lakes and the sea.
    pub water: Material,
    /// Colour grading of the finished picture.
    pub post: Material,
    /// Detail texture atlas (see `textures.rs`).
    pub atlas: Texture2D,
    white: Texture2D,
    /// The characters' own textures (`character::textures`).
    skins: Vec<Texture2D>,
    /// `world` and `outline` for characters the graphics card bends (`Posed`), and their
    /// models in its buffers: body and outline. None: the processor bends them.
    bent: Option<Bent>,
}

struct Bent {
    body: Material,
    hull: Material,
    shapes: Vec<[MeshBuilder; 2]>,
}

/// Goes before `main` of `VS`: works out what a vertex would be had the processor bent the
/// character (`Rig::draw`, `shade_bold`), and hands it on under the attributes' names.
/// A vertex here carries its bones in the colour, and three weights of 8 bits in the
/// normal's w.
const BEND: &str = r#"
uniform vec4 Bones[BONES];
// the outline's colour and width (negative: this is the body)
uniform vec4 Ink;
// how far behind the character its outline is drawn
uniform float Back;
vec3 bentPos;
vec2 bentUv;
vec4 bentColor;
vec4 bentNormal;
void bend() {
    float w1 = mod(normal.w, 256.0);
    float w2 = mod(floor(normal.w / 256.0), 256.0);
    float w3 = floor(normal.w / 65536.0);
    vec4 w = vec4(255.0 - w1 - w2 - w3, w1, w2, w3) / 255.0;
    ivec4 b = ivec4(color0 + 0.5) * 3;
    vec4 x = Bones[b.x] * w.x + Bones[b.y] * w.y + Bones[b.z] * w.z + Bones[b.w] * w.w;
    vec4 y = Bones[b.x + 1] * w.x + Bones[b.y + 1] * w.y + Bones[b.z + 1] * w.z
        + Bones[b.w + 1] * w.w;
    vec4 z = Bones[b.x + 2] * w.x + Bones[b.y + 2] * w.y + Bones[b.z + 2] * w.z
        + Bones[b.w + 2] * w.w;
    vec4 p = vec4(position, 1.0);
    bentPos = vec3(dot(x, p), dot(y, p), dot(z, p));
    vec3 n = vec3(dot(x.xyz, normal.xyz), dot(y.xyz, normal.xyz), dot(z.xyz, normal.xyz));
    n /= max(length(n), 0.000001);
    if (Ink.w >= 0.0) {
        bentPos += n * (Ink.w * texcoord.x);
        bentUv = Back > 0.0 ? vec2(-1.0, Back) : vec2(0.0);
        bentColor = vec4(Ink.rgb, 255.0);
        bentNormal = vec4(0.0);
        return;
    }
    float wrap = clamp(dot(n, SunDir) * 0.5 + 0.5, 0.0, 1.0);
    vec3 lit = 220.0 * (0.56 + 0.60 * wrap * wrap)
        * (1.0 + vec3(-0.10, -0.02, 0.10) * (1.0 - wrap));
    bentUv = texcoord;
    bentColor = vec4(floor(min(lit, 255.0)), 255.0);
    bentNormal = vec4(n, 0.0);
}
#define position bentPos
#define texcoord bentUv
#define color0 bentColor
#define normal bentNormal
void main() {
    bend();
"#;

const VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying lowp vec4 color;
varying highp float fogd;
varying highp vec3 vWorld;
varying mediump vec3 vN;
varying highp vec2 vTile;
varying highp vec3 vShadow;
// x: how much thinner the haze is here (high above the camera), y: time, z: how much
// this point lies towards the sun as seen from the camera (water glints there)
varying mediump vec3 vMisc;
uniform mat4 Model;
uniform mat4 Projection;
uniform vec3 CamPos;
uniform vec3 SunDir;
uniform mat4 SunMatrix;
uniform vec4 Params;
// x: how far along the normal the shadow lookup moves (about a shadow-map texel),
// y: time in seconds (leaves in the wind, water)
uniform vec2 Extra;
// pushes vertices this far away from the camera (the level's outlines: where two walls
// meet, an outline pokes out in front of the neighbour and draws a seam line)
uniform float Push;
// level outlines: how much wider per metre of distance (keeps them about a pixel thick)
uniform float Grow;
void main() {
    vec4 wp = Model * vec4(position, 1.0);
    if (normal.w > 0.5) {
        // leaves in the wind: the whole crown leans a little, each one in its own time
        float t = Extra.y;
        wp.x += sin(t * 1.6 + wp.x * 0.35 + wp.z * 0.27) * 0.07;
        wp.z += cos(t * 1.3 + wp.x * 0.21 + wp.z * 0.4) * 0.05;
        if (normal.w > 1.5) {
            // tips of grass: far away they sink into the ground instead of popping out
            float far = clamp((length(wp.xyz - CamPos) - 42.0) / 14.0, 0.0, 1.0);
            wp.y -= texcoord.y * far;
        }
    }
    // (only where it is drawn: its light, shadow and fog stay those of where it lies)
    vec3 nearer = vec3(0.0);
    if (normal.w < -0.5) {
        // paint on the ground (roads, pavements, pads): drawn a little nearer along the
        // line of sight, more the farther it is, so it stays on the screen where it is
        // but always wins over the ground under it, and over paint lower down (-w is its
        // layer), however few depth bits the GPU has
        vec3 to = wp.xyz - CamPos;
        float d = length(to);
        nearer = -to / max(d, 0.001) * min(d * d * 0.0004 * (-normal.w), d * 0.3);
    }
    if (texcoord.x < -0.5 && texcoord.x > -1.5) {
        // a character's outline moved back along the line of sight: it stays where it is on
        // the screen but no longer pokes out through a nose, a mouth or a fold of clothes
        wp.xyz += normalize(wp.xyz - CamPos) * texcoord.y;
    }
    if (Push > 0.0) {
        float d = length(wp.xyz - CamPos);
        wp.xyz += normal.xyz * (Grow * d);
        wp.xyz += normalize(wp.xyz - CamPos) * (Push + Grow * 2.0 * d);
    }
    gl_Position = Projection * (wp + vec4(nearer, 0.0));
    color = color0 / 255.0;
    fogd = length(wp.xyz - CamPos);
    vWorld = wp.xyz;
    vN = normal.xyz;
    vTile = texcoord;
    // offset along the normal so surfaces don't shadow themselves
    vec4 sp = SunMatrix * vec4(wp.xyz + normal.xyz * Extra.x, 1.0);
    vShadow = sp.xyz * 0.5 + 0.5;
    vec2 to = wp.xz - CamPos.xz;
    vMisc = vec3(
        clamp((wp.y - CamPos.y - 4.0) / 90.0, 0.0, 1.0),
        Extra.y,
        max(dot(to / (length(to) + 0.001), SunDir.xz / (length(SunDir.xz) + 0.001)), 0.0)
    );
}
"#;

const FS: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying lowp vec4 color;
varying highp float fogd;
varying highp vec3 vWorld;
varying mediump vec3 vN;
varying highp vec2 vTile;
varying highp vec3 vShadow;
varying mediump vec3 vMisc;
uniform sampler2D Texture;
uniform sampler2D ShadowMap;
uniform vec4 FogColor;
uniform vec2 FogRange;
uniform vec3 SunDir;
// x: shadows on, y: textures on, z: shadow texel size, w: depth bias
uniform vec4 Params;
uniform vec3 Tint;
// outlines fade out between these distances (x >= y: never)
uniform vec2 Fade;

float occluder(vec2 uv) {
    vec4 c = texture2D(ShadowMap, uv);
    return c.r + c.g / 255.0;
}

void main() {
    vec3 col = color.rgb;
    if (vTile.x < -1.5) {
        // a character's own texture (`skin_uv`)
        col *= texture2D(Texture, vec2(-2.0 - vTile.x, vTile.y)).rgb;
    } else if (vTile.x > 0.5 && Params.y > 0.5) {
        // triplanar detail texture from the 4x4 atlas, faded out with distance
        vec3 an = abs(vN);
        vec2 p = an.y > an.x && an.y > an.z ? vWorld.xz : (an.x > an.z ? vWorld.zy : vWorld.xy);
        p = p / vTile.y;
        float t = floor(vTile.x + 0.5) - 1.0;
        vec2 cell = vec2(mod(t, 4.0), floor(t / 4.0));
        vec2 uv = (cell + 0.02 + fract(p) * 0.96) * 0.25;
        float d = texture2D(Texture, uv).r;
        float fade = 1.0 - clamp((fogd - 25.0) / 50.0, 0.0, 1.0);
        col *= mix(1.0, 0.55 + d * 0.9, fade);
    }
    float ndl = dot(vN, SunDir);
    if (Params.x > 0.5 && ndl > 0.08) {
        float lit = 1.0;
        if (vShadow.x > 0.0 && vShadow.x < 1.0 && vShadow.y > 0.0 && vShadow.y < 1.0) {
            // walls the sun only grazes need a bigger margin, or the shadow map's texels
            // show up on them as stripes
            float slope = sqrt(max(1.0 - ndl * ndl, 0.0)) / max(ndl, 0.1);
            float z = vShadow.z - Params.w * (1.0 + min(slope, 6.0));
            float s = Params.z;
            lit = step(z, occluder(vShadow.xy));
            lit += step(z, occluder(vShadow.xy + vec2(s, 0.0)));
            lit += step(z, occluder(vShadow.xy - vec2(s, 0.0)));
            lit += step(z, occluder(vShadow.xy + vec2(0.0, s)));
            lit += step(z, occluder(vShadow.xy - vec2(0.0, s)));
            lit *= 0.2;
        }
        // cool, bluish toon shade (sun-facing faces drop more, like the baked bands)
        vec3 shade = ndl > 0.55 ? vec3(0.66, 0.69, 0.84) : vec3(0.8, 0.82, 0.93);
        // (and a touch of warmth where the sun does reach)
        col *= mix(shade, vec3(1.04, 1.0, 0.94), lit);
    }
    col *= Tint;
    float f = clamp((fogd - FogRange.x) / (FogRange.y - FogRange.x), 0.0, 1.0);
    // the haze lies low: hilltops and roofs above the eye stand clearer
    f *= 1.0 - 0.4 * vMisc.x;
    float a = color.a;
    if (Fade.y > Fade.x) {
        // thin far-away outlines would break into flickering dashes
        a *= clamp((Fade.y - fogd) / (Fade.y - Fade.x), 0.0, 1.0);
        if (a < 0.02) discard;
    }
    gl_FragColor = vec4(mix(col, FogColor.rgb, f), a);
}
"#;

const DEPTH_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
}
"#;

/// Allies through walls: their models in one flat colour (the vertex colour), only where
/// something stands in front of them (`Materials::xray`).
const XRAY_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    color = color0 / 255.0;
    gl_Position = Projection * Model * vec4(position, 1.0);
}
"#;

const XRAY_FS: &str = r#"#version 100
varying lowp vec4 color;
void main() {
    gl_FragColor = color;
}
"#;

const DEPTH_FS: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
void main() {
    // 16-bit depth packed into red (high) and green (low)
    float d = gl_FragCoord.z;
    float hi = floor(d * 255.0) / 255.0;
    gl_FragColor = vec4(hi, (d - hi) * 255.0, 0.0, 1.0);
}
"#;

/// Water: ripples that move, glints towards the sun, foam along the shore. The vertex
/// colour is the water's own (lighter in the shallows), `texcoord.x` how close the shore is.
const WATER_FS: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying lowp vec4 color;
varying highp float fogd;
varying highp vec3 vWorld;
varying highp vec2 vTile;
varying mediump vec3 vMisc;
uniform vec4 FogColor;
uniform vec2 FogRange;
uniform vec3 Tint;
void main() {
    float t = vMisc.y;
    vec2 p = vWorld.xz;
    float w1 = sin(p.x * 0.9 + t * 1.3) * sin(p.y * 0.7 - t * 1.1);
    float w2 = sin((p.x + p.y) * 2.3 + t * 2.1);
    float w3 = sin(p.x * 5.1 - t * 2.7) * sin(p.y * 4.3 + t * 2.3);
    float ripple = w1 * 0.55 + w2 * 0.3 + w3 * 0.15;
    // (far away the ripples are smaller than a pixel: they would only shimmer)
    float near = 1.0 - clamp((fogd - 40.0) / 120.0, 0.0, 1.0);
    vec3 col = color.rgb * (1.0 + ripple * 0.07 * near);
    // toon glints: hard little highlights on the crests, on the sunny side
    float glint = step(0.72, ripple) * vMisc.z * vMisc.z * near;
    col += vec3(0.5, 0.48, 0.4) * glint;
    // foam: a white line that breathes in and out along the shore
    float shore = vTile.x + 0.13 * sin(t * 1.4 + p.x * 1.7 + p.y * 1.3) - 0.1;
    float foam = step(0.62, shore) * (0.55 + 0.45 * step(0.0, w2));
    col = mix(col, vec3(0.96, 0.98, 1.0), foam * 0.85);
    float a = mix(color.a, 0.95, foam);
    col *= Tint;
    float f = clamp((fogd - FogRange.x) / (FogRange.y - FogRange.x), 0.0, 1.0);
    gl_FragColor = vec4(mix(col, FogColor.rgb, f), a);
}
"#;

/// The finished 3D picture on its way to the screen: a little more contrast and colour,
/// warm lights and cool shadows, darker corners.
const POST_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying mediump vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

const POST_FS: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying mediump vec2 uv;
uniform sampler2D Texture;
// x: contrast curve, y: saturation, z: vignette, w: warm/cool split
uniform vec4 Grade;
// xy: size of a pixel of the picture, z: smooth jagged edges (FXAA), w: glow strength
uniform vec4 Fx;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

void main() {
    vec3 c = texture2D(Texture, uv).rgb;
    if (Fx.z > 0.5) {
        // a small FXAA: where the brightness jumps, blend along the edge
        vec3 nw = texture2D(Texture, uv + vec2(-1.0, -1.0) * Fx.xy).rgb;
        vec3 ne = texture2D(Texture, uv + vec2(1.0, -1.0) * Fx.xy).rgb;
        vec3 sw = texture2D(Texture, uv + vec2(-1.0, 1.0) * Fx.xy).rgb;
        vec3 se = texture2D(Texture, uv + vec2(1.0, 1.0) * Fx.xy).rgb;
        float lnw = luma(nw), lne = luma(ne), lsw = luma(sw), lse = luma(se), lm = luma(c);
        float lmin = min(lm, min(min(lnw, lne), min(lsw, lse)));
        float lmax = max(lm, max(max(lnw, lne), max(lsw, lse)));
        vec2 dir = vec2(-((lnw + lne) - (lsw + lse)), (lnw + lsw) - (lne + lse));
        float reduce = max((lnw + lne + lsw + lse) * 0.03125, 0.0078125);
        float inv = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
        dir = clamp(dir * inv, vec2(-8.0), vec2(8.0)) * Fx.xy;
        vec3 a = 0.5 * (texture2D(Texture, uv + dir * (1.0 / 3.0 - 0.5)).rgb
            + texture2D(Texture, uv + dir * (2.0 / 3.0 - 0.5)).rgb);
        vec3 b = a * 0.5 + 0.25 * (texture2D(Texture, uv - dir * 0.5).rgb
            + texture2D(Texture, uv + dir * 0.5).rgb);
        float lb = luma(b);
        c = (lb < lmin || lb > lmax) ? a : b;
    }
    if (Fx.w > 0.0) {
        // glow: what is very bright around here spills over a little
        vec3 g = vec3(0.0);
        for (int i = 0; i < 8; i++) {
            float an = float(i) * 0.7854;
            vec2 o = vec2(cos(an), sin(an)) * Fx.xy * (i - (i / 2) * 2 == 0 ? 5.0 : 11.0);
            vec3 s = texture2D(Texture, uv + o).rgb;
            g += max(s - vec3(0.9), vec3(0.0));
        }
        c += g * (Fx.w / 8.0) * 1.6;
    }
    c = mix(c, c * c * (3.0 - 2.0 * c), Grade.x);
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(l), c, Grade.y);
    c += (l - 0.5) * vec3(1.0, 0.25, -1.0) * Grade.w;
    vec2 q = uv - 0.5;
    c *= 1.0 - dot(q, q) * Grade.z;
    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}
"#;

fn mat(cull: CullFace, depth_write: bool) -> Material {
    mat_with(VS, FS, cull, depth_write, vec![]).expect("toon material")
}

/// `mat` for characters the graphics card bends.
fn bent_mat(cull: CullFace) -> Result<Material, macroquad::Error> {
    let n = 3 * crate::character::MAX_BONES;
    let bend = BEND.replace("BONES", &n.to_string());
    let vs = VS.replacen("void main() {\n", &bend, 1);
    let own = vec![
        UniformDesc::new("Bones", UniformType::Float4).array(n),
        UniformDesc::new("Ink", UniformType::Float4),
        UniformDesc::new("Back", UniformType::Float1),
    ];
    mat_with(&vs, FS, cull, true, own)
}

fn mat_with(
    vs: &str,
    fs: &str,
    cull: CullFace,
    depth_write: bool,
    own: Vec<UniformDesc>,
) -> Result<Material, macroquad::Error> {
    let blend = Some(BlendState::new(
        Equation::Add,
        BlendFactor::Value(BlendValue::SourceAlpha),
        BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
    ));
    load_material(
        ShaderSource::Glsl {
            vertex: vs,
            fragment: fs,
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                cull_face: cull,
                depth_test: Comparison::LessOrEqual,
                depth_write,
                color_blend: blend,
                ..Default::default()
            },
            uniforms: [
                vec![
                    UniformDesc::new("CamPos", UniformType::Float3),
                    UniformDesc::new("FogColor", UniformType::Float4),
                    UniformDesc::new("FogRange", UniformType::Float2),
                    UniformDesc::new("SunMatrix", UniformType::Mat4),
                    UniformDesc::new("SunDir", UniformType::Float3),
                    UniformDesc::new("Params", UniformType::Float4),
                    UniformDesc::new("Tint", UniformType::Float3),
                    UniformDesc::new("Extra", UniformType::Float2),
                    UniformDesc::new("Fade", UniformType::Float2),
                    UniformDesc::new("Push", UniformType::Float1),
                    UniformDesc::new("Grow", UniformType::Float1),
                ],
                own,
            ]
            .concat(),
            textures: vec!["ShadowMap".to_string()],
        },
    )
}

/// The sun's view of a level, rendered once per map into a depth texture.
pub struct ShadowMap {
    pub target: RenderTarget,
    pub matrix: Mat4,
    /// Depth units per metre along the sun direction.
    pub depth_per_m: f32,
    pub res: u32,
    /// Size of one shadow-map texel on the ground (metres).
    pub texel: f32,
    /// Middle of the area it covers (x, z).
    pub centre: Vec2,
}

struct SunCamera<'a> {
    matrix: Mat4,
    target: &'a RenderTarget,
}

impl Camera for SunCamera<'_> {
    fn matrix(&self) -> Mat4 {
        self.matrix
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<RenderPass> {
        Some(self.target.render_pass.clone())
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

impl ShadowMap {
    /// Renders the static level (`casters`) from the sun over the box `min..max`, into
    /// `old`'s texture where it is the same size (a new one costs tens of milliseconds on
    /// some drivers: a hitch every time a falling player's shadows move on).
    pub fn render(
        mats: &Materials,
        casters: &[&MeshBuilder],
        min: Vec3,
        max: Vec3,
        res: u32,
        old: Option<ShadowMap>,
    ) -> ShadowMap {
        let l = LIGHT_DIR.normalize();
        let centre = (min + max) * 0.5;
        let view = Mat4::look_at_rh(centre + l * 200.0, centre, Vec3::Y);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for i in 0..8 {
            let c = vec3(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            );
            let v = view.transform_point3(c);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let (near, far) = (-hi.z - 2.0, -lo.z + 2.0);
        let proj = Mat4::orthographic_rh_gl(lo.x, hi.x, lo.y, hi.y, near, far);
        let matrix = proj * view;
        let target = match old {
            Some(o) if o.res == res => o.target,
            _ => {
                let t = render_target_ex(
                    res,
                    res,
                    RenderTargetParams {
                        sample_count: 1,
                        depth: true,
                    },
                );
                t.texture.set_filter(FilterMode::Nearest);
                t
            }
        };
        set_camera(&SunCamera {
            matrix,
            target: &target,
        });
        clear_background(WHITE);
        gl_use_material(&mats.depth);
        for c in casters {
            c.draw();
        }
        gl_use_default_material();
        set_default_camera();
        ShadowMap {
            target,
            matrix,
            depth_per_m: 1.0 / (far - near),
            res,
            texel: (hi.x - lo.x).max(hi.y - lo.y) / res as f32,
            centre: vec2(centre.x, centre.z),
        }
    }
}

/// How the world is lit this frame.
pub struct Lighting<'a> {
    pub shadow: Option<&'a ShadowMap>,
    pub textures: bool,
    /// Colour multiplier (the first-person gun takes the shade of where you stand).
    pub tint: Vec3,
}

impl Bent {
    fn new() -> Result<Bent, macroquad::Error> {
        let frozen = |c: Chunk| {
            let mut m = MeshBuilder::new();
            m.chunks.push(c);
            m.freeze();
            m
        };
        Ok(Bent {
            body: bent_mat(CullFace::Nothing)?,
            hull: bent_mat(CullFace::Front)?,
            shapes: crate::character::shapes()
                .into_iter()
                .map(|parts| parts.map(frozen))
                .collect(),
        })
    }
}

impl Materials {
    pub fn new() -> Materials {
        let depth = load_material(
            ShaderSource::Glsl {
                vertex: DEPTH_VS,
                fragment: DEPTH_FS,
            },
            MaterialParams {
                pipeline_params: PipelineParams {
                    cull_face: CullFace::Nothing,
                    depth_test: Comparison::LessOrEqual,
                    depth_write: true,
                    ..Default::default()
                },
                uniforms: vec![],
                textures: vec![],
            },
        )
        .expect("depth material");
        let xray = load_material(
            ShaderSource::Glsl {
                vertex: XRAY_VS,
                fragment: XRAY_FS,
            },
            MaterialParams {
                pipeline_params: PipelineParams {
                    cull_face: CullFace::Back,
                    depth_test: Comparison::Greater,
                    depth_write: false,
                    color_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Value(BlendValue::SourceAlpha),
                        BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                    )),
                    ..Default::default()
                },
                uniforms: vec![],
                textures: vec![],
            },
        )
        .expect("xray material");
        let white = Texture2D::from_rgba8(1, 1, &[255, 255, 255, 255]);
        // (a driver that will not take the shader costs speed, not the game)
        let bent = if CPU_BONES.get().copied().unwrap_or(false) {
            None
        } else {
            Bent::new()
                .inspect_err(|e| eprintln!("characters: bent by the processor ({e})"))
                .ok()
        };
        let m = Materials {
            xray,
            world: mat(CullFace::Nothing, true),
            outline: mat(CullFace::Front, true),
            fx: mat(CullFace::Nothing, true),
            water: mat_with(VS, WATER_FS, CullFace::Nothing, true, vec![]).expect("water material"),
            post: load_material(
                ShaderSource::Glsl {
                    vertex: POST_VS,
                    fragment: POST_FS,
                },
                MaterialParams {
                    uniforms: vec![
                        UniformDesc::new("Grade", UniformType::Float4),
                        UniformDesc::new("Fx", UniformType::Float4),
                    ],
                    ..Default::default()
                },
            )
            .expect("post material"),
            depth,
            atlas: crate::textures::detail_atlas(),
            white,
            skins: crate::character::textures()
                .iter()
                .map(|t| skin_texture(t))
                .collect(),
            bent,
        };
        m.set_lighting(&Lighting {
            shadow: None,
            textures: false,
            tint: Vec3::ONE,
        });
        for mat in m.lit() {
            mat.set_uniform("Fade", vec2(0.0, 0.0));
            mat.set_uniform("Push", 0.0f32);
            mat.set_uniform("Grow", 0.0f32);
        }
        m
    }

    /// The materials that light and fog go to.
    fn lit(&self) -> impl Iterator<Item = &Material> {
        let bent = self.bent.iter().flat_map(|b| [&b.body, &b.hull]);
        [&self.world, &self.outline, &self.fx, &self.water]
            .into_iter()
            .chain(bent)
    }

    /// Does the graphics card bend characters (`ToonMesh::gpu_bones`)?
    pub fn bends(&self) -> bool {
        self.bent.is_some()
    }

    pub fn set_view(&self, cam: Vec3, fog: Color, near: f32, far: f32) {
        for m in self.lit() {
            m.set_uniform("CamPos", cam);
            m.set_uniform("FogColor", vec4(fog.r, fog.g, fog.b, 1.0));
            m.set_uniform("FogRange", vec2(near, far));
        }
    }

    pub fn set_lighting(&self, l: &Lighting) {
        let offset = l.shadow.map(|s| (s.texel * 2.2).max(0.1)).unwrap_or(0.08);
        let (tex, matrix, params) = match l.shadow {
            Some(s) => (
                &s.target.texture,
                s.matrix,
                vec4(
                    1.0,
                    l.textures as u8 as f32,
                    1.0 / s.res as f32,
                    0.03 * s.depth_per_m,
                ),
            ),
            None => (
                &self.white,
                Mat4::IDENTITY,
                vec4(0.0, l.textures as u8 as f32, 0.0, 0.0),
            ),
        };
        // (time wraps so that it stays precise in the shaders)
        let time = (crate::clock::now() % 3600.0) as f32;
        for m in self.lit() {
            m.set_texture("ShadowMap", tex.clone());
            m.set_uniform("SunMatrix", matrix);
            m.set_uniform("SunDir", LIGHT_DIR.normalize());
            m.set_uniform("Params", params);
            m.set_uniform("Tint", l.tint);
            m.set_uniform("Extra", vec2(offset, time));
        }
    }

    /// Outlines drawn from now on are the level's: they fade out between `near` and
    /// `far` metres and widen by `grow` per metre of distance. `None` puts the outline
    /// material back for characters (team silhouettes at full strength).
    pub fn set_outline_fade(&self, fade: Option<(f32, f32, f32)>) {
        let (a, b, grow) = fade.unwrap_or((0.0, 0.0, 0.0));
        self.outline.set_uniform("Fade", vec2(a, b));
        self.outline
            .set_uniform("Push", if fade.is_some() { 0.12f32 } else { 0.0 });
        self.outline.set_uniform("Grow", grow);
    }

    /// Draws a toon mesh: outline pass then fill.
    pub fn draw_toon(&self, m: &ToonMesh) {
        if !m.outline.is_empty() {
            gl_use_material(&self.outline);
            m.outline.draw();
        }
        gl_use_material(&self.world);
        m.fill.draw_tex(Some(&self.atlas));
        m.decals.draw_tex(Some(&self.atlas));
        for (t, skin) in m.skins.iter().filter(|s| !s.1.is_empty()) {
            skin.draw_tex(Some(&self.skins[*t]));
        }
        if let Some(b) = self.bent.as_ref().filter(|_| !m.posed.is_empty()) {
            self.draw_posed(b, &m.posed);
        }
        gl_use_default_material();
    }

    /// Characters bent by the graphics card: two draw calls each, nothing copied but their
    /// bones.
    fn draw_posed(&self, b: &Bent, posed: &[Posed]) {
        gl_use_material(&b.hull);
        for p in posed.iter().filter(|p| p.ink.w > 0.0) {
            b.hull.set_uniform_array("Bones", &p.bones);
            b.hull.set_uniform("Ink", p.ink);
            b.hull.set_uniform("Back", p.back);
            b.shapes[p.shape][1].draw();
        }
        gl_use_material(&b.body);
        b.body.set_uniform("Ink", vec4(0.0, 0.0, 0.0, -1.0));
        for p in posed {
            b.body.set_uniform_array("Bones", &p.bones);
            b.shapes[p.shape][0].draw_tex(Some(&self.skins[p.texture]));
        }
    }
}

/// Model matrix helper: translation * yaw * pitch * roll.
pub fn trs(t: Vec3, yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    Mat4::from_translation(t)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_rotation_x(pitch)
        * Mat4::from_rotation_z(roll)
}

/// Sends what macroquad has gathered to the graphics card now rather than at the frame's
/// end (the GPU timers measure each part of a frame this way).
#[allow(unsafe_code)]
pub fn flush_draws() {
    // SAFETY: as for `quad_gl`
    unsafe { get_internal_gl() }.flush();
}

/// macroquad's own drawing context (the batcher behind `draw_*`), for the few things its
/// safe API does not cover (raw meshes with our pipelines, scissor, depth).
///
/// macroquad hands it out only through `get_internal_gl`, which is unsafe because the
/// context is not thread-safe: the game draws from the main thread only, and no caller
/// keeps the reference past the statement that uses it.
#[allow(unsafe_code)]
pub fn quad_gl() -> &'static mut QuadGl {
    // SAFETY: called on the main thread inside macroquad's frame loop (see above)
    unsafe { get_internal_gl() }.quad_gl
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    fn bounds(m: &MeshBuilder) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for ch in &m.chunks {
            for v in &ch.verts {
                lo = lo.min(v.position);
                hi = hi.max(v.position);
            }
        }
        (lo, hi)
    }

    /// The thing the use key would take keeps its own look (no tint) and gets a thin light
    /// outline, as wide on every side whatever its size (a crate, a long thin gun).
    #[test]
    fn a_target_is_outlined_evenly_in_its_colour() {
        for half in [Vec3::splat(0.4), vec3(0.6, 1.0, 0.03)] {
            let mut one = ToonMesh::new();
            one.boxed(
                &Mat4::from_translation(vec3(3.0, 1.0, -2.0)),
                half,
                [90, 60, 40],
                0.02,
            );
            let (mut m, mut ring) = (ToonMesh::new(), MeshBuilder::new());
            // (10 m off, 3.5 mm a metre: 3.5 cm)
            let eye = vec3(3.0, 1.0, -2.0) + vec3(0.0, 0.0, 10.0);
            one.glow_into(&mut m, &mut ring, TARGET_INK, eye, 0.0035);
            assert_eq!(
                m.fill.chunks[0].verts[0].color, one.fill.chunks[0].verts[0].color,
                "no tint"
            );
            assert_eq!(bounds(&m.fill), bounds(&one.fill), "its shape kept");
            assert_eq!(
                bounds(&m.outline),
                bounds(&one.outline),
                "its own outline kept"
            );
            let (lo, hi) = bounds(&one.outline);
            let (rlo, rhi) = bounds(&ring);
            for d in [lo - rlo, rhi - hi] {
                for k in 0..3 {
                    assert!((d[k] - 0.035).abs() < 1e-4, "{half}: grown {d}");
                }
            }
            for ch in &ring.chunks {
                assert!(ch.verts.iter().all(|v| v.color == TARGET_INK));
            }
        }
    }

    #[test]
    fn chunks_stay_within_the_draw_call_limits() {
        let mut m = MeshBuilder::new();
        let v = Vertex {
            position: Vec3::ZERO,
            uv: Vec2::ZERO,
            color: [255; 4],
            normal: Vec4::ZERO,
        };
        // index-heavy meshes like the characters (about 5 indices per vertex)
        let verts = vec![v; 1800];
        let idx: Vec<u16> = (0..9000).map(|i| (i % 1800) as u16).collect();
        for _ in 0..12 {
            m.add_indexed(&verts, &idx);
            m.add_box(&Mat4::IDENTITY, Vec3::ONE, [1, 2, 3]);
        }
        for c in &m.chunks {
            assert!(c.verts.len() <= CHUNK_VERTS && c.idx.len() <= CHUNK_INDICES);
        }
    }
}

//! 3D rendering of a frame: sky, level, characters, entities, effects and the first-person weapon.

use crate::character::Detail;
use crate::game::GameClient;
use crate::mesh::{trs, Materials, ToonMesh};
use crate::models;
use crate::settings::Settings;
use crate::soldier::{self, SoldierPose};
use macroquad::prelude::*;
use toon_shared::look_dir;
use toon_shared::physics::Stance;
use toon_shared::protocol::{flags, EntSnap, MatchState};
use toon_shared::vehicles::VehicleKind;
use toon_shared::weapons::{WeaponClass, WeaponId};
use toon_shared::Team;

/// A living soldier to draw (from live interpolation or from a killcam replay).
#[derive(Clone)]
pub struct Actor {
    pub id: u8,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub stance: Stance,
    pub team: Team,
    pub weapon: WeaponId,
    pub flags: u8,
    pub phase: f32,
    pub walk: f32,
    /// 0..1 how far into the sprint pose (smoothed).
    pub sprint: f32,
    /// Melee swing progress 0..1.
    pub melee: f32,
    /// Seconds into a reload.
    pub reload: Option<f32>,
    /// Spawn protection bubble (shown to teammates only).
    pub protected: bool,
    /// Skydiving: 0 no, 1 free fall, 2 under the parachute.
    pub chute: u8,
    /// Leaning with the car they sit in (about their feet).
    pub tilt: Quat,
    /// The weapon put away: drawn with empty hands.
    pub bare: bool,
    /// How far through a flinch, 0..1.
    pub flinch: f32,
}

/// Everything the first-person weapon animation needs.
/// Guns and supplies on the ground are drawn this far.
const LOOT_DRAW: f32 = 80.0;
/// How wide the outline round what the use key would take is, in pixels.
const GLOW_PX: f32 = 1.75;

/// A body whose middle is this far (m) out of the picture is not drawn: more than its own
/// size, for its shadow and its gun.
const OFFSCREEN: f32 = 2.8;
/// From here on (m, without a scope) a zombie is its simple model.
const FAR_CROWD: f32 = 16.0;

pub struct VmState {
    pub weapon: WeaponId,
    /// Battle royale sight on it (0 = none).
    pub sight: u8,
    /// Its other attachments by place.
    pub mods: [u8; 3],
    /// Sleeve and hand colours.
    pub sleeve: [u8; 3],
    pub hand: [u8; 3],
    pub ads: f32,
    pub bob_phase: f32,
    /// Bob amount (walk speed × view bob setting).
    pub bob: f32,
    pub sway: Vec2,
    pub recoil: f32,
    /// 0..1 into the sprint pose.
    pub sprint: f32,
    /// Reload progress 0..1.
    pub reload: Option<f32>,
    /// Weapon being raised: 1 = fully down, 0 = ready.
    pub raise: f32,
    /// Knife swing progress 0..1.
    pub knife: Option<f32>,
    pub throwing: bool,
    pub flash: bool,
    /// Battle royale, no gun in this hand: only the knife.
    pub bare: bool,
    /// How far a bow is drawn (0..1).
    pub draw: f32,
    /// An arrow (a round) is in: the bow shows one on the string.
    pub loaded: bool,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub struct View {
    pub cam: Camera3D,
    pub fovy: f32,
    pub pos: Vec3,
    pub matrix: Mat4,
}

impl View {
    /// Whether any of a ball of radius `r` about `p` may be in the picture.
    pub fn sees(&self, p: Vec3, r: f32) -> bool {
        let m = self.matrix;
        let (x, y, w) = (m.row(0), m.row(1), m.row(3));
        // the sides of the view; each plane's normal is not of unit length
        [w + x, w - x, w + y, w - y, w].iter().all(|q| {
            let n = q.truncate();
            n.dot(p) + q.w >= -r * n.length()
        })
    }

    /// World → screen pixels (None if behind the camera).
    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let c = self.matrix * p.extend(1.0);
        if c.w <= 0.05 {
            return None;
        }
        let ndc = c.truncate() / c.w;
        Some(vec2(
            (ndc.x + 1.0) * 0.5 * screen_width(),
            (1.0 - ndc.y) * 0.5 * screen_height(),
        ))
    }
}

/// Camera for the first-person weapon: its depth range is squashed into the very front of
/// the depth buffer, so the gun never clips into walls and no depth clear is needed.
struct ViewmodelCamera(Camera3D);

impl Camera for ViewmodelCamera {
    fn matrix(&self) -> Mat4 {
        let squash = Mat4::from_cols(
            vec4(1.0, 0.0, 0.0, 0.0),
            vec4(0.0, 1.0, 0.0, 0.0),
            vec4(0.0, 0.0, 0.01, 0.0),
            vec4(0.0, 0.0, -0.99, 1.0),
        );
        squash * self.0.matrix()
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<RenderPass> {
        self.0.render_pass()
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

pub struct NameTag {
    pub pos: Vec3,
    pub name: String,
    pub friendly: bool,
    pub bomb: bool,
}

fn fog_color(g: &GameClient) -> Color {
    let f = g.colours().1;
    Color::from_rgba(f[0], f[1], f[2], 255)
}

pub fn make_view(g: &GameClient, settings: &Settings, target: Option<RenderTarget>) -> View {
    let (pos, yaw, pitch) = g.camera();
    // (the shape of what it is drawn into: the screen, or a smaller window)
    let aspect = target
        .as_ref()
        .map_or(screen_width() / screen_height().max(1.0), |t| {
            t.texture.width() / t.texture.height().max(1.0)
        });
    let pilot_fov = g
        .pilot_camera()
        .and_then(|c| c.3)
        .filter(|_| g.killcam.is_none() && g.alive);
    let hfov = pilot_fov
        .unwrap_or(settings.fov)
        .clamp(60.0, 120.0)
        .to_radians();
    let mut fovy = 2.0 * ((hfov * 0.5).tan() / aspect).atan();
    let (weapon, ads, scoped, first_person) = match &g.killcam {
        Some(k) => (k.weapon, k.ads_t, k.scoped(), true),
        None => (
            g.weapon(),
            g.ads_t,
            g.scoped(),
            g.alive && g.piloting.is_none(),
        ),
    };
    let full = match &g.killcam {
        Some(k) => k.ads_zoom(&g.tuning),
        None => g.ads_zoom(),
    };
    let zoom = 1.0 + (full - 1.0) * ads;
    let magnifier = match &g.killcam {
        Some(k) => k.info.gear.sight >= 2,
        None => g.sight() >= 2,
    };
    let zoom = if (weapon.def().scoped || magnifier) && !scoped {
        1.0 + (zoom - 1.0) * 0.25
    } else {
        zoom
    };
    // a drawn bow narrows the view a little: the eye settles on the target
    let zoom = match &g.killcam {
        None => zoom * g.draw_zoom(),
        Some(_) => zoom,
    };
    if first_person {
        fovy = 2.0 * ((fovy * 0.5).tan() / zoom).atan();
    }
    let dir = look_dir(yaw, pitch);
    // the FPV camera banks with the drone
    let roll = match (&g.piloting, &g.killcam) {
        (Some(p), None) if g.alive && p.kind == VehicleKind::Fpv => p.roll,
        (None, None) if g.alive && g.me.seat.is_none() => g.view_roll,
        _ => 0.0,
    };
    // the near plane as far out as it can be without the screen's corners dipping into a
    // wall the player stands against (the body is 0.35 m round the eye): fewer depth bits
    // (some GPUs, multisampled windows) then still keep far surfaces from fighting
    let tv = (fovy * 0.5).tan();
    let diag = (tv * tv * (1.0 + aspect * aspect)).sqrt();
    let z_near = (0.32 / (1.0 + diag * diag).sqrt()).clamp(0.1, 0.3);
    let cam = Camera3D {
        position: pos,
        target: pos + dir,
        up: Quat::from_axis_angle(dir, roll) * Vec3::Y,
        fovy,
        aspect: Some(aspect),
        projection: Projection::Perspective,
        render_target: target,
        viewport: None,
        // a near plane this far keeps the depth buffer precise at range (no shimmering)
        z_near,
        z_far: weather_fog(g, fog_range(g.level.terrain, settings, altitude(g, pos)))
            .1
            .max(380.0)
            + 40.0,
    };
    let matrix = cam.matrix();
    View {
        cam,
        fovy,
        pos,
        matrix,
    }
}

/// Where a bow and its arrow are in front of the eye (view space: x right, y up, the eye
/// looking down −z), drawn `draw` of the way (0..1) and aimed `ads`.
pub struct BowPose {
    pub grip: Vec3,
    pub top: Vec3,
    pub bottom: Vec3,
    /// Where the string is pulled (and the arrow's tail sits).
    pub nock: Vec3,
    /// The arrow's point.
    pub tip: Vec3,
    /// The bow's long axis (top up), and the way it bends back towards the archer.
    up: Vec3,
    bend: f32,
    len: f32,
}

impl BowPose {
    /// A point along a limb: s = 1 the top tip, −1 the bottom one. The limbs bow back
    /// towards the archer, which from the eye looks like a curve to the right.
    fn limb(&self, s: f32) -> Vec3 {
        let side = vec3(self.up.y, -self.up.x, 0.0);
        self.grip
            + self.up * (self.len * s)
            + Vec3::Z * (self.bend * s * s)
            + side * (self.bend * 0.55 * s * s)
    }
}

pub fn bow_pose(draw: f32, ads: f32) -> BowPose {
    // Laid out from how an archer sees it (the viewmodel camera: 62° high): the grip a
    // little right of and below the middle of the screen, the bow tall and leaning right
    // over it, the left arm reaching in from the bottom left; drawn, the right hand is at
    // the bottom right and the arrow runs from it over the left hand to the target in the
    // middle.
    let d = smooth(draw);
    let a = smooth(ads);
    let grip = vec3(0.095 - 0.02 * a, -0.084 + 0.012 * a, -0.6);
    let cant = 0.34 - 0.03 * d;
    let up = vec3(cant.sin(), cant.cos(), 0.0);
    let len = 0.46 - 0.03 * d;
    // the limbs curve back towards the archer, more as the string is drawn
    let bend = 0.12 + 0.05 * d;
    let mut p = BowPose {
        grip,
        top: Vec3::ZERO,
        bottom: Vec3::ZERO,
        nock: Vec3::ZERO,
        tip: Vec3::ZERO,
        up,
        bend,
        len,
    };
    p.top = p.limb(1.0);
    p.bottom = p.limb(-1.0);
    // at rest the string runs nearly straight between the tips (the arrow nocked and
    // ready); drawn, the hand takes it back to under the cheek
    let brace = (p.top + p.bottom) * 0.5 + vec3(0.02, 0.0, 0.04);
    let full = vec3(0.145, -0.099, -0.25);
    p.nock = brace.lerp(full, 0.3 + 0.7 * d);
    // the arrow passes over the left hand to the middle of the screen
    let through = vec3(0.05, 0.0, -0.95);
    let dir = (through - p.nock).normalize_or(Vec3::NEG_Z);
    p.tip = p.nock + dir * 0.74;
    p
}

/// A box from `a` to `b`, `w` wide and `h` thick, turned to lie along it.
fn seg(m: &mut ToonMesh, a: Vec3, b: Vec3, w: f32, h: f32, c: [u8; 3], ow: f32) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let rot = Quat::from_rotation_arc(Vec3::NEG_Z, d / len);
    m.boxed(
        &Mat4::from_rotation_translation(rot, (a + b) * 0.5),
        vec3(w * 0.5, h * 0.5, len * 0.5),
        c,
        ow,
    );
}

/// An arrow from its tail to its point: shaft, steel head, two vanes.
pub fn add_arrow(m: &mut ToonMesh, tail: Vec3, tip: Vec3, ow: f32) {
    let d = (tip - tail).normalize_or(Vec3::NEG_Z);
    seg(m, tail, tip - d * 0.03, 0.009, 0.009, [176, 128, 72], ow);
    seg(m, tip - d * 0.05, tip, 0.016, 0.006, [80, 82, 90], ow);
    let rot = Quat::from_rotation_arc(Vec3::NEG_Z, d);
    for (k, c) in [(0.0f32, [236, 232, 222]), (1.0, [210, 64, 52])] {
        let side = rot * Quat::from_rotation_z(k * std::f32::consts::FRAC_PI_2);
        let at = tail + d * 0.07;
        m.boxed(
            &Mat4::from_rotation_translation(side, at),
            vec3(0.002, 0.016, 0.045),
            c,
            0.0,
        );
    }
}

/// The bow in the hands: the left arm out to the grip, the right hand on the string
/// (drawing it back to the cheek), the arrow between them pointing at the target.
fn draw_bow(vm: &VmState, mats: &Materials, settings: &Settings) {
    let ow = if settings.outlines { 0.004 } else { 0.0 };
    let p = bow_pose(vm.draw, vm.ads);
    // the whole of it moves with the walk, the sway, switching and sprinting
    let mut off = vec3(
        vm.bob_phase.sin() * 0.012,
        -(vm.bob_phase.cos().abs()) * 0.016,
        0.0,
    ) * vm.bob
        + vec3(-vm.sway.x, vm.sway.y, 0.0);
    off.y -= 0.35 * smooth(vm.raise);
    off += vec3(0.06, -0.14, 0.05) * smooth(vm.sprint);
    off.z += vm.recoil * 0.02;
    let o = |v: Vec3| v + off;
    let mut m = ToonMesh::new();
    // the bow: a thick grip, limbs thinning to the tips
    let wood = [140, 92, 50];
    seg(
        &mut m,
        o(p.limb(-0.16)),
        o(p.limb(0.16)),
        0.034,
        0.03,
        [74, 52, 36],
        ow,
    );
    let n = 6;
    for side in [-1.0f32, 1.0] {
        for i in 0..n {
            let (s0, s1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let w = 0.03 - 0.014 * s0;
            seg(
                &mut m,
                o(p.limb(side * s0)),
                o(p.limb(side * s1)),
                w,
                0.016,
                wood,
                ow,
            );
        }
    }
    // the string, bent where it is pulled
    let reload = vm.reload;
    let string = [226, 220, 204];
    seg(&mut m, o(p.top), o(p.nock), 0.003, 0.003, string, 0.0);
    seg(&mut m, o(p.nock), o(p.bottom), 0.003, 0.003, string, 0.0);
    // the right hand: on the string, or reaching back for the next arrow
    let quiver = vec3(0.34, -0.34, -0.12);
    let (hand, arrow) = match reload {
        Some(t) => {
            let k = smooth((t - 0.15) / 0.65);
            (quiver.lerp(p.nock, k), t > 0.45)
        }
        None if vm.loaded => (p.nock, true),
        None => (vec3(0.22, -0.24, -0.34), false),
    };
    if arrow {
        let along = (p.tip - p.nock).normalize_or(Vec3::NEG_Z);
        add_arrow(&mut m, o(hand), o(hand + along * 0.74), ow);
    }
    let sleeve = vm.sleeve;
    // the left arm straight out to the grip, a leather bracer on the forearm
    let (lh, le, ls) = (
        o(p.grip + vec3(-0.012, -0.004, 0.0)),
        o(vec3(-0.27, -0.25, -0.4)),
        o(vec3(-0.42, -0.4, -0.12)),
    );
    seg(&mut m, ls, le, 0.1, 0.1, sleeve, ow);
    let wrist = le.lerp(lh, 0.42);
    seg(&mut m, le, wrist, 0.088, 0.088, sleeve, ow);
    seg(&mut m, wrist, lh, 0.08, 0.08, [118, 76, 42], ow);
    m.sphere(&Mat4::from_translation(lh), 0.05, vm.hand, ow);
    // the right hand on the string (its arm runs off the bottom right)
    let rh = o(hand + vec3(0.016, -0.016, 0.0));
    let re = o(vec3(0.3, -0.3, -0.12));
    seg(
        &mut m,
        re + vec3(0.2, -0.2, 0.05),
        re,
        0.09,
        0.09,
        sleeve,
        ow,
    );
    seg(&mut m, re, rh, 0.07, 0.07, sleeve, ow);
    m.sphere(&Mat4::from_translation(rh), 0.046, vm.hand, ow);
    mats.draw_toon(&m);
}

/// Renders the world. Returns name tags for the HUD.
pub fn render_world(
    g: &mut GameClient,
    mats: &Materials,
    settings: &Settings,
    view: &View,
) -> Vec<NameTag> {
    let fog = fog_color(g);
    let (fog_near, fog_far) = weather_fog(
        g,
        fog_range(g.level.terrain, settings, altitude(g, view.pos)),
    );
    if settings.shadows {
        // big maps: the shadow map covers the area around the camera and follows it
        let (lo, hi) = if g.level.terrain {
            // a smaller area means finer shadows (and no striped walls)
            let snap = 32.0;
            let c = vec2(
                (view.pos.x / snap).round() * snap,
                (view.pos.z / snap).round() * snap,
            );
            let r = 112.0;
            (
                vec3(c.x - r, g.level.min.y, c.y - r),
                vec3(c.x + r, g.level.max.y, c.y + r),
            )
        } else {
            (g.level.min, g.level.max)
        };
        let centre = vec2((lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5);
        if g.shadow
            .as_ref()
            .is_none_or(|s| s.res != shadow_res(settings) || (s.centre - centre).length() > 1.0)
        {
            let casters = g.level.casters(lo, hi);
            let _p = toon_shared::prof::scope("  world: shadow map");
            g.shadow = Some(crate::mesh::ShadowMap::render(
                mats,
                &casters,
                lo,
                hi,
                shadow_res(settings),
                g.shadow.take(),
            ));
        }
    }
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: g.shadow.as_ref().filter(|_| settings.shadows),
        textures: settings.textures,
        // every map has its own light: warm evening, dusty noon, grey morning…
        tint: Vec3::from_array(g.colours().2),
    });
    set_camera(&view.cam);
    clear_background(fog);
    // through a scope only its round window is seen (the HUD blacks out the rest): the
    // world is drawn just in the square round it, half the screen's pixels at 16:9
    let scope_window = (g.killcam.is_none() && g.alive && g.scoped()).then(|| {
        let (w, h) = view.cam.render_target.as_ref().map_or_else(
            || (screen_width(), screen_height()),
            |t| (t.texture.width(), t.texture.height()),
        );
        // (as the HUD's mask: radius 0.46 of the height; a few pixels spare)
        let r = h * 0.46 + 3.0;
        let x = (w * 0.5 - r).max(0.0).floor();
        let y = (h * 0.5 - r).max(0.0).floor();
        (
            x as i32,
            y as i32,
            (w - 2.0 * x).ceil() as i32,
            (h - 2.0 * y).ceil() as i32,
        )
    });
    if scope_window.is_some() {
        crate::mesh::quad_gl().scissor(scope_window);
    }
    mats.set_view(view.pos, fog, fog_near, fog_far);

    // sky (follows the camera, no fog)
    // (the clouds drift slowly round; the sun stays where the light comes from)
    let at = Mat4::from_translation(vec3(view.pos.x, 0.0, view.pos.z));
    let drift = Mat4::from_rotation_y((crate::clock::now() * 0.0018) as f32);
    {
        let gl = crate::mesh::quad_gl();
        gl.push_model_matrix(at * drift);
    }
    mats.set_view(vec3(0.0, 0.0, 0.0), fog, 10_000.0, 20_000.0);
    gl_use_material(&mats.world);
    g.sky_mesh.draw();
    {
        let gl = crate::mesh::quad_gl();
        gl.pop_model_matrix();
        gl.push_model_matrix(at);
    }
    g.sun_mesh.draw();
    gl_use_default_material();
    {
        let gl = crate::mesh::quad_gl();
        gl.pop_model_matrix();
    }
    mats.set_view(view.pos, fog, fog_near, fog_far);

    // far ground outside the playable area (the sea around an island)
    if g.level.terrain {
        let y = g.map.terrain.as_ref().map(|t| t.water).unwrap_or(0.0) - 0.05;
        let mut far = crate::mesh::MeshBuilder::new();
        // a frame round the terrain (inside it the tiles have their own water)
        let s = 3000.0;
        let (a, b) = (g.level.min, g.level.max);
        let sea = [54, 118, 172, 255];
        for (x0, z0, x1, z1) in [
            (-s, -s, s, a.z),
            (-s, b.z, s, s),
            (-s, a.z, a.x, b.z),
            (b.x, a.z, s, b.z),
        ] {
            far.add_quad(
                [
                    vec3(x0, y, z0),
                    vec3(x0, y, z1),
                    vec3(x1, y, z1),
                    vec3(x1, y, z0),
                ],
                sea,
            );
        }
        gl_use_material(&mats.water);
        far.draw();
        gl_use_default_material();
    } else {
        let c = g.map.ground_color();
        let mut far = crate::mesh::MeshBuilder::new();
        let s = 600.0;
        let y = -0.02;
        // a frame round the map's own ground (under the map itself it would cover the
        // pits blasts dig)
        let (a, b) = (g.map.min - Vec2::splat(1.5), g.map.max + Vec2::splat(1.5));
        for (x0, z0, x1, z1) in [
            (-s, -s, s, a.y),
            (-s, b.y, s, s),
            (-s, a.y, a.x, b.y),
            (b.x, a.y, s, b.y),
        ] {
            far.add_quad(
                [
                    vec3(x0, y, z0),
                    vec3(x0, y, z1),
                    vec3(x1, y, z1),
                    vec3(x1, y, z0),
                ],
                [c[0], c[1], c[2], 255],
            );
        }
        gl_use_material(&mats.world);
        far.draw();
        gl_use_default_material();
    }

    // level
    // outlines about a pixel wide whatever the distance (in this frame's resolution)
    let px = 2.0 * (view.fovy * 0.5).tan()
        / (screen_height() * settings.render_scale.clamp(0.4, 1.0)).max(1.0);
    let grow = if settings.outlines { px * 0.9 } else { 0.0 };
    g.level.draw(mats, view.pos, &view.matrix, grow, fog_far);
    {
        let _p = toon_shared::prof::scope("  world: grass");
        g.level.draw_grass(mats, &g.world, view.pos, settings.grass);
    }
    if g.ruins.busy() {
        mats.draw_toon(&g.ruins.build(&g.map, crate::clock::now()));
    }
    // arrows flying and stuck
    {
        let fx = g.killcam.as_ref().map(|k| &k.fx).unwrap_or(&g.fx);
        let mut am = ToonMesh::new();
        fx.arrows(&mut am, if settings.outlines { 0.012 } else { 0.0 });
        mats.draw_toon(&am);
    }

    // dynamic objects
    let mut m = std::mem::take(&mut g.frame_mesh);
    m.gpu_bones = mats.bends();
    m.clear();
    let mut shadows = std::mem::take(&mut g.fx_mesh);
    shadows.clear();
    let mut tags = Vec::new();
    let now = g.now;
    // in the battle royale nobody is on your side
    let my_team = if g.mode.solo() {
        Team::Spectator
    } else {
        g.team
    };
    let kc = g.killcam.as_ref();
    let ents = kc.map(|k| &k.ents).unwrap_or(&g.ents);
    let bomb = match kc {
        Some(k) => k.bomb.as_ref(),
        None => g.bomb.as_ref(),
    };
    // entities (guns and supplies on the ground only near enough to make out)
    let cam = g.camera().0;
    let far = |p: &[f32; 3]| {
        let d = Vec3::from_array(*p) - cam;
        let r = LOOT_DRAW * settings.view_distance.clamp(0.5, 1.0);
        d.x * d.x + d.z * d.z > r * r
    };
    // what the use key would take (a gun, supplies, a box, a crate): a thin light outline
    // (`ToonMesh::glow_into`)
    use toon_shared::interact::Kind;
    let glow = if kc.is_none() { g.use_target() } else { None };
    let is_glow = |want: fn(Kind) -> bool, id: u16| glow.is_some_and(|(k, i)| i == id && want(k));
    let mut ring = crate::mesh::MeshBuilder::new();
    let mut one = ToonMesh::new();
    let glow_per_m = px * GLOW_PX;
    // doors, swinging on their hinges to where they stand now, with a knob on both faces
    for k in 0..g.world.doors.len() {
        let d = &g.world.doors[k];
        if far(&d.centre().to_array()) {
            continue;
        }
        let dst = &mut m;
        let t = g.door_swing.get(k).copied().unwrap_or(0.0);
        let [lo, hi] = d.shut;
        let size = hi - lo;
        let along_x = size.x > size.z;
        let (len, thick) = if along_x {
            (size.x, size.z)
        } else {
            (size.z, size.x)
        };
        let shut_mid = (lo + hi) * 0.5;
        let open_mid = (d.open[0] + d.open[1]) * 0.5;
        // the hinge is at the low end of the doorway; open, the panel points into the room
        let (hinge, u, v) = if along_x {
            (
                vec3(lo.x, shut_mid.y, shut_mid.z),
                Vec3::X,
                Vec3::Z * (open_mid.z - shut_mid.z).signum(),
            )
        } else {
            (
                vec3(shut_mid.x, shut_mid.y, lo.z),
                Vec3::Z,
                Vec3::X * (open_mid.x - shut_mid.x).signum(),
            )
        };
        // (swung out of the room: the other way round)
        let v = if g.world.door_out[k] { -v } else { v };
        let a = t * std::f32::consts::FRAC_PI_2;
        let dir = u * a.cos() + v * a.sin();
        let rot = Mat4::from_rotation_y((-dir.z).atan2(dir.x));
        let at = |along: f32, across: f32, up: f32| {
            let side = vec3(-dir.z, 0.0, dir.x);
            Mat4::from_translation(hinge + dir * along + side * across + Vec3::Y * up) * rot
        };
        dst.boxed(
            &at(len * 0.5, 0.0, 0.0),
            vec3(len * 0.5, size.y * 0.5, thick * 0.5),
            d.color,
            0.02,
        );
        for s in [-1.0, 1.0] {
            let knob = at(len - 0.18, s * 0.07, lo.y + 1.0 - shut_mid.y);
            dst.boxed(&knob, Vec3::splat(0.035), [200, 170, 70], 0.0);
        }
    }
    for e in ents {
        match e {
            EntSnap::Weapon { pos, .. } | EntSnap::Loot { pos, .. } if far(pos) => {}
            EntSnap::Fire { .. } => {}
            EntSnap::Grenade {
                id, pos, kind: 1, ..
            } => models::add_molotov(&mut m, Vec3::from_array(*pos), now as f32 + *id as f32),
            EntSnap::Grenade { id, pos, smoke, .. } => {
                let t = now as f32 + *id as f32;
                if *smoke {
                    models::add_smoke_grenade(&mut m, Vec3::from_array(*pos), t)
                } else {
                    models::add_grenade(&mut m, Vec3::from_array(*pos), t)
                }
            }
            EntSnap::Vehicle {
                id,
                kind,
                team,
                pos,
                yaw,
                pitch,
                auto,
                ..
            } => {
                // our own vehicle is drawn where we steer it (below), not where the
                // server last saw it
                if kc.is_none() && g.piloting.as_ref().is_some_and(|p| p.id == *id) {
                    continue;
                }
                let at = Vec3::from_array(*pos);
                match kind {
                    VehicleKind::Fpv => {
                        models::add_fpv(&mut m, at, *yaw, *pitch, g.seen_team(*team), now as f32)
                    }
                    VehicleKind::Bomber => {
                        models::add_bomber(&mut m, at, *yaw, g.seen_team(*team), now as f32, 6)
                    }
                    VehicleKind::Nrk => models::add_nrk(
                        &mut m,
                        at,
                        *yaw,
                        *pitch,
                        g.seen_team(*team),
                        now as f32,
                        *auto,
                    ),
                }
            }
            EntSnap::Drop { id, pos } => {
                models::add_drop(&mut m, Vec3::from_array(*pos), now as f32 + *id as f32)
            }
            EntSnap::Smoke { id, pos, age } => {
                models::add_smoke_cloud(&mut m, Vec3::from_array(*pos), *age, *id, now as f32)
            }
            EntSnap::Heli { pos, yaw, team, .. } => models::add_heli(
                &mut m,
                Vec3::from_array(*pos),
                *yaw,
                g.seen_team(*team),
                now as f32,
            ),
            EntSnap::Plane { pos, yaw, .. } => {
                models::add_jet(&mut m, Vec3::from_array(*pos), look_dir(*yaw, 0.0))
            }
            EntSnap::Weapon {
                id,
                weapon,
                pos,
                yaw,
            } => {
                // freshly dropped guns fall out of the hands first
                let age = match kc {
                    Some(_) => 1.0,
                    None => g
                        .pickup_seen
                        .get(id)
                        .map(|t| (now - t) as f32)
                        .unwrap_or(1.0),
                };
                if is_glow(|k| k == Kind::Weapon, *id) {
                    one.clear();
                    models::add_dropped_gun(
                        &mut one,
                        Vec3::from_array(*pos),
                        *yaw,
                        *weapon,
                        age,
                        true,
                    );
                    one.glow_into(
                        &mut m,
                        &mut ring,
                        crate::mesh::TARGET_INK,
                        view.pos,
                        glow_per_m,
                    );
                } else {
                    models::add_dropped_gun(
                        &mut m,
                        Vec3::from_array(*pos),
                        *yaw,
                        *weapon,
                        age,
                        false,
                    );
                }
            }
            // (drawn from the smoothed cars below)
            EntSnap::Car { .. } => {}
            EntSnap::DeathBox { id, pos } if !far(pos) => {
                if is_glow(|k| k == Kind::DeathBox, *id) {
                    one.clear();
                    models::add_deathbox(&mut one, Vec3::from_array(*pos));
                    one.glow_into(
                        &mut m,
                        &mut ring,
                        crate::mesh::TARGET_INK,
                        view.pos,
                        glow_per_m,
                    );
                } else {
                    models::add_deathbox(&mut m, Vec3::from_array(*pos))
                }
            }
            EntSnap::DeathBox { .. } => {}
            EntSnap::AirDrop { id, pos, landed } => {
                if is_glow(|k| k == Kind::SupplyDrop, *id) {
                    one.clear();
                    models::add_airdrop(&mut one, Vec3::from_array(*pos), *landed, now as f32);
                    one.glow_into(
                        &mut m,
                        &mut ring,
                        crate::mesh::TARGET_INK,
                        view.pos,
                        glow_per_m,
                    );
                } else {
                    models::add_airdrop(&mut m, Vec3::from_array(*pos), *landed, now as f32)
                }
            }
            EntSnap::Loot { id, kind, pos, .. } => {
                // the one the use key would take: outlined
                if is_glow(|k| k == Kind::Loot, *id) {
                    one.clear();
                    models::add_loot(
                        &mut one,
                        Vec3::from_array(*pos),
                        *kind,
                        now as f32 + *id as f32,
                    );
                    one.glow_into(
                        &mut m,
                        &mut ring,
                        crate::mesh::TARGET_INK,
                        view.pos,
                        glow_per_m,
                    );
                } else {
                    models::add_loot(
                        &mut m,
                        Vec3::from_array(*pos),
                        *kind,
                        now as f32 + *id as f32,
                    );
                }
            }
        }
    }
    // jeeps and boats
    match kc {
        None => {
            // (a car or a door the use key works on is not outlined: the hint says it)
            for c in g.cars.values() {
                models::add_car(&mut m, c.kind, &c.state, c.hp, now as f32);
            }
        }
        // a replay: the cars as they were
        Some(k) => {
            for e in &k.ents {
                if let EntSnap::Car {
                    kind,
                    pos,
                    yaw,
                    speed,
                    tilt,
                    hp,
                    ..
                } = e
                {
                    let st = crate::killcam::car_state(*pos, *yaw, *speed, *tilt);
                    models::add_car(&mut m, *kind, &st, *hp, now as f32);
                }
            }
        }
    }
    // the battle royale plane
    if let Some((p, yaw)) = g.br.as_ref().and_then(|b| b.plane) {
        models::add_transport(&mut m, Vec3::from_array(p), yaw, now as f32);
    }
    // our own vehicle; the bomber also marks where a bomb would land
    if let (Some(p), None) = (&g.piloting, kc) {
        match p.kind {
            VehicleKind::Nrk => models::add_nrk(
                &mut m,
                p.pos,
                p.yaw,
                p.pitch,
                g.seen_team(g.team),
                now as f32,
                false,
            ),
            VehicleKind::Bomber => {
                let at = p.bomb_landing(g);
                let pulse = 1.0 + 0.15 * ((now * 5.0).sin() as f32);
                for k in 0..12 {
                    let a = k as f32 * std::f32::consts::TAU / 12.0;
                    let r = g.tuning.streaks.bomber_drop_radius * 0.5 * pulse;
                    let c = at + vec3(a.cos() * r, 0.08, a.sin() * r);
                    m.fill.add_box_ex(
                        &(Mat4::from_translation(c) * Mat4::from_rotation_y(-a)),
                        vec3(0.08, 0.04, 0.5),
                        [255, 80, 60],
                        255,
                        true,
                    );
                }
                m.fill.add_box_ex(
                    &Mat4::from_translation(at + vec3(0.0, 0.08, 0.0)),
                    vec3(0.25, 0.04, 0.25),
                    [255, 80, 60],
                    255,
                    true,
                );
            }
            VehicleKind::Fpv => {}
        }
    }
    // airstrike jets (purely visual)
    let jets = if kc.is_some() {
        &[][..]
    } else {
        &g.airstrikes[..]
    };
    for (from, to, t0) in jets {
        let k = ((now - t0) / 3.6) as f32;
        if (0.0..=1.0).contains(&k) {
            let dir = (*to - *from).normalize();
            let side = vec3(-dir.z, 0.0, dir.x);
            for (i, off) in [-1.0f32, 0.0, 1.0].iter().enumerate() {
                let p = from.lerp(*to, k) + side * (*off * 9.0) - dir * (i as f32 * 4.0)
                    + vec3(0.0, *off * 2.0, 0.0);
                models::add_jet(&mut m, p, dir);
            }
        }
    }
    // bomb
    if let Some(b) = bomb {
        if b.carrier.is_none() && g.state != MatchState::Warmup {
            models::add_bomb(
                &mut m,
                Vec3::from_array(b.pos),
                now as f32,
                b.planted_at.is_some(),
            );
        }
    }
    // the black cartoon outlines can be turned off; characters always keep their
    // team-coloured silhouette
    if !settings.outlines {
        m.outline.clear();
    }
    let actors: Vec<Actor> = match kc {
        Some(k) => k.actors.clone(),
        None => g.live_actors(),
    };
    let mut muzzles = Vec::with_capacity(actors.len());
    // squadmates seen through walls (`Materials::xray`): their shapes in their colour
    let mut xray = crate::mesh::MeshBuilder::new();
    let clouds: Vec<(Vec3, f32)> = ents
        .iter()
        .filter_map(|e| match e {
            EntSnap::Smoke { pos, age, .. } => Some((
                Vec3::from_array(*pos),
                toon_shared::consts::smoke_radius(*age),
            )),
            _ => None,
        })
        .collect();
    // a siege ends only one way: the zombies still there celebrate
    let siege = g.mode == toon_shared::Mode::Siege;
    let won = (siege && kc.is_none())
        .then_some(g.match_end.as_ref())
        .flatten()
        .map(|e| (now - e.2) as f32);
    // (a scope brings them closer)
    let zoom = (view.fovy * 0.5).tan() / (75f32.to_radians() * 0.5).tan();
    for a in &actors {
        // nothing of them in the picture: not a bone is worth moving
        let downed = kc.is_none() && g.remotes.get(&a.id).is_some_and(|r| r.downed);
        if a.chute == 0 && !downed && !view.sees(a.pos + Vec3::Y, OFFSCREEN) {
            let f = look_dir(a.yaw, a.pitch);
            muzzles.push((
                a.id,
                a.pos + vec3(0.0, a.stance.height() * 0.65, 0.0) + f * 0.8,
            ));
            continue;
        }
        let has_bomb = a.flags & flags::HAS_BOMB != 0;
        let dist = a.pos.distance(view.pos);
        let far = dist * zoom > FAR_CROWD;
        let outline = if far && !settings.outlines && soldier::own_body(a.id) {
            0.0
        } else {
            soldier::outline_at(dist)
        };
        let pose = SoldierPose {
            pos: a.pos,
            yaw: a.yaw,
            pitch: a.pitch,
            stance: a.stance,
            team: g.seen_team(a.team),
            weapon: a.weapon,
            look: a.id,
            time: now as f32,
            phase: a.phase,
            walk: a.walk,
            sprint: a.sprint,
            has_bomb,
            melee: a.melee,
            reload: a.reload,
            outline,
            tilt: a.tilt,
            bare: a.bare,
            detail: if far { Detail::Far } else { Detail::Near },
            flinch: a.flinch,
            sided: siege && a.team == Team::Allies,
        };
        // a squadmate seen through walls (battle royale only, where the player turned it
        // on): built once, into the frame and as a silhouette in their colour (not right
        // next to us: seen anyway, and grass or the ground under one lying down would light
        // them up whole)
        let ally = (settings.xray_squad
            && g.mode.solo()
            && kc.is_none()
            && a.pos.distance(view.pos) > 6.0)
            .then(|| g.ally_color(a.id))
            .flatten();
        let muzzle = match ally {
            Some(c) => {
                let mut shape = ToonMesh::new();
                let muzzle = soldier::add_soldier(&mut shape, &pose);
                let rgba = [
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                    140,
                ];
                for (t, skin) in &shape.skins {
                    m.skin(*t).add_moved(skin, Vec3::ZERO);
                }
                m.fill.add_moved(&shape.fill, Vec3::ZERO);
                let skins = shape.skins.iter().flat_map(|s| &s.1.chunks);
                for ch in shape.fill.chunks.iter().chain(skins) {
                    let tinted: Vec<_> = ch
                        .verts
                        .iter()
                        .map(|v| {
                            let mut v = *v;
                            v.color = rgba;
                            v.uv = Vec2::ZERO;
                            v
                        })
                        .collect();
                    xray.add_indexed(&tinted, &ch.idx);
                }
                for ch in &shape.outline.chunks {
                    m.outline.add_indexed(&ch.verts, &ch.idx);
                }
                for ch in &shape.decals.chunks {
                    m.decals.add_indexed(&ch.verts, &ch.idx);
                }
                muzzle
            }
            None if soldier::own_body(a.id) => match won {
                Some(t) if a.team == Team::Axis => {
                    let t = t + a.id as f32 * 0.7;
                    soldier::add_zombie(&mut m, &pose, Some((soldier::Act::Victory, t)))
                }
                _ if far && !m.gpu_bones => g.crowd.add(&mut m, &pose, now),
                _ => soldier::add_soldier(&mut m, &pose),
            },
            None => soldier::add_soldier(&mut m, &pose),
        };
        // knocked down: the shield they hold up in front
        if kc.is_none() && g.remotes.get(&a.id).is_some_and(|r| r.downed) {
            let f = look_dir(a.yaw, 0.0);
            let fwd = vec3(f.x, 0.0, f.z).normalize_or_zero();
            let right = vec3(fwd.z, 0.0, -fwd.x);
            let at = a.pos + fwd * 0.85 + vec3(0.0, 0.38, 0.0);
            let basis = Mat4::from_cols(
                right.extend(0.0),
                Vec3::Y.extend(0.0),
                fwd.extend(0.0),
                at.extend(1.0),
            );
            shadows.add_box_ex(&basis, vec3(0.42, 0.36, 0.03), [120, 200, 255], 150, true);
            m.fill.add_box(
                &(basis * Mat4::from_translation(vec3(0.0, -0.38, 0.0))),
                vec3(0.45, 0.03, 0.05),
                [60, 70, 90],
            );
        }
        if a.chute == 2 {
            models::add_parachute(&mut m, a.pos, a.yaw, now as f32 + a.id as f32);
        }

        let floor = g
            .world
            .floor_below(a.pos + vec3(0.0, 0.3, 0.0), 3.0)
            .unwrap_or(a.pos.y);
        blob_shadow(&mut shadows, vec3(a.pos.x, floor + 0.03, a.pos.z), 0.5);
        if a.protected && a.team == my_team && kc.is_none() {
            // spawn protection: a soft pulsing bubble in team colour
            let c = models::team_look(g.seen_team(a.team)).helmet;
            let pulse = 0.5 + 0.5 * ((now * 5.0) as f32).sin();
            let centre = a.pos + vec3(0.0, a.stance.height() * 0.5, 0.0);
            let m = Mat4::from_translation(centre) * Mat4::from_scale(vec3(1.0, 1.25, 1.0));
            shadows.add_sphere_ex(
                &m,
                0.95 + pulse * 0.05,
                c,
                14,
                9,
                (45.0 + pulse * 35.0) as u8,
                true,
            );
        }
        let head = a.pos + vec3(0.0, a.stance.height() + 0.45, 0.0);
        // no enemy names through smoke
        let hidden = a.team != my_team
            && toon_shared::ray::smoke_blocks(view.pos, head - vec3(0.0, 0.5, 0.0), &clouds);
        // battle royale: no names over anybody (they would give players away from afar)
        // (squadmates do get theirs)
        let squadmate = g.mode.solo() && g.remotes.get(&a.id).is_some_and(|r| g.is_friend(r));
        if kc.is_none() && !hidden && (!g.mode.solo() || squadmate) {
            let friendly = a.team == my_team || squadmate;
            let name = g.name_of(a.id).unwrap_or("?").to_string();
            tags.push(NameTag {
                pos: head,
                name,
                friendly,
                bomb: has_bomb,
            });
        }
        muzzles.push((a.id, muzzle));
    }
    // ragdolls
    let ragdolls = match kc {
        Some(k) => &k.ragdolls,
        None => &g.ragdolls,
    };
    for (id, r) in ragdolls {
        r.draw(&mut m, *id, now as f32, g.seen_team(r.team));

        let c = r.centre();
        if let Some(f) = g.world.floor_below(c + vec3(0.0, 0.2, 0.0), 2.5) {
            blob_shadow(&mut shadows, vec3(c.x, f + 0.03, c.z), 0.7);
        }
    }
    mats.draw_toon(&m);
    if !ring.is_empty() {
        gl_use_material(&mats.outline);
        ring.draw();
        gl_use_default_material();
    }

    // rivers, lakes and the sea
    g.level.draw_water(mats, view.pos, fog_far);
    // the battle royale zone: a shimmering wall round the safe circle
    if let Some(br) = g.br.as_ref().filter(|b| b.zone[2] > 0.0 && kc.is_none()) {
        let (c, r) = (vec2(br.zone[0], br.zone[1]), br.zone[2]);
        let mut wall = crate::mesh::MeshBuilder::new();
        let n = 96;
        let a = ((now * 0.6).sin() * 0.15 + 0.35) as f32;
        for k in 0..n {
            let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
            let p0 = c + vec2(a0.cos(), a0.sin()) * r;
            let p1 = c + vec2(a1.cos(), a1.sin()) * r;
            // only the part that is not lost in the fog
            let mid = (p0 + p1) * 0.5;
            if mid.distance(vec2(view.pos.x, view.pos.z)) > fog_far + 60.0 {
                continue;
            }
            wall.add_quad(
                [
                    vec3(p0.x, -10.0, p0.y),
                    vec3(p0.x, 180.0, p0.y),
                    vec3(p1.x, 180.0, p1.y),
                    vec3(p1.x, -10.0, p1.y),
                ],
                [90, 150, 255, (a * 255.0) as u8],
            );
        }
        gl_use_material(&mats.fx);
        wall.draw();
        gl_use_default_material();
    }

    // shadows + particles (blended)
    let fx = kc.map(|k| &k.fx).unwrap_or(&g.fx);
    fx.build(&mut shadows, view.pos);
    gl_use_material(&mats.fx);
    shadows.draw();
    gl_use_default_material();
    fx.draw_tracers();

    if g.killcam.is_none() {
        for (id, mz) in muzzles {
            if let Some(r) = g.remotes.get_mut(&id) {
                r.muzzle = mz;
            }
        }
    }
    if !xray.is_empty() {
        gl_use_material(&mats.xray);
        xray.draw();
        gl_use_default_material();
    }
    g.frame_mesh = m;
    g.fx_mesh = shadows;
    if scope_window.is_some() {
        crate::mesh::quad_gl().scissor(None);
    }
    tags
}

fn shadow_res(settings: &Settings) -> u32 {
    settings.shadow_res()
}

/// Where the fog starts and where it hides everything, by the view distance setting.
pub fn fog_range(terrain: bool, settings: &Settings, altitude: f32) -> (f32, f32) {
    let (near, far) = if terrain {
        crate::level::TERRAIN_FOG
    } else {
        crate::level::ARENA_FOG
    };
    let k = settings.view_distance.clamp(0.5, 1.0);
    // high up (the plane, a parachute) the ground is far below: the haze thins out so
    // that you can pick where to land
    let up = (altitude - 15.0).max(0.0);
    (near * k + up, far * k + up * 1.6)
}

/// Rain and fog bring the haze closer.
/// Looking through a magnifying scope pushes the haze back too: the narrow view is for
/// far-away targets (two and a half times as far, at most).
fn weather_fog(g: &GameClient, (near, far): (f32, f32)) -> (f32, f32) {
    let v = g.weather.visibility();
    let zoom = match &g.killcam {
        Some(k) if k.scoped() => k.ads_zoom(&g.tuning),
        None if g.alive && g.scoped() => g.ads_zoom(),
        _ => 1.0,
    };
    let scope = (1.0 + (zoom - 1.0) * 0.4).clamp(1.0, 2.5);
    (near * v * scope, far * v * scope)
}

/// How high the camera is above the ground under it.
pub fn altitude(g: &GameClient, pos: Vec3) -> f32 {
    pos.y - g.world.ground(pos.x, pos.z).unwrap_or(0.0)
}

fn blob_shadow(m: &mut crate::mesh::MeshBuilder, c: Vec3, r: f32) {
    let n = 10;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        m.add_quad(
            [
                c,
                c + vec3(a0.cos() * r, 0.0, a0.sin() * r),
                c + vec3(a1.cos() * r, 0.0, a1.sin() * r),
                c,
            ],
            [0, 0, 0, 80],
        );
    }
}

/// First-person weapon and hands, drawn after clearing depth so it never clips into walls.
pub fn render_viewmodel(
    g: &mut GameClient,
    mats: &Materials,
    settings: &Settings,
    target: Option<RenderTarget>,
) {
    let vm = match &g.killcam {
        // (a zombie carries no gun)
        Some(k) if soldier::is_zombie(k.info.killer) => return,
        Some(k) if !k.scoped() => {
            let mut vm = k.vm_state(&g.tuning);
            (vm.sleeve, vm.hand) = g.vm_colors(k.info.killer, k.team);
            vm
        }
        Some(_) => return,
        None if g.alive
            && !g.scoped()
            && g.piloting.is_none()
            && g.me.seat.is_none()
            && !g.body.swimming(&g.world) =>
        {
            g.vm_state()
        }
        None => return,
    };
    let aspect = target
        .as_ref()
        .map_or(screen_width() / screen_height().max(1.0), |t| {
            t.texture.width() / t.texture.height().max(1.0)
        });
    let cam = ViewmodelCamera(Camera3D {
        position: Vec3::ZERO,
        target: vec3(0.0, 0.0, -1.0),
        up: Vec3::Y,
        fovy: 62f32.to_radians(),
        aspect: Some(aspect),
        projection: Projection::Perspective,
        render_target: target,
        viewport: None,
        z_near: 0.01,
        z_far: 10.0,
    });
    // the gun takes the shade of where the player stands
    let eye = g.camera().0;
    let in_shade = settings.shadows
        && !g
            .world
            .line_of_sight(eye, eye + crate::mesh::LIGHT_DIR.normalize() * 120.0);
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: None,
        textures: false,
        tint: Vec3::from_array(g.colours().2)
            * if in_shade {
                vec3(0.74, 0.77, 0.9)
            } else {
                Vec3::ONE
            },
    });
    set_camera(&cam);
    mats.set_view(Vec3::ZERO, Color::new(0.0, 0.0, 0.0, 1.0), 100.0, 200.0);
    draw_viewmodel(&vm, mats, settings);
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: None,
        textures: false,
        tint: Vec3::ONE,
    });
}

fn draw_viewmodel(vm: &VmState, mats: &Materials, settings: &Settings) {
    use std::f32::consts::PI;
    let w = vm.weapon;
    if w == WeaponId::Bow && !vm.bare {
        draw_bow(vm, mats, settings);
        return;
    }
    let def = w.def();
    let ads = vm.ads;
    let hip = vec3(0.26, -0.27, -0.66);
    // line the top of the sights up just under the screen centre
    let parts = models::gun_parts_full(w, vm.sight, vm.mods);
    let top = parts.iter().map(|p| p.c.y + p.h.y).fold(0.1, f32::max);
    // (a red dot: look through the middle of its window)
    let top = if vm.sight == 1 && !def.scoped {
        top - 0.022 - 0.0035
    } else {
        top
    };
    let ads_pos = vec3(0.0, -top * 0.85 - 0.006, -0.5);
    let mut pos = hip.lerp(ads_pos, ads);
    let mut pitch = 0.0f32;
    let mut yaw = 0.0f32;
    let mut roll = 0.0f32;
    // a bow is raised left of the line of sight and canted, never across the eye; the
    // arrow comes back with the string
    let bow = w.draw_time() > 0.0;
    let mut nock = Vec3::ZERO;
    if bow {
        let k = smooth(ads.max(vm.draw));
        pos = hip.lerp(vec3(-0.17, -0.12, -0.6), k);
        roll -= 0.38 * k;
        yaw += 0.06 * k;
        nock = vec3(0.0, 0.0, 0.12 * smooth(vm.draw));
    }
    // bob & sway
    pos += vec3(
        vm.bob_phase.sin() * 0.012,
        -(vm.bob_phase.cos().abs()) * 0.016,
        0.0,
    ) * vm.bob;
    pos += vec3(-vm.sway.x, vm.sway.y, 0.0) * if bow { 1.0 } else { 1.0 - ads * 0.7 };
    // recoil: kick back and up, with a little random-looking roll
    pos.z += vm.recoil * 0.035;
    pitch += vm.recoil * 0.06;
    roll += (vm.recoil * 9.0).sin() * vm.recoil * 0.02;
    // sprint: gun across the chest, bouncing with the stride
    if vm.sprint > 0.001 {
        let k = vm.sprint * vm.sprint * (3.0 - 2.0 * vm.sprint);
        pos += vec3(-0.04, -0.06, 0.04) * k;
        pos += vec3(
            vm.bob_phase.sin() * 0.025,
            -(vm.bob_phase.cos().abs()) * 0.03,
            0.0,
        ) * k;
        yaw += 0.7 * k;
        roll += (0.25 + vm.bob_phase.sin() * 0.05) * k;
        pitch -= 0.15 * k;
    }
    // reload: tilt the gun, pull the magazine, slap a new one in, rack the bolt
    let mut mag_off = nock;
    let mut hand_to_mag = 0.0f32;
    let mut pump = 0.0f32;
    let shotgun = def.class == WeaponClass::Shotgun;
    if let Some(t) = vm.reload {
        let tilt = smooth(t / 0.12) * (1.0 - smooth((t - 0.86) / 0.14));
        pitch += tilt * 0.22;
        roll += tilt * 0.55;
        yaw += tilt * 0.12;
        pos += vec3(-0.05, -0.03, 0.03) * tilt;
        if shotgun {
            // feed shells one by one into the loading port, then pump
            if (0.08..0.82).contains(&t) {
                let ph = ((t - 0.08) / 0.74 * 4.0).fract();
                hand_to_mag = (ph * PI).sin();
            }
            if t > 0.84 {
                pump = ((t - 0.84) / 0.14 * PI).sin().max(0.0);
            }
        } else {
            let out = smooth((t - 0.14) / 0.18);
            let back_in = smooth((t - 0.44) / 0.2);
            let drop = out * (1.0 - back_in);
            mag_off = vec3(0.02 * drop, -0.5 * drop, 0.1 * drop);
            hand_to_mag = smooth((t - 0.08) / 0.1) * (1.0 - smooth((t - 0.66) / 0.1));
            // magazine seats with a jolt
            if (0.64..0.74).contains(&t) {
                let k = ((t - 0.64) / 0.1 * PI).sin();
                pos.y += 0.014 * k;
                pitch += 0.04 * k;
            }
            // charging handle / bolt: the gun kicks back
            if (0.78..0.92).contains(&t) {
                let k = ((t - 0.78) / 0.14 * PI).sin();
                pos.z += 0.035 * k;
                roll -= 0.08 * k;
            }
        }
    }
    // weapon raise / switch
    if vm.raise > 0.0 {
        let k = smooth(vm.raise);
        pos.y -= k * 0.35;
        pitch -= k * 0.8;
        roll += k * 0.3;
    }
    // knife / grenade: lower the gun out of the way
    let knife = vm.knife;
    if knife.is_some() || vm.throwing {
        let k = knife
            .map(|t| (t * PI).sin().min(1.0) * 1.4)
            .unwrap_or(1.0)
            .min(1.0);
        pos.y -= 0.25 * k;
        pos.x -= 0.08 * k;
        pitch -= 0.6 * k;
    }
    let base = trs(pos, yaw, pitch, roll) * Mat4::from_scale(Vec3::splat(0.85));
    let mut m = ToonMesh::new();
    let ow = if settings.outlines { 0.004 } else { 0.0 };
    for p in parts.iter().filter(|_| !vm.bare) {
        let c = if p.mag {
            p.c + mag_off
        } else if p.pump {
            p.c + vec3(0.0, 0.0, pump * 0.1)
        } else {
            p.c
        };
        m.boxed(&(base * Mat4::from_translation(c)), p.h, p.col, ow);
    }
    // arms
    let sleeve = vm.sleeve;
    let grip = base.transform_point3(vec3(0.0, -0.03, 0.02));
    let fore_rest = models::fore_grip(w) + vec3(0.0, 0.0, pump * 0.1);
    let mag_spot = if shotgun {
        vec3(0.02, 0.0, -0.12)
    } else {
        models::gun_mag(w)
            .map(|g| g.0 + mag_off - vec3(0.0, 0.06, 0.0))
            .unwrap_or(fore_rest)
    };
    let fore = base.transform_point3(fore_rest.lerp(mag_spot, hand_to_mag));
    let gun_hands: &[(Vec3, Vec3)] = if vm.bare {
        &[]
    } else {
        &[
            (grip, vec3(0.38, -0.55, -0.1)),
            (fore, vec3(-0.3, -0.6, -0.2)),
        ]
    };
    for &(hand, shoulder) in gun_hands {
        let mid = (hand + shoulder) * 0.5;
        let d = hand - shoulder;
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, d.normalize());
        m.boxed(
            &Mat4::from_rotation_translation(rot, mid),
            vec3(0.036, 0.036, d.length() * 0.5),
            sleeve,
            ow,
        );
        m.sphere(&Mat4::from_translation(hand), 0.045, vm.hand, ow);
    }
    // a shell in the off hand while loading the shotgun
    if shotgun && hand_to_mag > 0.05 {
        m.boxed(
            &(Mat4::from_translation(fore + vec3(0.0, 0.03, 0.0))),
            vec3(0.012, 0.012, 0.03),
            [220, 50, 40],
            ow,
        );
    }
    // knife slash: a sweeping arc from right to left
    let mut swoosh = crate::mesh::MeshBuilder::new();
    if knife.is_some() || vm.bare {
        let t = knife.unwrap_or(0.0);
        let knife_at = |t: f32| {
            let e = smooth(t * 1.15);
            let s = (e * PI).sin();
            (
                vec3(0.32 - 0.6 * e, -0.06 - 0.06 * s, -0.32 - 0.18 * s),
                0.9 - 1.8 * e,
            )
        };
        // (empty-handed: the knife held ready, low on the right)
        let (kp, ky) = match knife {
            Some(_) => knife_at(t),
            None => (
                vec3(0.2, -0.12, -0.5) + vec3(0.0, (vm.bob_phase * 2.0).sin() * 0.01 * vm.bob, 0.0),
                0.35,
            ),
        };
        let kb = trs(kp, ky, -0.15, -0.5);
        m.boxed(&kb, vec3(0.012, 0.025, 0.12), [220, 225, 235], ow);
        m.boxed(
            &(kb * Mat4::from_translation(vec3(0.0, 0.0, 0.14))),
            vec3(0.018, 0.03, 0.05),
            [60, 50, 40],
            ow,
        );
        m.sphere(
            &(kb * Mat4::from_translation(vec3(0.0, 0.0, 0.16))),
            0.045,
            vm.hand,
            ow,
        );
        // arm to the knife hand
        let hand = kb.transform_point3(vec3(0.0, 0.0, 0.16));
        let shoulder = vec3(0.38, -0.55, -0.1);
        let d = hand - shoulder;
        m.boxed(
            &Mat4::from_rotation_translation(
                Quat::from_rotation_arc(Vec3::NEG_Z, d.normalize()),
                (hand + shoulder) * 0.5,
            ),
            vec3(0.036, 0.036, d.length() * 0.5),
            sleeve,
            ow,
        );
        // motion trail
        if knife.is_some() && (0.1..0.75).contains(&t) {
            let n = 8;
            for i in 0..n {
                let a = t - 0.2 * (i as f32 / n as f32);
                let b = t - 0.2 * ((i + 1) as f32 / n as f32);
                let (pa, ya) = knife_at(a.max(0.0));
                let (pb, yb) = knife_at(b.max(0.0));
                let tip = |p: Vec3, y: f32| {
                    trs(p, y, -0.15, -0.5).transform_point3(vec3(0.0, 0.0, -0.12))
                };
                let alpha = (150.0 * (1.0 - i as f32 / n as f32)) as u8;
                swoosh.add_quad([pa, tip(pa, ya), tip(pb, yb), pb], [255, 255, 255, alpha]);
            }
        }
    }
    // grenade in hand
    if vm.throwing {
        let gpos = vec3(0.16, -0.15, -0.3);
        m.sphere(&Mat4::from_translation(gpos), 0.05, [70, 110, 60], ow);
        m.sphere(
            &Mat4::from_translation(gpos + vec3(0.02, -0.03, 0.03)),
            0.045,
            vm.hand,
            ow,
        );
    }
    mats.draw_toon(&m);
    // muzzle flash
    let mut f = swoosh;
    if vm.flash {
        let mp = base.transform_point3(models::muzzle(w));
        let s = 0.06 + def.heft * 0.05;
        for (a, b) in [
            (Vec3::X, Vec3::Y),
            (Vec3::Y, Vec3::NEG_X),
            (Vec3::NEG_X, Vec3::NEG_Y),
            (Vec3::NEG_Y, Vec3::X),
        ] {
            f.add_quad(
                [
                    mp,
                    mp + (a + b) * s * 0.4,
                    mp + a * s * 1.8,
                    mp + (a - b) * s * 0.4,
                ],
                [255, 220, 110, 230],
            );
        }
        f.add_sphere_ex(
            &Mat4::from_translation(mp),
            s * 0.6,
            [255, 250, 200],
            6,
            4,
            220,
            true,
        );
    }
    gl_use_material(&mats.fx);
    f.draw();
    gl_use_default_material();
}

/// Developer view (`--model-gallery`): every gun and a few soldiers side by side.
pub fn draw_model_gallery(mats: &Materials) {
    clear_background(Color::from_rgba(236, 230, 214, 255));
    let cam = Camera3D {
        position: vec3(0.0, 2.2, -9.5),
        target: vec3(0.0, 1.0, 0.0),
        up: Vec3::Y,
        fovy: 0.62,
        projection: Projection::Perspective,
        z_near: 0.1,
        z_far: 60.0,
        ..Default::default()
    };
    set_camera(&cam);
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: None,
        textures: false,
        tint: Vec3::ONE,
    });
    mats.set_view(cam.position, Color::new(0.0, 0.0, 0.0, 1.0), 100.0, 200.0);
    let mut m = ToonMesh::new();
    // guns: 3 rows of 5, seen from the side, barrels pointing right
    for (i, w) in WeaponId::all().enumerate() {
        let (col, row) = ((i % 5) as f32, (i / 5) as f32);
        let pos = vec3(4.4 - col * 2.2, 3.55 - row * 0.75, 2.0);
        let base =
            trs(pos, std::f32::consts::FRAC_PI_2, 0.0, 0.0) * Mat4::from_scale(Vec3::splat(1.7));
        // (GALLERY_SIGHTS=1: every gun with a battle royale sight, to check how they sit)
        if std::env::var("GALLERY_SIGHTS").is_ok() {
            let mods = [1 + (i % 2) as u8, 3, 4];
            for p in models::gun_parts_full(w, 1 + (i % 4) as u8, mods) {
                m.boxed(&(base * Mat4::from_translation(p.c)), p.h, p.col, 0.012);
            }
        } else {
            models::add_gun(&mut m, &base, w, 0.012);
        }
    }
    // battle royale supplies along the front
    {
        use toon_shared::inventory::AmmoType;
        use toon_shared::protocol::LootKind;
        let mut kinds: Vec<LootKind> = AmmoType::ALL.iter().map(|a| LootKind::Ammo(*a)).collect();
        kinds.push(LootKind::Medkit);
        kinds.push(LootKind::Frag);
        kinds.push(LootKind::Smoke);
        kinds.extend((1..=4).map(LootKind::Sight));
        for lv in 1..=3 {
            kinds.push(LootKind::Armor(lv));
            kinds.push(LootKind::Helmet(lv));
            kinds.push(LootKind::Backpack(lv));
        }
        for (i, k) in kinds.into_iter().enumerate() {
            let (col, row) = (i % 9, i / 9);
            let x = 4.6 - col as f32 * 0.8 - row as f32 * 0.4;
            models::add_loot(&mut m, vec3(x, 2.0 + row as f32 * 0.45, 0.5), k, 0.0);
        }
    }
    // (GALLERY_CARS=1: a jeep and a boat in front)
    if std::env::var("GALLERY_CARS").is_ok() {
        use toon_shared::cars::{CarKind, CarState};
        for (kind, x, yaw) in [(CarKind::Jeep, 2.0, 0.9), (CarKind::Boat, -2.2, -0.9)] {
            let s = CarState {
                pos: vec3(x, 0.0, -2.5),
                yaw,
                speed: 8.0,
                ..Default::default()
            };
            models::add_car(&mut m, kind, &s, 100, 0.0);
        }
        models::add_airdrop(&mut m, vec3(0.0, 0.0, 0.5), true, 0.0);
        models::add_airdrop(&mut m, vec3(-4.0, 1.0, 2.0), false, 0.0);
    }
    // soldiers of both teams
    let looks = [
        (
            Team::Allies,
            0u8,
            WeaponId::Uar15,
            Stance::Stand,
            vec3(2.7, 0.0, -1.5),
        ),
        (
            Team::Allies,
            5,
            WeaponId::Vector,
            Stance::Crouch,
            vec3(0.9, 0.0, -1.5),
        ),
        (
            Team::Axis,
            2,
            WeaponId::Ak12,
            Stance::Stand,
            vec3(-0.9, 0.0, -1.5),
        ),
        (
            Team::Axis,
            9,
            WeaponId::Negev,
            Stance::Stand,
            vec3(-2.7, 0.0, -1.5),
        ),
        (
            Team::Allies,
            6,
            WeaponId::Awm,
            Stance::Prone,
            vec3(2.6, 0.0, -3.6),
        ),
    ];
    // (GALLERY_SKIN=N: all of them that character, bent the way `--bones` says)
    let skin = std::env::var("GALLERY_SKIN").ok();
    let skin = skin.and_then(|s| s.parse().ok());
    m.gpu_bones = mats.bends();
    for (k, (team, look, weapon, stance, pos)) in looks.iter().enumerate() {
        if let Some(s) = skin {
            soldier::set_skin(*look, s);
        }
        let pose = SoldierPose {
            pos: *pos,
            yaw: if *stance == Stance::Prone {
                -1.3
            } else {
                -0.45
            },
            pitch: -0.15,
            stance: *stance,
            team: *team,
            weapon: *weapon,
            look: *look,
            time: 0.0,
            // one walks, one sprints
            phase: k as f32 * 0.9,
            walk: if (2..=3).contains(&k) { 1.0 } else { 0.0 },
            sprint: if k == 3 { 1.0 } else { 0.0 },
            has_bomb: k == 3,
            melee: 0.0,
            reload: None,
            outline: soldier::OUTLINE,
            tilt: Quat::IDENTITY,
            bare: false,
            detail: Detail::Near,
            flinch: 0.0,
            sided: false,
        };
        soldier::add_soldier(&mut m, &pose);
    }
    // a smoke cloud and a smoke grenade
    models::add_smoke_cloud(
        &mut m,
        vec3(-4.2, toon_shared::consts::SMOKE_LIFT, 3.5),
        6.0,
        1,
        0.0,
    );
    models::add_smoke_grenade(&mut m, vec3(-1.6, 0.15, -4.0), 0.3);
    // a fallen soldier: a ragdoll simulated for a moment on flat ground
    let mut flat = toon_shared::maps::build(toon_shared::map::MapId::Wreck);
    flat.boxes.retain(|b| b.max.y <= 0.01);
    let world = toon_shared::physics::World::from_map(&flat);
    let mut rng = toon_shared::rng::Rng::new(7);
    let blow = crate::ragdoll::DeathBlow {
        cause: toon_shared::weapons::Cause::Weapon(WeaponId::Uar15),
        headshot: false,
        from: Some(vec3(5.0, 1.0, -4.6)),
    };
    let mut rd = crate::ragdoll::Ragdoll::new(
        vec3(0.6, 0.0, -4.6),
        2.6,
        Stance::Stand,
        Vec3::ZERO,
        Team::Axis,
        blow,
        &mut rng,
    );
    for _ in 0..90 {
        rd.update(&world, 1.0 / 60.0);
    }
    rd.draw(&mut m, 3, 0.0, rd.team);
    mats.draw_toon(&m);
    set_default_camera();
}

/// A character turning slowly inside `rect` (screen pixels): the chooser's preview.
pub fn draw_skin_preview(mats: &Materials, skin: u8, rect: Rect, t: f32) {
    draw_character(
        mats,
        (skin, Team::Allies, WeaponId::Uar15),
        rect,
        t,
        None,
        0.0,
    );
}

/// The best of the match on their stand, in `rect`: a character (0 = the side's uniform),
/// who cheers now and then if they have a body of their own.
pub fn draw_mvp(mats: &Materials, who: (u8, Team, WeaponId), rect: Rect, t: f32) {
    let act = soldier::Act::on_stand(who.0, t);
    // (room to jump)
    let back = f32::from(toon_shared::skins::own_body(who.0)) * 0.5;
    draw_character(mats, who, rect, t, act, back);
}

/// A character turning slowly in `rect`, with a gun or doing `act`, seen from `back` (m)
/// further off.
fn draw_character(
    mats: &Materials,
    (skin, team, weapon): (u8, Team, WeaponId),
    rect: Rect,
    t: f32,
    act: Option<(soldier::Act, f32)>,
    back: f32,
) {
    let dpi = screen_dpi_scale();
    let vp = (
        (rect.x * dpi) as i32,
        ((screen_height() - rect.y - rect.h) * dpi) as i32,
        (rect.w * dpi) as i32,
        (rect.h * dpi) as i32,
    );
    let cam = Camera3D {
        position: vec3(0.0, 1.2, -4.8 - back),
        target: vec3(0.0, 0.92 + back * 0.25, 0.0),
        up: Vec3::Y,
        fovy: 0.55,
        aspect: Some(rect.w / rect.h.max(1.0)),
        projection: Projection::Perspective,
        render_target: None,
        viewport: Some(vp),
        z_near: 0.1,
        z_far: 20.0,
    };
    set_camera(&cam);
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: None,
        textures: false,
        tint: Vec3::ONE,
    });
    mats.set_view(cam.position, Color::new(0.0, 0.0, 0.0, 1.0), 100.0, 200.0);
    // a spare player id carries the chosen character
    const PREVIEW: u8 = 255;
    soldier::set_skin(PREVIEW, skin);
    let mut m = ToonMesh::new();
    soldier::add_acting(
        &mut m,
        &SoldierPose {
            pos: Vec3::ZERO,
            yaw: std::f32::consts::PI + t * 0.7,
            pitch: 0.0,
            stance: Stance::Stand,
            team,
            weapon,
            look: PREVIEW,
            time: t,
            phase: 0.0,
            walk: 0.0,
            sprint: 0.0,
            has_bomb: false,
            melee: 0.0,
            reload: None,
            outline: soldier::OUTLINE,
            tilt: Quat::IDENTITY,
            bare: false,
            detail: Detail::Fine,
            flinch: 0.0,
            sided: false,
        },
        act,
    );
    mats.draw_toon(&m);
    set_default_camera();
}

/// Where the players stand in the battle royale lobby: we in the middle, the squad on
/// both sides and a step back.
pub const LOBBY_SPOTS: [(f32, f32); 4] = [(0.0, 0.0), (-1.35, 0.7), (1.35, 0.7), (-2.6, 1.5)];

/// The lobby's camera; `zoom` 0..1 brings it up to our character.
fn lobby_camera(zoom: f32) -> Camera3D {
    let z = zoom.clamp(0.0, 1.0);
    Camera3D {
        position: vec3(0.0, 1.6, -8.4).lerp(vec3(0.0, 1.3, -3.6), z),
        target: vec3(0.0, 1.05, 0.0).lerp(vec3(0.0, 0.95, 0.0), z),
        up: Vec3::Y,
        fovy: 0.62,
        aspect: Some(screen_width() / screen_height().max(1.0)),
        projection: Projection::Perspective,
        render_target: None,
        viewport: None,
        z_near: 0.1,
        z_far: 60.0,
    }
}

/// A point of the lobby scene on the screen (for the names under the players).
pub fn lobby_screen_pos(p: Vec3, zoom: f32) -> Vec2 {
    let m = lobby_camera(zoom).matrix();
    let c = m * p.extend(1.0);
    let n = c.truncate() / c.w.max(1e-4);
    vec2(
        (n.x * 0.5 + 0.5) * screen_width(),
        (0.5 - n.y * 0.5) * screen_height(),
    )
}

/// The battle royale lobby: the players (look id, character) standing on their podiums
/// over a darkened view of the island.
/// `turn`: how far our own character is turned round by the player; `horde`: a siege is
/// chosen, and those it is against come up behind.
pub fn draw_lobby_scene(
    mats: &Materials,
    cast: &[(u8, u8)],
    t: f32,
    turn: f32,
    zoom: f32,
    horde: bool,
) {
    // the island behind, dimmed, with a warm light from below
    draw_rectangle(
        0.0,
        0.0,
        screen_width(),
        screen_height(),
        Color::new(0.04, 0.06, 0.1, 0.72),
    );
    let cam = lobby_camera(zoom);
    set_camera(&cam);
    mats.set_lighting(&crate::mesh::Lighting {
        shadow: None,
        textures: false,
        tint: Vec3::ONE,
    });
    mats.set_view(cam.position, Color::new(0.0, 0.0, 0.0, 1.0), 100.0, 200.0);
    let mut m = ToonMesh::new();
    for (k, &(look, skin)) in cast.iter().take(LOBBY_SPOTS.len()).enumerate() {
        let (x, z) = LOBBY_SPOTS[k];
        let pos = vec3(x, 0.0, z);
        // (whoever has something to play with takes it out now and then)
        let act = soldier::Act::in_lobby(skin, t + k as f32 * 7.0);
        // the podium
        let top = if k == 0 {
            [235, 190, 60]
        } else {
            [70, 90, 130]
        };
        m.fill.add_box(
            &Mat4::from_translation(pos + vec3(0.0, -0.12, 0.0)),
            vec3(0.6, 0.12, 0.6),
            soldier::shone_on(top, skin, act),
        );
        m.fill.add_box(
            &Mat4::from_translation(pos + vec3(0.0, -0.3, 0.0)),
            vec3(0.66, 0.08, 0.66),
            [40, 46, 62],
        );
        soldier::set_skin(look, skin);
        // each stands a little differently, turned a bit towards the middle
        let turn = x * 0.12 + (t * 0.4 + k as f32).sin() * 0.06 + if k == 0 { turn } else { 0.0 };
        soldier::add_acting(
            &mut m,
            &SoldierPose {
                pos,
                yaw: turn,
                pitch: 0.0,
                stance: Stance::Stand,
                team: Team::Allies,
                weapon: WeaponId::Uar15,
                look,
                time: t + k as f32 * 1.7,
                phase: 0.0,
                walk: 0.0,
                sprint: 0.0,
                has_bomb: false,
                melee: 0.0,
                reload: None,
                outline: soldier::OUTLINE,
                tilt: Quat::IDENTITY,
                bare: false,
                detail: Detail::Fine,
                flinch: 0.0,
                sided: false,
            },
            act,
        );
    }
    // (behind the squad, in the places it leaves free)
    let spots = [(-1.35, 1.2, 0.25), (1.35, 1.2, -0.2)];
    for (k, &(x, z, yaw)) in spots.iter().enumerate().skip(cast.len().max(1) - 1) {
        if !horde {
            break;
        }
        const HORDE: u8 = 248;
        let look = HORDE + k as u8;
        soldier::set_skin(look, toon_shared::skins::ZOMBIE);
        for (y, half, c) in [(-0.45, 0.52, [92, 84, 70]), (-0.59, 0.58, [52, 50, 46])] {
            m.fill.add_box(
                &Mat4::from_translation(vec3(x, y, z)),
                vec3(half, 0.07, half),
                c,
            );
        }
        // now and then one of them reaches for us
        let t = (t + k as f32 * 9.0).rem_euclid(18.0);
        let swing = (t - 1.0) / soldier::melee_time(look) as f32;
        // and in between it looks about, or does something of its own
        let act = [(soldier::Act::Special, 5.0), (soldier::Act::Emote, 13.0)]
            .into_iter()
            .map(|(a, from)| (a, t - from))
            .find(|(a, since)| (0.0..a.time(toon_shared::skins::ZOMBIE)).contains(since));
        soldier::add_zombie(
            &mut m,
            &SoldierPose {
                pos: vec3(x, -0.38, z),
                yaw,
                pitch: 0.0,
                stance: Stance::Stand,
                team: Team::Axis,
                weapon: WeaponId::Uar15,
                look,
                time: t + k as f32 * 1.1,
                phase: 0.0,
                walk: 0.0,
                sprint: 0.0,
                has_bomb: false,
                melee: if (0.0..1.0).contains(&swing) {
                    swing
                } else {
                    0.0
                },
                reload: None,
                outline: soldier::OUTLINE * 0.6,
                tilt: Quat::IDENTITY,
                bare: true,
                detail: Detail::Fine,
                flinch: 0.0,
                sided: false,
            },
            act,
        );
    }
    mats.draw_toon(&m);
    set_default_camera();
}

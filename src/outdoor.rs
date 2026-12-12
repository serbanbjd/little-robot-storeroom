//! The yard outside the loading bay: rolling hills, dirt paths, a pond, trees,
//! rocks and a fence around it all. The robot can drive anywhere inside the
//! fence; the terrain is a height grid that both the mesh and the robot's
//! physics read, so the wheels always sit exactly on the ground.

use crate::build::{Builder, Surface};
use crate::scene::{FRONT_Z, HALF_D, HALF_W, ROOM2_MAX_X, WALL_H};
use crate::textures::{fbm, hash};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;

/// Outer face of the loading bay's right wall: everything past it is outdoors.
pub const EXIT_X: f32 = ROOM2_MAX_X + 0.3;
/// The loading-bay door to the yard: its span along z, and its height.
pub const EXIT_Z: (f32, f32) = (1.3, 3.9);
pub const EXIT_H: f32 = 2.9;
/// The fenced yard the robot can roam (x, z).
pub const YARD_MIN: Vec2 = Vec2::new(EXIT_X, -32.0);
pub const YARD_MAX: Vec2 = Vec2::new(100.0, 38.0);
/// Top of the lookout knoll, where the mailbox stands.
pub const KNOLL: Vec2 = Vec2::new(84.0, -14.0);
const KNOLL_H: f32 = 3.4;
const POND: Vec2 = Vec2::new(70.0, 22.0);
const POND_R: f32 = 6.5;
const POND_LEVEL: f32 = 0.3;
const BENCH: Vec2 = Vec2::new(POND.x - 3.0, POND.y - POND_R - 1.6);
const SIGNPOST: Vec2 = Vec2::new(35.2, 7.4);
/// Stepping stones: x, z, radius, and height above the ground around them.
const SLABS: [(f32, f32, f32, f32); 5] =
    [(44.0, -4.5, 1.3, 0.3), (46.4, -5.6, 1.1, 0.7), (66.0, -4.0, 1.4, 0.3), (79.0, 14.0, 1.2, 0.35), (52.0, 24.0, 1.3, 0.3)];
/// Sky and fog colour.
pub const SKY: Color = Color::srgb(0.66, 0.83, 0.93);

// The terrain grid (covers far more than the yard, so the world never ends in view).
const TX0: f32 = -34.0;
const TZ0: f32 = -126.0;
const STEP: f32 = 1.0;
const NX: usize = 187;
const NZ: usize = 179;

/// Dirt paths, as polylines of (x, z) points.
const PATHS: [&[(f32, f32)]; 4] = [
    // from the door up to the mailbox on the knoll
    &[(22.0, 2.6), (30.0, 2.6), (38.0, 4.0), (48.0, 0.0), (58.0, -6.0), (68.0, -10.0), (78.0, -13.0), (84.0, -13.5)],
    // fork to the pond
    &[(38.0, 4.0), (46.0, 12.0), (56.0, 18.0), (63.5, 20.5)],
    // the long loop round the back
    &[(58.0, -6.0), (60.0, -17.0), (70.0, -25.0), (85.0, -26.0), (93.0, -18.0), (92.0, -4.0), (86.0, -11.0)],
    // from the pond round to the loop
    &[(75.0, 26.0), (84.0, 27.0), (92.0, 20.0), (94.0, 8.0), (92.0, -4.0)],
];

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from `p` to an axis-aligned rectangle (0 inside).
fn dist_rect(p: Vec2, min: Vec2, max: Vec2) -> f32 {
    (min - p).max(p - max).max(Vec2::ZERO).length()
}

fn dist_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Distance to the nearest path centre line. The lookup point is nudged by
/// some noise so the paths wander instead of running dead straight.
pub fn path_dist(p: Vec2) -> f32 {
    if dist_rect(p, YARD_MIN - Vec2::splat(4.0), YARD_MAX) > 0.0 {
        return f32::MAX;
    }
    let wobble = Vec2::new(
        fbm(p.x / 7.0 + 11.0, p.y / 7.0, 2, 4096) - 0.5,
        fbm(p.x / 7.0, p.y / 7.0 + 23.0, 2, 4096) - 0.5,
    ) * 2.2;
    let q = p + wobble * smoothstep(EXIT_X, EXIT_X + 6.0, p.x);
    let mut d = f32::MAX;
    for path in PATHS {
        for w in path.windows(2) {
            d = d.min(dist_segment(q, w[0].into(), w[1].into()));
        }
    }
    d
}

const PATH_HALF_W: f32 = 1.35;

/// Terrain height from first principles; only used to fill the grid.
fn raw_height(p: Vec2) -> f32 {
    let n = fbm(p.x / 26.0 + 40.0, p.y / 26.0 + 40.0, 2, 4096);
    let mut h = 3.8 * (n - 0.45);

    // the lookout knoll: a flat top with gentle sides
    let k = 1.0 - smoothstep(3.0, 20.0, p.distance(KNOLL));
    h += (KNOLL_H - h) * k;

    // the pond: level ground around it, then a shallow bowl
    let d = p.distance(POND);
    let k = 1.0 - smoothstep(POND_R, POND_R + 8.0, d);
    h += (POND_LEVEL - h) * k;
    h -= 0.6 * (1.0 - (d / POND_R).powi(2)).max(0.0);

    // flat around the building, so the rooms sit level on the ground
    let building = dist_rect(
        p,
        Vec2::new(-HALF_W - 0.6, -HALF_D - 0.6),
        Vec2::new(EXIT_X, FRONT_Z + 0.3),
    );
    h *= smoothstep(1.5, 13.0, building);

    // bigger hills beyond the fence hide the edge of the world
    let outside = dist_rect(p, Vec2::new(-12.0, YARD_MIN.y), YARD_MAX);
    let far = smoothstep(3.0, 45.0, outside);
    h += far * (5.0 + 5.0 * fbm(p.x / 18.0, p.y / 18.0 + 9.0, 2, 4096));
    h - 0.04
}

pub struct Terrain {
    heights: Vec<f32>,
}

impl Terrain {
    fn new() -> Self {
        let mut heights = Vec::with_capacity(NX * NZ);
        for iz in 0..NZ {
            for ix in 0..NX {
                heights.push(raw_height(Vec2::new(TX0 + ix as f32 * STEP, TZ0 + iz as f32 * STEP)));
            }
        }
        Terrain { heights }
    }

    fn at(&self, ix: usize, iz: usize) -> f32 {
        self.heights[iz * NX + ix]
    }

    /// Height of the ground mesh at (x, z): interpolated over the same two
    /// triangles per grid cell that the mesh draws.
    pub fn height(&self, p: Vec2) -> f32 {
        let fx = ((p.x - TX0) / STEP).clamp(0.0, NX as f32 - 1.001);
        let fz = ((p.y - TZ0) / STEP).clamp(0.0, NZ as f32 - 1.001);
        let (ix, iz) = (fx as usize, fz as usize);
        let (u, v) = (fx - ix as f32, fz - iz as f32);
        let (h00, h10) = (self.at(ix, iz), self.at(ix + 1, iz));
        let (h01, h11) = (self.at(ix, iz + 1), self.at(ix + 1, iz + 1));
        if u + v <= 1.0 {
            h00 + (h10 - h00) * u + (h01 - h00) * v
        } else {
            h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - v)
        }
    }

    /// Slope of the ground (rise per metre along x and z).
    pub fn gradient(&self, p: Vec2) -> Vec2 {
        let d = 0.5;
        Vec2::new(
            self.height(p + Vec2::X * d) - self.height(p - Vec2::X * d),
            self.height(p + Vec2::Y * d) - self.height(p - Vec2::Y * d),
        ) / (2.0 * d)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let g = self.gradient(p);
        Vec3::new(-g.x, 1.0, -g.y).normalize()
    }
}

pub fn terrain() -> &'static Terrain {
    static TERRAIN: OnceLock<Terrain> = OnceLock::new();
    TERRAIN.get_or_init(Terrain::new)
}

pub fn is_outdoors(p: Vec2) -> bool {
    p.x > EXIT_X
}

/// Height of the bare ground: the rooms' floor indoors, the terrain outside.
pub fn base_height(p: Vec2) -> f32 {
    if is_outdoors(p) { terrain().height(p) } else { 0.0 }
}

/// How the ground under the robot changes its top speed when it drives in
/// direction `dir`: slower uphill, quicker downhill, and quicker on a path.
pub fn speed_factor(p: Vec2, dir: Vec2) -> f32 {
    if !is_outdoors(p) {
        return 1.0;
    }
    let grade = terrain().gradient(p).dot(dir);
    let slope = (1.0 - 1.2 * grade).clamp(0.55, 1.25);
    let surface = if path_dist(p) < PATH_HALF_W { 1.2 } else { 1.0 };
    slope * surface
}

// ---------------------------------------------------------------- ground look

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Colour of the ground at a point (sRGB): grass, dirt paths, sand by the pond.
fn ground_color(p: Vec2) -> [f32; 3] {
    let t = terrain();
    let patch = fbm(p.x / 9.0, p.y / 9.0 + 5.0, 3, 4096);
    let fine = fbm(p.x * 1.3, p.y * 1.3, 2, 4096);
    let mut c = mix([0.42, 0.66, 0.33], [0.60, 0.78, 0.38], patch);
    // sunnier, drier grass on the hilltops
    c = mix(c, [0.72, 0.80, 0.42], smoothstep(1.5, 5.0, t.height(p)) * 0.6);
    let shade = 0.94 + 0.12 * fine;
    c = [c[0] * shade, c[1] * shade, c[2] * shade];

    let d = path_dist(p);
    if d < PATH_HALF_W + 1.0 {
        let ragged = d + (fine - 0.5) * 0.7;
        let dirt = mix([0.74, 0.60, 0.42], [0.84, 0.72, 0.52], fbm(p.x * 0.8, p.y * 0.8, 3, 4096));
        c = mix(c, dirt, 1.0 - smoothstep(PATH_HALF_W - 0.35, PATH_HALF_W + 0.25, ragged));
    }
    let pond = p.distance(POND);
    if pond < POND_R + 3.0 {
        let sand = [0.90, 0.82, 0.60];
        c = mix(c, sand, 1.0 - smoothstep(POND_R - 0.6, POND_R + 1.6, pond + (fine - 0.5) * 1.2));
    }
    c
}

/// The whole ground painted into one image, stretched over the terrain mesh.
pub fn ground_image() -> Image {
    const SIZE: u32 = 2048;
    let (w, d) = ((NX - 1) as f32 * STEP, (NZ - 1) as f32 * STEP);
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let p = Vec2::new(
                TX0 + (x as f32 + 0.5) / SIZE as f32 * w,
                TZ0 + (y as f32 + 0.5) / SIZE as f32 * d,
            );
            let c = ground_color(p);
            data.extend_from_slice(&[
                (c[0].clamp(0.0, 1.0) * 255.0) as u8,
                (c[1].clamp(0.0, 1.0) * 255.0) as u8,
                (c[2].clamp(0.0, 1.0) * 255.0) as u8,
                255,
            ]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn terrain_mesh(t: &Terrain) -> Mesh {
    let mut positions = Vec::with_capacity(NX * NZ);
    let mut normals = Vec::with_capacity(NX * NZ);
    let mut uvs = Vec::with_capacity(NX * NZ);
    for iz in 0..NZ {
        for ix in 0..NX {
            let p = Vec2::new(TX0 + ix as f32 * STEP, TZ0 + iz as f32 * STEP);
            positions.push([p.x, t.at(ix, iz), p.y]);
            normals.push(t.normal(p).to_array());
            uvs.push([ix as f32 / (NX - 1) as f32, iz as f32 / (NZ - 1) as f32]);
        }
    }
    let mut indices = Vec::with_capacity((NX - 1) * (NZ - 1) * 6);
    for iz in 0..NZ - 1 {
        for ix in 0..NX - 1 {
            let a = (iz * NX + ix) as u32;
            let (b, c, d) = (a + 1, a + NX as u32, a + NX as u32 + 1);
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

// ---------------------------------------------------------------- low-poly props

/// A primitive painted one colour (as vertex colours) and moved into place,
/// ready to be merged with others into a single mesh.
fn tinted(mesh: impl Into<Mesh>, color: Color, t: Transform) -> Mesh {
    let mut m: Mesh = mesh.into();
    let c = color.to_linear().to_f32_array();
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![c; m.count_vertices()]);
    m.transformed_by(t)
}

/// Merge parts into one faceted (flat-shaded) mesh.
fn low_poly(parts: Vec<Mesh>) -> Mesh {
    let mut it = parts.into_iter();
    let mut m = it.next().expect("at least one part");
    for p in it {
        m.merge(&p).expect("parts share the same attributes");
    }
    m.with_duplicated_vertices().with_computed_flat_normals()
}

fn blob(r: f32) -> Mesh {
    Sphere::new(r).mesh().ico(1).expect("valid icosphere")
}

fn pine(greens: [Color; 3]) -> Mesh {
    let bark = Color::srgb(0.45, 0.31, 0.22);
    low_poly(vec![
        tinted(Cylinder::new(0.17, 1.3).mesh().resolution(6), bark, Transform::from_xyz(0.0, 0.65, 0.0)),
        tinted(Cone::new(1.3, 1.8).mesh().resolution(7), greens[0], Transform::from_xyz(0.0, 1.95, 0.0)),
        tinted(Cone::new(1.02, 1.6).mesh().resolution(7), greens[1], Transform::from_xyz(0.0, 2.95, 0.0)),
        tinted(Cone::new(0.72, 1.4).mesh().resolution(7), greens[2], Transform::from_xyz(0.0, 3.9, 0.0)),
    ])
}

fn round_tree(leaf: Color, leaf2: Color) -> Mesh {
    let bark = Color::srgb(0.50, 0.36, 0.25);
    low_poly(vec![
        tinted(Cylinder::new(0.2, 1.9).mesh().resolution(6), bark, Transform::from_xyz(0.0, 0.95, 0.0)),
        tinted(blob(1.35), leaf, Transform::from_xyz(0.0, 2.7, 0.0).with_scale(Vec3::new(1.0, 0.9, 1.0))),
        tinted(blob(0.95), leaf2, Transform::from_xyz(0.75, 3.2, 0.3)),
        tinted(blob(0.85), leaf, Transform::from_xyz(-0.65, 3.3, -0.35)),
    ])
}

fn bush(leaf: Color, leaf2: Color) -> Mesh {
    low_poly(vec![
        tinted(blob(0.55), leaf, Transform::from_xyz(0.0, 0.32, 0.0).with_scale(Vec3::new(1.0, 0.75, 1.0))),
        tinted(blob(0.4), leaf2, Transform::from_xyz(0.45, 0.25, 0.15)),
        tinted(blob(0.35), leaf, Transform::from_xyz(-0.35, 0.22, -0.25)),
    ])
}

fn flower(petal: Color) -> Mesh {
    let stem = Color::srgb(0.36, 0.60, 0.30);
    let mut parts = Vec::new();
    for (x, z, h) in [(0.0, 0.0, 0.3), (0.22, 0.1, 0.22), (-0.15, 0.2, 0.26), (0.05, -0.22, 0.2)] {
        parts.push(tinted(
            Cylinder::new(0.012, h).mesh().resolution(4),
            stem,
            Transform::from_xyz(x, h / 2.0, z),
        ));
        parts.push(tinted(blob(0.06), petal, Transform::from_xyz(x, h, z).with_scale(Vec3::new(1.0, 0.6, 1.0))));
    }
    low_poly(parts)
}

fn tuft() -> Mesh {
    let g = [Color::srgb(0.40, 0.66, 0.30), Color::srgb(0.50, 0.74, 0.34)];
    let mut parts = Vec::new();
    for (i, (x, z, lean)) in [(0.0, 0.0, 0.0), (0.1, 0.05, 0.35), (-0.09, 0.04, -0.3), (0.02, -0.1, 0.2)]
        .into_iter()
        .enumerate()
    {
        parts.push(tinted(
            Cone::new(0.05, 0.34).mesh().resolution(4),
            g[i % 2],
            Transform::from_xyz(x, 0.15, z).with_rotation(Quat::from_rotation_z(lean)),
        ));
    }
    low_poly(parts)
}

/// Scatter helper: one jittered candidate point per grid cell, with a few
/// random numbers to go with it.
fn scatter(cell: f32, min: Vec2, max: Vec2, salt: i32, mut f: impl FnMut(Vec2, [f32; 3])) {
    let (nx, nz) = (((max.x - min.x) / cell) as i32, ((max.y - min.y) / cell) as i32);
    for iz in 0..nz {
        for ix in 0..nx {
            let r = |k: i32| hash(ix * 7 + salt * 131 + k * 17, iz * 13 + salt * 57 + k * 29);
            let p = min + Vec2::new(ix as f32 + r(1), iz as f32 + r(2)) * cell;
            f(p, [r(3), r(4), r(5)]);
        }
    }
}

/// True where props should stay away: the door, the pond, the knoll top and
/// (with `margin`) the paths.
fn keep_clear(p: Vec2, margin: f32) -> bool {
    path_dist(p) < PATH_HALF_W + margin
        || p.distance(Vec2::new(EXIT_X, 2.6)) < 7.0
        || p.distance(POND) < POND_R + margin
        || p.distance(KNOLL) < 4.5
        || p.distance(BENCH) < 2.6
        || p.distance(SIGNPOST) < 1.5
        || SLABS.iter().any(|&(x, z, r, _)| p.distance(Vec2::new(x, z)) < r + 1.6)
}

fn in_yard(p: Vec2, margin: f32) -> bool {
    p.x > YARD_MIN.x + margin && p.x < YARD_MAX.x - margin && p.y > YARD_MIN.y + margin && p.y < YARD_MAX.y - margin
}

/// A tree that can turn see-through when it hides the robot.
#[derive(Component)]
pub struct Tree;

/// The solid and the see-through material shared by every tree.
#[derive(Resource)]
pub struct TreeMats {
    solid: Handle<StandardMaterial>,
    ghost: Handle<StandardMaterial>,
}

/// Trees standing between the camera and the robot turn see-through, and
/// solid again once the robot has moved on. They never change size or shape.
pub fn ghost_trees(
    mats: Option<Res<TreeMats>>,
    robots: Query<&Transform, With<crate::robot::Robot>>,
    cam: Single<&Transform, With<Camera3d>>,
    mut trees: Query<(&Transform, &mut MeshMaterial3d<StandardMaterial>), With<Tree>>,
) {
    let Some(mats) = mats else { return };
    let outside = |r: &&Transform| r.translation.x > EXIT_X - 3.0;
    let c = cam.translation;
    for (tf, mut mat) in &mut trees {
        // the camera looks down from the +z side, so only trees a little way
        // in front of a robot (towards the camera) can cover it
        let covering = robots.iter().filter(outside).any(|r| {
            let (dx, dz) = (tf.translation.x - r.translation.x, tf.translation.z - r.translation.z);
            dz > 0.8 && dz < 11.0 && dx.abs() < 1.6 + 0.16 * dz
        });
        // ...and so can trees right in front of the lens, which fill the screen
        let (dx, dz) = (tf.translation.x - c.x, tf.translation.z - c.z);
        let looming = dz > -5.5 && dz < 2.5 && dx.abs() < 6.5 && c.y < 12.0 && robots.iter().any(|r| outside(&r));
        let blocking = covering || looming;
        let want = if blocking { &mats.ghost } else { &mats.solid };
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
}

/// Height of the pond's surface.
const WATER_Y: f32 = POND_LEVEL - 0.19;

/// A ring spreading over the pond, or a droplet thrown up by a splash.
#[derive(Component)]
pub struct Ripple {
    age: f32,
    life: f32,
    /// Ring radius at birth and at the end of its life.
    radius: (f32, f32),
    /// Droplets only: current velocity.
    velocity: Option<Vec3>,
    material: Handle<StandardMaterial>,
}

#[derive(Resource)]
pub struct RippleMeshes {
    ring: Handle<Mesh>,
    drop: Handle<Mesh>,
}

fn in_pond(p: Vec2, y: f32) -> bool {
    p.distance(POND) < POND_R && terrain().height(p) < WATER_Y - 0.03 && y < WATER_Y + 0.05
}

/// Rings spread out from the robot while it is in the pond: a steady trail
/// when it drives, a slow pulse when it sits still, and a splash on the way in.
pub fn pond_ripples(
    time: Res<Time>,
    mut commands: Commands,
    meshes: Option<Res<RippleMeshes>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    robots: Query<(Entity, &crate::robot::Robot, &Transform), Without<Ripple>>,
    mut ripples: Query<(Entity, &mut Ripple, &mut Transform)>,
    // per robot: was it in the pond last frame, and time until its next ring
    mut state: Local<bevy::platform::collections::HashMap<Entity, (bool, f32)>>,
) {
    let Some(meshes) = meshes else { return };
    let dt = time.delta_secs().min(0.05);
    state.retain(|e, _| robots.contains(*e));

    let mut spawn = |commands: &mut Commands, at: Vec2, radius: (f32, f32), life: f32, velocity: Option<Vec3>| {
        let material = materials.add(StandardMaterial {
            base_color: Color::srgba(0.93, 0.98, 1.0, 0.6),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            // drawn after the water, which is see-through too
            depth_bias: 200.0,
            ..default()
        });
        let mesh = if velocity.is_some() { meshes.drop.clone() } else { meshes.ring.clone() };
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(at.x, WATER_Y + 0.012, at.y).with_scale(Vec3::new(radius.0, 1.0, radius.0)),
            NotShadowCaster,
            Ripple { age: 0.0, life, radius, velocity, material },
        ));
    };

    for (entity, robot, rtf) in &robots {
    let (was_in, until_next) = state.entry(entity).or_insert((false, 0.0));
    let p = Vec2::new(rtf.translation.x, rtf.translation.z);
    let speed = robot.velocity.length();
    let wet = in_pond(p, robot.y);
    if wet {
        if !*was_in {
            // splash: two quick rings and a spray of droplets
            spawn(&mut commands, p, (0.8, 3.2), 1.3, None);
            spawn(&mut commands, p, (0.6, 4.6), 2.0, None);
            let hit = speed.max(1.5);
            for i in 0..14 {
                let a = i as f32 / 14.0 * TAU + p.x;
                let out = Vec2::from_angle(a) * (0.9 + 0.5 * hash(i, 7));
                let v = Vec3::new(out.x * 1.2, 2.6 + 1.4 * hash(i, 3), out.y * 1.2) * (hit / 3.5).min(1.2)
                    + Vec3::new(robot.velocity.x, 0.0, robot.velocity.y) * 0.5;
                spawn(&mut commands, p + out * 0.5, (1.0, 1.0), 1.5, Some(v));
            }
            *until_next = 0.2;
        }
        *until_next -= dt;
        if *until_next <= 0.0 {
            if speed > 0.4 {
                spawn(&mut commands, p, (0.65, 2.0 + 0.25 * speed), 1.6, None);
                *until_next = 0.24;
            } else {
                spawn(&mut commands, p, (0.65, 1.8), 2.2, None);
                *until_next = 1.1;
            }
        }
    }
    *was_in = wet;
    }

    for (e, mut r, mut tf) in &mut ripples {
        r.age += dt;
        let t = r.age / r.life;
        let landed = r.velocity.is_some() && tf.translation.y < WATER_Y;
        if t >= 1.0 || landed {
            commands.entity(e).despawn();
            materials.remove(&r.material);
            continue;
        }
        if let Some(v) = r.velocity.as_mut() {
            v.y -= 12.0 * dt;
            tf.translation += *v * dt;
        } else {
            // spread fast at first, then slow down
            let grow = 1.0 - (1.0 - t) * (1.0 - t);
            let radius = r.radius.0 + (r.radius.1 - r.radius.0) * grow;
            tf.scale = Vec3::new(radius, 1.0, radius);
            if let Some(mut m) = materials.get_mut(&r.material) {
                m.base_color.set_alpha(0.6 * (1.0 - t));
            }
        }
    }
}

pub fn build(b: &mut Builder) {
    let t = terrain();
    let y = |p: Vec2| t.height(p);

    // ---------- ground ----------
    let ground_mat = b.materials.add(StandardMaterial {
        base_color_texture: Some(b.tex.ground.clone()),
        perceptual_roughness: 0.95,
        reflectance: 0.2,
        ..default()
    });
    let mesh = b.meshes.add(terrain_mesh(t));
    b.commands
        .spawn((Mesh3d(mesh), MeshMaterial3d(ground_mat), Transform::IDENTITY, NotShadowCaster));

    // pond water
    let water = b.materials.add(StandardMaterial {
        base_color: Color::srgba(0.35, 0.68, 0.85, 0.72),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.12,
        ..default()
    });
    let e = b.part(
        None,
        Cylinder::new(POND_R, 0.02),
        &water,
        Transform::from_xyz(POND.x, WATER_Y - 0.01, POND.y),
    );
    b.commands.entity(e).insert(NotShadowCaster);

    // ripples: a thin flat ring of radius 1 (scaled as it spreads) and a droplet
    let ring = b.meshes.add(Mesh::from(Torus::new(0.955, 1.0)).scaled_by(Vec3::new(1.0, 0.15, 1.0)));
    let drop = b.meshes.add(Sphere::new(0.085).mesh().ico(1).expect("valid icosphere"));
    b.commands.insert_resource(RippleMeshes { ring, drop });

    // One material for all the vertex-coloured props.
    let paint = b.mat(Color::WHITE, 0.9, 0.0);
    let ghost = b.materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.22),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.9,
        ..default()
    });
    b.commands.insert_resource(TreeMats {
        solid: paint.clone(),
        ghost,
    });
    let rock_mat = b.mat(Color::srgb(0.66, 0.68, 0.70), 0.95, 0.0);
    let rock_mat2 = b.mat(Color::srgb(0.76, 0.74, 0.70), 0.95, 0.0);

    // ---------- trees ----------
    let trees = [
        pine([Color::srgb(0.20, 0.47, 0.33), Color::srgb(0.25, 0.54, 0.36), Color::srgb(0.32, 0.61, 0.40)]),
        pine([Color::srgb(0.24, 0.50, 0.30), Color::srgb(0.30, 0.58, 0.33), Color::srgb(0.38, 0.66, 0.36)]),
        round_tree(Color::srgb(0.42, 0.70, 0.32), Color::srgb(0.52, 0.76, 0.36)),
        round_tree(Color::srgb(0.90, 0.72, 0.30), Color::srgb(0.95, 0.80, 0.38)),
        round_tree(Color::srgb(0.96, 0.70, 0.76), Color::srgb(0.98, 0.80, 0.84)),
    ]
    .map(|m| b.meshes.add(m));
    let mut tree_spots = Vec::new();
    scatter(4.0, Vec2::new(-20.0, -76.0), Vec2::new(140.0, 44.0), 1, |p, r| {
        let inside = in_yard(p, 0.0);
        if inside {
            // clumps of woodland with open meadow between them
            let woods = fbm(p.x / 20.0 + 3.0, p.y / 20.0 + 8.0, 2, 4096);
            if !in_yard(p, 1.6) || woods < 0.52 || r[0] > 0.75 || keep_clear(p, 1.9) {
                return;
            }
        } else {
            // a thick ring of forest beyond the fence, but nothing that could
            // get between the camera and the rooms or the front of the yard
            let near_rooms = p.x < EXIT_X + 1.5 && p.y > -HALF_D - 4.0;
            if r[0] > 0.6 || near_rooms || p.y > YARD_MAX.y + 2.0 || dist_rect(p, YARD_MIN, YARD_MAX) < 1.8 {
                return;
            }
        }
        tree_spots.push((p, r, inside));
    });
    for (p, r, inside) in tree_spots {
        // mostly pines outside, a friendlier mix inside
        let kind = if inside {
            [0, 2, 2, 1, 3, 2, 4, 0][(r[1] * 8.0) as usize % 8]
        } else {
            [0, 1, 0, 2, 1][(r[1] * 5.0) as usize % 5]
        };
        let s = 0.85 + r[2] * 0.6;
        let scale = Vec3::new(s, s * (0.9 + r[0] * 0.3), s);
        let mut e = b.commands.spawn((
            Mesh3d(trees[kind].clone()),
            MeshMaterial3d(paint.clone()),
            Transform::from_xyz(p.x, y(p) - 0.05, p.y)
                .with_rotation(Quat::from_rotation_y(r[1] * TAU))
                .with_scale(scale),
        ));
        // only trees in the yard can get between the camera and the robot
        if inside {
            e.insert(Tree);
        }
        if inside {
            b.block(p, Vec2::splat(0.22 * s));
        }
    }

    // ---------- rocks ----------
    let rock = b.meshes.add(low_poly(vec![blob(1.0)]));
    let mut rocks = Vec::new();
    scatter(7.0, YARD_MIN, YARD_MAX, 2, |p, r| {
        if r[0] < 0.4 && in_yard(p, 1.5) && !keep_clear(p, 1.2) {
            rocks.push((p, r));
        }
    });
    for (p, r) in rocks {
        let s = 0.3 + r[1] * 0.75;
        let m = if r[2] > 0.5 { &rock_mat } else { &rock_mat2 };
        b.commands.spawn((
            Mesh3d(rock.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_xyz(p.x, y(p) + s * 0.25, p.y)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, r[0] * 20.0, r[1] * 2.0, r[2] * 2.0))
                .with_scale(Vec3::new(s * 1.2, s * 0.75, s)),
        ));
        b.block(p, Vec2::splat(s * 0.8));
        // a pebble or two beside it
        let q = p + Vec2::from_angle(r[2] * TAU) * (s * 1.5 + 0.3);
        b.commands.spawn((
            Mesh3d(rock.clone()),
            MeshMaterial3d(rock_mat2.clone()),
            Transform::from_xyz(q.x, y(q) + 0.05, q.y)
                .with_rotation(Quat::from_rotation_y(r[1] * 9.0))
                .with_scale(Vec3::new(0.24, 0.14, 0.2)),
        ));
    }

    // stepping stones: flat-topped slabs the robot can hop onto
    let slab = b.meshes.add(low_poly(vec![Cylinder::new(1.0, 1.0).mesh().resolution(7).into()]));
    for (x, z, r, h) in SLABS {
        let p = Vec2::new(x, z);
        let half = r * 0.72;
        let top = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 0.0)]
            .into_iter()
            .map(|(sx, sz)| y(p + Vec2::new(sx, sz) * r))
            .fold(f32::MIN, f32::max)
            + h;
        let height = 3.0;
        b.commands.spawn((
            Mesh3d(slab.clone()),
            MeshMaterial3d(rock_mat.clone()),
            Transform::from_xyz(x, top - height / 2.0, z)
                .with_rotation(Quat::from_rotation_y(x))
                .with_scale(Vec3::new(r, height, r)),
        ));
        b.ground.push(Surface::Flat {
            min: p - Vec2::splat(half),
            max: p + Vec2::splat(half),
            h: top,
        });
    }

    // ---------- bushes, flowers and grass ----------
    let bushes = [
        bush(Color::srgb(0.33, 0.60, 0.30), Color::srgb(0.42, 0.68, 0.33)),
        bush(Color::srgb(0.40, 0.66, 0.36), Color::srgb(0.55, 0.76, 0.40)),
    ]
    .map(|m| b.meshes.add(m));
    let flowers = [
        Color::srgb(1.0, 0.92, 0.35),
        Color::srgb(1.0, 1.0, 1.0),
        Color::srgb(0.98, 0.55, 0.62),
        Color::srgb(0.72, 0.60, 0.95),
    ]
    .map(|c| b.meshes.add(flower(c)));
    let tuft = b.meshes.add(tuft());

    let mut small = Vec::new();
    scatter(5.0, YARD_MIN - Vec2::new(0.0, 6.0), YARD_MAX + Vec2::new(8.0, 0.0), 3, |p, r| {
        let fenced = dist_rect(p, YARD_MIN, YARD_MAX) < 0.8 && !in_yard(p, 0.8);
        if r[0] < 0.45 && !fenced && !keep_clear(p, 0.7) {
            small.push((bushes[(r[1] * 2.0) as usize % 2].clone(), p, 0.8 + r[2] * 0.7, r[1]));
        }
    });
    scatter(2.6, YARD_MIN, YARD_MAX, 4, |p, r| {
        // flowers gather in drifts
        let drift = fbm(p.x / 11.0 + 1.0, p.y / 11.0 + 2.0, 2, 4096);
        if drift > 0.56 && r[0] < 0.8 && in_yard(p, 0.5) && !keep_clear(p, -0.2) {
            let kind = ((drift * 37.0) as usize + (r[1] * 1.4) as usize) % 4;
            small.push((flowers[kind].clone(), p, 0.9 + r[2] * 0.6, r[1]));
        }
    });
    scatter(2.2, YARD_MIN, YARD_MAX, 5, |p, r| {
        if r[0] < 0.55 && in_yard(p, 0.4) && !keep_clear(p, 0.0) {
            small.push((tuft.clone(), p, 0.8 + r[2] * 0.9, r[1]));
        }
    });
    for (mesh, p, s, turn) in small {
        b.commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(paint.clone()),
            Transform::from_xyz(p.x, y(p) - 0.02, p.y)
                .with_rotation(Quat::from_rotation_y(turn * TAU))
                .with_scale(Vec3::splat(s)),
            NotShadowCaster,
        ));
    }

    // ---------- fence ----------
    let wood = b.textured(Color::srgb(0.86, 0.70, 0.48), &b.tex.wood.clone(), Vec2::ONE, 0.9, 0.0);
    let post = b.meshes.add(Cuboid::new(0.16, 1.15, 0.16));
    let rail = b.meshes.add(Cuboid::new(1.0, 0.09, 0.05));
    let corners = [
        (Vec2::new(YARD_MIN.x, -HALF_D - 0.5), Vec2::new(YARD_MIN.x, YARD_MIN.y)),
        (Vec2::new(YARD_MIN.x, YARD_MIN.y), Vec2::new(YARD_MAX.x, YARD_MIN.y)),
        (Vec2::new(YARD_MAX.x, YARD_MIN.y), Vec2::new(YARD_MAX.x, YARD_MAX.y)),
        (Vec2::new(YARD_MAX.x, YARD_MAX.y), Vec2::new(YARD_MIN.x, YARD_MAX.y)),
        (Vec2::new(YARD_MIN.x, YARD_MAX.y), Vec2::new(YARD_MIN.x, FRONT_Z + 0.4)),
    ];
    for (from, to) in corners {
        let n = (from.distance(to) / 2.4).round().max(1.0) as usize;
        let top = |i: usize| {
            let p = from.lerp(to, i as f32 / n as f32);
            Vec3::new(p.x, y(p), p.y)
        };
        for i in 0..=n {
            let p = top(i);
            b.commands.spawn((
                Mesh3d(post.clone()),
                MeshMaterial3d(wood.clone()),
                Transform::from_translation(p + Vec3::Y * 0.5),
            ));
            if i == n {
                break;
            }
            let q = top(i + 1);
            for h in [0.45, 0.9] {
                b.commands.spawn((
                    Mesh3d(rail.clone()),
                    MeshMaterial3d(wood.clone()),
                    Transform::from_translation((p + q) / 2.0 + Vec3::Y * h)
                        .with_rotation(Quat::from_rotation_arc(Vec3::X, (q - p).normalize()))
                        .with_scale(Vec3::new(p.distance(q), 1.0, 1.0)),
                ));
            }
        }
    }
    // The fence, and the rooms' outer walls, as seen by the robot.
    let (lo, hi, w) = (YARD_MIN, YARD_MAX, 3.0);
    for (min, max) in [
        (Vec2::new(lo.x - w, lo.y - w), Vec2::new(hi.x + w, lo.y)),
        (Vec2::new(lo.x - w, hi.y), Vec2::new(hi.x + w, hi.y + w)),
        (Vec2::new(hi.x, lo.y - w), Vec2::new(hi.x + w, hi.y + w)),
        (Vec2::new(lo.x - w, lo.y - w), Vec2::new(lo.x, -HALF_D - 0.3)),
        (Vec2::new(lo.x - w, FRONT_Z + 0.3), Vec2::new(lo.x, hi.y + w)),
        // rooms: left wall, back wall, the open (cut-away) front
        (Vec2::new(-HALF_W - w, -HALF_D - w), Vec2::new(-HALF_W, FRONT_Z + w)),
        (Vec2::new(-HALF_W - w, -HALF_D - w), Vec2::new(EXIT_X, -HALF_D)),
        (Vec2::new(-HALF_W - w, FRONT_Z), Vec2::new(ROOM2_MAX_X, FRONT_Z + w)),
        // loading-bay outer wall, either side of the door
        (Vec2::new(ROOM2_MAX_X, -HALF_D - w), Vec2::new(EXIT_X, EXIT_Z.0)),
        (Vec2::new(ROOM2_MAX_X, EXIT_Z.1), Vec2::new(EXIT_X, FRONT_Z + 0.3)),
    ] {
        b.obstacles.push((min, max));
    }

    // ---------- outside the door ----------
    let concrete = b.textured(Color::srgb(0.78, 0.80, 0.80), &b.tex.floor.clone(), Vec2::new(1.0, 1.2), 0.95, 0.0);
    let dark = b.mat(Color::srgb(0.10, 0.10, 0.11), 0.5, 0.2);
    let warm_glow = b.glow(Color::srgb(1.0, 0.82, 0.5), 3.0);
    let (z0, z1) = (EXIT_Z.0 - 0.5, EXIT_Z.1 + 0.5);
    let apron_x = EXIT_X + 2.6;
    b.cube(
        None,
        // starts where the loading bay's floor slab ends, so the two don't overlap
        Vec3::new(apron_x - EXIT_X - 0.3, 0.3, z1 - z0),
        Vec3::new((EXIT_X + apron_x) / 2.0 + 0.15, -0.15, (z0 + z1) / 2.0),
        &concrete,
    );
    b.ground.push(Surface::Flat {
        min: Vec2::new(ROOM2_MAX_X, z0),
        max: Vec2::new(apron_x, z1),
        h: 0.0,
    });
    // a lamp post by the door
    let lamp = Vec2::new(EXIT_X + 1.6, EXIT_Z.0 - 1.4);
    let g = b.group(None, Transform::from_xyz(lamp.x, y(lamp), lamp.y));
    b.part(Some(g), Cylinder::new(0.06, 2.6), &dark, Transform::from_xyz(0.0, 1.3, 0.0));
    b.part(Some(g), Cylinder::new(0.14, 0.12), &dark, Transform::from_xyz(0.0, 0.06, 0.0));
    b.part(
        Some(g),
        Cone {
            radius: 0.3,
            height: 0.22,
        },
        &dark,
        Transform::from_xyz(0.0, 2.75, 0.0),
    );
    b.part(Some(g), Sphere::new(0.13).mesh().uv(12, 6), &warm_glow, Transform::from_xyz(0.0, 2.58, 0.0));
    b.block(lamp, Vec2::splat(0.12));

    // signpost where the path forks
    let fork = SIGNPOST;
    let g = b.group(None, Transform::from_xyz(fork.x, y(fork), fork.y));
    b.cube(Some(g), Vec3::new(0.14, 2.0, 0.14), Vec3::new(0.0, 1.0, 0.0), &wood);
    for (h, yaw, len) in [(1.75, -0.2, 1.1), (1.4, 0.85, 0.95)] {
        let arm = b.group(Some(g), Transform::from_xyz(0.0, h, 0.0).with_rotation(Quat::from_rotation_y(yaw)));
        b.cube(Some(arm), Vec3::new(len, 0.24, 0.05), Vec3::new(len / 2.0 - 0.1, 0.0, 0.09), &wood);
        b.part(
            Some(arm),
            Cuboid::new(0.17, 0.17, 0.05),
            &wood,
            Transform::from_xyz(len - 0.1, 0.0, 0.09).with_rotation(Quat::from_rotation_z(FRAC_PI_2 / 2.0)),
        );
    }
    b.block(fork, Vec2::splat(0.12));

    // bench by the pond
    let seat = BENCH;
    let g = b.group(None, Transform::from_xyz(seat.x, y(seat), seat.y).with_rotation(Quat::from_rotation_y(-0.35)));
    b.cube(Some(g), Vec3::new(1.9, 0.08, 0.55), Vec3::new(0.0, 0.5, 0.0), &wood);
    b.cube(Some(g), Vec3::new(1.9, 0.5, 0.07), Vec3::new(0.0, 0.92, -0.28), &wood);
    for sx in [-0.8, 0.8] {
        b.cube(Some(g), Vec3::new(0.1, 0.5, 0.5), Vec3::new(sx, 0.25, 0.0), &dark);
        b.cube(Some(g), Vec3::new(0.08, 0.7, 0.08), Vec3::new(sx, 0.8, -0.3), &dark);
    }
    b.block(seat, Vec2::new(1.0, 0.45));

    // ---------- the mailbox on the knoll ----------
    let red = b.mat(Color::srgb(0.86, 0.16, 0.13), 0.45, 0.1);
    let cream = b.mat(Color::srgb(0.97, 0.95, 0.88), 0.7, 0.0);
    let g = b.group(None, Transform::from_xyz(MAILBOX.x, y(MAILBOX), MAILBOX.y));
    b.cube(Some(g), Vec3::new(0.16, 1.1, 0.16), Vec3::new(0.0, 0.55, 0.0), &wood);
    b.cube(Some(g), Vec3::new(0.7, 0.5, 1.0), Vec3::new(0.0, 1.35, 0.0), &red);
    b.part(
        Some(g),
        Cylinder::new(0.35, 1.0),
        &red,
        Transform::from_xyz(0.0, 1.6, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    b.cube(Some(g), Vec3::new(0.5, 0.07, 0.02), Vec3::new(0.0, 1.5, 0.505), &dark);
    b.cube(Some(g), Vec3::new(0.04, 0.5, 0.04), Vec3::new(0.38, 1.75, 0.2), &cream);
    b.cube(Some(g), Vec3::new(0.04, 0.2, 0.3), Vec3::new(0.38, 1.9, 0.07), &cream);
    b.block(MAILBOX, Vec2::new(0.4, 0.55));
    // the crate parcels get left on
    let g = b.group(None, Transform::from_xyz(PARCEL_CRATE.x, y(PARCEL_CRATE), PARCEL_CRATE.y).with_rotation(Quat::from_rotation_y(0.2)));
    b.cube(Some(g), Vec3::new(0.95, CRATE_H, 0.95), Vec3::new(0.0, CRATE_H / 2.0, 0.0), &wood);
    for h in [0.12, 0.38] {
        b.cube(Some(g), Vec3::new(0.97, 0.03, 0.97), Vec3::new(0.0, h, 0.0), &dark);
    }
    b.block(PARCEL_CRATE, Vec2::splat(0.5));
}

/// The mailbox, the crate beside it, and the pad in front where parcels are dropped.
pub const MAILBOX: Vec2 = Vec2::new(KNOLL.x - 0.4, KNOLL.y - 2.0);
pub const PARCEL_CRATE: Vec2 = Vec2::new(KNOLL.x + 1.3, KNOLL.y - 1.9);
pub const CRATE_H: f32 = 0.5;

/// The loading bay's right wall, with the big door out to the yard.
pub fn exit_wall(b: &mut Builder, wall: &Handle<StandardMaterial>, trim: &Handle<StandardMaterial>) {
    let yellow = b.mat(Color::srgb(0.95, 0.78, 0.15), 0.6, 0.0);
    let dark = b.mat(Color::srgb(0.06, 0.06, 0.07), 0.5, 0.2);
    let steel = b.textured(Color::srgb(0.74, 0.80, 0.84), &b.tex.brushed.clone(), Vec2::ONE, 0.45, 0.6);
    let green = b.glow(Color::srgb(0.35, 1.0, 0.5), 2.5);
    let x = ROOM2_MAX_X + 0.15;
    let (d0, d1) = EXIT_Z;
    let (z_back, z_front) = (-HALF_D - 0.3, FRONT_Z);
    for (za, zb) in [(z_back, d0), (d1, z_front)] {
        let e = b.cube(None, Vec3::new(0.3, WALL_H, zb - za), Vec3::new(x, WALL_H / 2.0, (za + zb) / 2.0), wall);
        b.commands.entity(e).insert(NotShadowCaster);
        // skirting inside
        b.cube(
            None,
            Vec3::new(0.06, 0.12, zb - za.max(-HALF_D) - 0.16),
            Vec3::new(ROOM2_MAX_X - 0.03, 0.06, (za.max(-HALF_D) + zb) / 2.0 + if za < d0 { -0.08 } else { 0.08 }),
            trim,
        );
    }
    let e = b.cube(
        None,
        Vec3::new(0.3, WALL_H - EXIT_H, d1 - d0),
        Vec3::new(x, (WALL_H + EXIT_H) / 2.0, (d0 + d1) / 2.0),
        wall,
    );
    b.commands.entity(e).insert(NotShadowCaster);
    // hazard-striped door frame
    let n = 9;
    // (the frame pokes 2 cm into the opening so that no face of it lies in
    // the same plane as the wall's cut edges, which would flicker)
    for z in [d0 - 0.07, d1 + 0.07] {
        for i in 0..n {
            let h = (EXIT_H + 0.18) / n as f32;
            let m = if i % 2 == 0 { &yellow } else { &dark };
            b.cube(None, Vec3::new(0.46, h, 0.18), Vec3::new(x, (i as f32 + 0.5) * h, z), m);
        }
    }
    b.cube(None, Vec3::new(0.47, 0.18, d1 - d0 + 0.3), Vec3::new(x, EXIT_H + 0.07, (d0 + d1) / 2.0), &yellow);
    // the rolled-up shutter above the opening, and its guide rails
    b.cube(None, Vec3::new(0.2, 0.5, d1 - d0 + 0.3), Vec3::new(x + 0.25, EXIT_H + 0.4, (d0 + d1) / 2.0), &steel);
    for i in 0..3 {
        b.cube(
            None,
            Vec3::new(0.04, 0.12, d1 - d0),
            Vec3::new(x - 0.06, EXIT_H - 0.08 - i as f32 * 0.14, (d0 + d1) / 2.0),
            &steel,
        );
    }
    // green "way out" light over the door, inside
    b.cube(None, Vec3::new(0.05, 0.22, 0.7), Vec3::new(ROOM2_MAX_X - 0.03, EXIT_H + 0.5, (d0 + d1) / 2.0), &green);
    // striped threshold
    let stripes = 8;
    for i in 0..stripes {
        let w = (d1 - d0) / stripes as f32;
        let m = if i % 2 == 0 { &yellow } else { &dark };
        b.cube(None, Vec3::new(0.3, 0.012, w), Vec3::new(x, 0.006, d0 + (i as f32 + 0.5) * w), m);
    }
}

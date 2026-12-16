//! The storage room: walls, lights and props, all built from primitives.

use crate::build::{Builder, Ground, Obstacles};
use crate::textures::Textures;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// Room interior bounds on the floor (x: -HALF_W..HALF_W, z: -HALF_D..FRONT_Z).
pub const HALF_W: f32 = 8.0;
pub const HALF_D: f32 = 5.0;
pub const FRONT_Z: f32 = 5.4;
pub const WALL_H: f32 = 5.0;
/// Second room: interior x range (it shares room 1's right wall).
pub const ROOM2_MIN_X: f32 = HALF_W + 0.3;
pub const ROOM2_MAX_X: f32 = 22.3;
/// Doorway between the rooms, along z, and its height.
pub const DOOR_Z: (f32, f32) = (0.5, 2.9);
pub const DOOR_H: f32 = 2.7;
/// Camera focus x for each room, and the x where room 2 starts.
pub const ROOM_CENTERS: [f32; 2] = [0.0, (ROOM2_MIN_X + ROOM2_MAX_X) / 2.0];

/// Something light enough for the robot to shove around.
#[derive(Component)]
pub struct Pushable {
    pub radius: f32,
}

/// A clock hand turning at `speed` radians per second.
#[derive(Component)]
pub struct ClockHand {
    pub speed: f32,
    pub offset: f32,
}

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(crate::outdoor::SKY))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.78, 0.86, 1.0),
                brightness: 450.0,
                ..default()
            })
            .add_systems(Startup, setup_room)
            .add_systems(Update, (tick_clock, crate::outdoor::ghost_trees, crate::outdoor::pond_ripples.after(crate::robot::drive)));
    }
}

fn tick_clock(time: Res<Time>, mut hands: Query<(&ClockHand, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (hand, mut tf) in &mut hands {
        tf.rotation = Quat::from_rotation_z(-(hand.offset + t * hand.speed));
    }
}

fn setup_room(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    tex: Res<Textures>,
) {
    let mut b = Builder::new(&mut commands, &mut meshes, &mut materials, &tex);
    let t = b.tex.clone();

    // ---------- palette ----------
    let wall = b.textured(Color::srgb(0.84, 0.90, 0.94), &t.wall, Vec2::new(4.0, 1.25), 0.9, 0.0);
    let floor = b.textured(Color::srgb(0.62, 0.70, 0.76), &t.floor, Vec2::new(4.0, 2.7), 0.85, 0.0);
    let trim = b.mat(Color::srgb(0.70, 0.77, 0.82), 0.8, 0.0);
    let steel = b.textured(Color::srgb(0.80, 0.86, 0.90), &t.brushed, Vec2::ONE, 0.45, 0.6);
    let chrome = b.mat(Color::srgb(0.85, 0.87, 0.9), 0.18, 1.0);
    let dark = b.mat(Color::srgb(0.06, 0.06, 0.07), 0.5, 0.2);
    let tape = b.mat(Color::srgb(0.86, 0.72, 0.22), 0.7, 0.0);
    let cardboard = b.textured(Color::srgb(1.0, 0.86, 0.86), &t.cardboard, Vec2::ONE, 0.9, 0.0);
    let box_tape = b.mat(Color::srgb(0.78, 0.64, 0.66), 0.6, 0.0);
    let wood = b.textured(Color::srgb(0.98, 0.80, 0.50), &t.wood, Vec2::ONE, 0.9, 0.0);
    let red = b.mat(Color::srgb(0.82, 0.12, 0.10), 0.5, 0.0);
    let white = b.textured(Color::srgb(1.0, 1.0, 1.0), &t.grain, Vec2::ONE, 0.6, 0.0);
    let sticky = b.textured(Color::srgb(1.0, 0.95, 0.60), &t.grain, Vec2::ONE, 0.9, 0.0);
    let ink = b.mat(Color::srgb(0.25, 0.25, 0.28), 0.9, 0.0);
    let warm_glow = b.glow(Color::srgb(1.0, 0.78, 0.40), 2.5);
    let recess = b.mat(Color::srgb(0.62, 0.68, 0.73), 0.9, 0.0);
    let locker = b.textured(Color::srgb(0.95, 0.97, 0.99), &t.brushed, Vec2::ONE, 0.6, 0.1);
    let glass = b.mat(Color::srgb(0.62, 0.72, 0.80), 0.25, 0.1);
    let green = b.mat(Color::srgb(0.20, 0.62, 0.30), 0.6, 0.0);
    let screen = b.mat(Color::srgb(0.03, 0.035, 0.04), 0.15, 0.3);
    let lcd = b.glow(Color::srgb(0.55, 0.85, 0.45), 1.2);
    let orange = b.mat(Color::srgb(0.90, 0.55, 0.18), 0.5, 0.1);
    let yellow = b.mat(Color::srgb(0.95, 0.78, 0.15), 0.6, 0.0);

    // ---------- shell ----------
    let floor_e = b.cube(
        None,
        Vec3::new(2.0 * HALF_W + 0.6, 0.3, HALF_D + FRONT_Z + 0.6),
        Vec3::new(0.0, -0.15, (FRONT_Z - HALF_D) / 2.0),
        &floor,
    );
    b.commands.entity(floor_e).insert(NotShadowCaster);
    let walls = [
        (
            Vec3::new(2.0 * HALF_W + 0.6, WALL_H, 0.3),
            Vec3::new(0.0, WALL_H / 2.0, -HALF_D - 0.15),
        ),
        (
            Vec3::new(0.3, WALL_H, HALF_D + FRONT_Z + 0.3),
            Vec3::new(-HALF_W - 0.15, WALL_H / 2.0, (FRONT_Z - HALF_D) / 2.0 - 0.15),
        ),
    ];
    for (size, pos) in walls {
        let e = b.cube(None, size, pos, &wall);
        b.commands.entity(e).insert(NotShadowCaster);
    }
    // shared wall between the rooms, with a doorway
    shared_wall(&mut b, &wall, &trim);
    // skirting along the walls
    b.cube(None, Vec3::new(2.0 * HALF_W, 0.12, 0.06), Vec3::new(0.0, 0.06, -HALF_D + 0.03), &trim);
    b.cube(
        None,
        Vec3::new(0.06, 0.12, HALF_D + FRONT_Z),
        Vec3::new(-HALF_W + 0.03, 0.06, (FRONT_Z - HALF_D) / 2.0),
        &trim,
    );

    // ---------- floor tape ----------
    let (x0, x1, z0, z1, w) = (-5.6, 5.4, -1.9, 4.7, 0.12);
    b.cube(None, Vec3::new(x1 - x0, 0.01, w), Vec3::new((x0 + x1) / 2.0, 0.005, z0), &tape);
    b.cube(None, Vec3::new(x1 - x0, 0.01, w), Vec3::new((x0 + x1) / 2.0, 0.005, z1), &tape);
    b.cube(None, Vec3::new(w, 0.01, z1 - z0), Vec3::new(x0, 0.005, (z0 + z1) / 2.0), &tape);
    b.cube(None, Vec3::new(w, 0.01, z1 - z0), Vec3::new(x1, 0.005, (z0 + z1) / 2.0), &tape);

    // ---------- back wall: glowing arched doorway ----------
    b.arch(
        Transform::from_xyz(-2.0, 0.0, -HALF_D),
        1.7,
        1.5,
        0.28,
        0.3,
        &trim,
        &warm_glow,
    );
    // a little awning plate across the doorway
    b.cube(None, Vec3::new(1.8, 0.06, 0.55), Vec3::new(-2.0, 1.45, -HALF_D + 0.3), &trim);
    // warm lamp sitting at the doorway
    b.part(
        None,
        Sphere::new(0.12).mesh().uv(16, 8),
        &warm_glow,
        Transform::from_xyz(-0.85, 0.35, -HALF_D + 0.35),
    );
    b.commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.75, 0.35),
            intensity: 220_000.0,
            range: 9.0,
            radius: 0.15,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-1.0, 0.7, -HALF_D + 0.7),
    ));
    b.commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.78, 0.4),
            intensity: 90_000.0,
            range: 5.0,
            ..default()
        },
        Transform::from_xyz(-2.0, 1.2, -HALF_D + 0.5),
    ));
    // wooden dowels lying by the door
    for (pos, yaw) in [(Vec3::new(0.1, 0.13, -4.1), 0.4), (Vec3::new(0.9, 0.13, -3.6), 1.1)] {
        b.part(
            None,
            Cylinder::new(0.13, 1.4),
            &wood,
            Transform::from_translation(pos)
                .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(FRAC_PI_2)),
        );
    }

    // ---------- left wall: arched vent ----------
    b.arch(
        Transform::from_xyz(-HALF_W, 0.0, -0.6).with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        1.3,
        1.4,
        0.26,
        0.28,
        &trim,
        &recess,
    );
    b.block(Vec2::new(-HALF_W + 0.3, -0.6), Vec2::new(0.35, 1.0));

    // ---------- sticky-note poster ----------
    let poster = b.group(
        None,
        Transform::from_xyz(-HALF_W + 0.02, 3.3, -2.8).with_rotation(
            Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_z(0.06),
        ),
    );
    b.cube(Some(poster), Vec3::new(1.5, 1.9, 0.02), Vec3::ZERO, &sticky);
    b.part(
        Some(poster),
        Torus::new(0.48, 0.5),
        &ink,
        Transform::from_xyz(-0.05, -0.05, 0.015).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    for i in 0..6 {
        let y = 0.6 - i as f32 * 0.24;
        let len = 0.3 + 0.12 * ((i * 7 % 5) as f32);
        b.part(
            Some(poster),
            Cuboid::new(len, 0.025, 0.01),
            &ink,
            Transform::from_xyz(-0.1 + 0.08 * (i % 3) as f32, y, 0.02)
                .with_rotation(Quat::from_rotation_z(0.1 * ((i % 3) as f32 - 1.0))),
        );
    }

    // ---------- shelving (left back) ----------
    let (sx, sz) = (-5.8, -3.8);
    b.pallet(Vec2::new(sx, sz + 0.3), Vec2::new(2.2, 1.4), &wood);
    for (px, pz) in [(-0.95, -0.8), (0.95, -0.8), (-0.95, 0.8), (0.95, 0.8)] {
        b.cube(None, Vec3::new(0.16, 3.4, 0.16), Vec3::new(sx + px, 1.7, sz + pz), &steel);
    }
    for y in [1.25, 2.3, 3.35] {
        b.cube(None, Vec3::new(2.1, 0.07, 1.8), Vec3::new(sx, y, sz), &steel);
    }
    for (x, y, s) in [(-0.5, 1.29, 0.75), (0.35, 1.29, 0.7), (-0.4, 2.34, 0.6), (0.45, 2.34, 0.55)] {
        b.cube(
            None,
            Vec3::splat(s),
            Vec3::new(sx + x, y + s / 2.0, sz + 0.1),
            &cardboard,
        );
    }
    // a lamp bar on top
    b.cube(None, Vec3::new(1.6, 0.06, 0.25), Vec3::new(sx, 3.42, sz + 0.6), &white);
    b.block(Vec2::new(sx, sz), Vec2::new(1.15, 1.0));

    // striped barrier bench next to shelves
    let bench = b.group(None, Transform::from_xyz(-4.15, 0.0, -2.5).with_rotation(Quat::from_rotation_y(0.15)));
    for i in 0..6 {
        let m = if i % 2 == 0 { &yellow } else { &dark };
        b.cube(
            Some(bench),
            Vec3::new(0.24, 0.5, 0.2),
            Vec3::new(-0.6 + i as f32 * 0.24, 0.25, 0.0),
            m,
        );
    }
    b.cube(Some(bench), Vec3::new(1.5, 0.08, 0.5), Vec3::new(0.0, 0.54, -0.1), &wood);
    b.block(Vec2::new(-4.15, -2.5), Vec2::new(0.8, 0.35));

    // ---------- cardboard boxes on pallet (centre back) ----------
    let (bx, bz) = (2.3, -3.6);
    b.pallet(Vec2::new(bx, bz), Vec2::new(3.8, 2.6), &wood);
    let mut k = 0u32;
    for layer in 0..2 {
        for ix in 0..3 {
            for iz in 0..2 {
                k += 1;
                let s = 1.15;
                let jitter = ((k * 37 % 11) as f32 / 11.0 - 0.5) * 0.12;
                let cx = bx + (ix as f32 - 1.0) * 1.2 + jitter * 0.3;
                let cz = bz + (iz as f32 - 0.5) * 1.2;
                let cy = 0.18 + s / 2.0 + layer as f32 * s;
                let g = b.group(
                    None,
                    Transform::from_xyz(cx, cy, cz).with_rotation(Quat::from_rotation_y(jitter)),
                );
                b.cube(Some(g), Vec3::splat(s), Vec3::ZERO, &cardboard);
                // tape across the top and down the front
                b.cube(Some(g), Vec3::new(0.18, 0.01, s + 0.01), Vec3::new(0.0, s / 2.0, 0.0), &box_tape);
                b.cube(Some(g), Vec3::new(0.18, 0.35, 0.01), Vec3::new(0.0, s / 2.0 - 0.17, s / 2.0), &box_tape);
            }
        }
    }
    b.block(Vec2::new(bx, bz), Vec2::new(1.95, 1.35));
    // a stray box
    b.cube(None, Vec3::new(1.0, 0.5, 0.8), Vec3::new(5.0, 0.25, -2.2), &cardboard);
    b.cube(None, Vec3::new(0.18, 0.01, 0.81), Vec3::new(5.0, 0.505, -2.2), &box_tape);
    b.block(Vec2::new(5.0, -2.2), Vec2::new(0.5, 0.4));

    // ---------- wall clock ----------
    let clock = b.group(None, Transform::from_xyz(4.3, 3.6, -HALF_D + 0.05));
    b.part(
        Some(clock),
        Torus::new(0.38, 0.5),
        &red,
        Transform::from_xyz(0.0, 0.0, 0.06).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    b.part(
        Some(clock),
        Cylinder::new(0.4, 0.06),
        &white,
        Transform::from_xyz(0.0, 0.0, 0.04).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    for (len, width, speed, offset, z) in [(0.24, 0.04, 0.01, 2.6, 0.09), (0.33, 0.025, 0.12, 0.0, 0.1)] {
        let pivot = b.group(Some(clock), Transform::from_xyz(0.0, 0.0, z));
        b.commands.entity(pivot).insert(ClockHand { speed, offset });
        b.cube(Some(pivot), Vec3::new(width, len, 0.01), Vec3::new(0.0, len / 2.0, 0.0), &dark);
    }

    // ---------- lockers (right wall) ----------
    for i in 0..3 {
        let z = -2.7 + i as f32 * 0.95;
        let g = b.group(None, Transform::from_xyz(HALF_W - 0.45, 0.0, z));
        b.cube(Some(g), Vec3::new(0.85, 2.5, 0.9), Vec3::new(0.0, 1.25, 0.0), &locker);
        b.cube(Some(g), Vec3::new(0.02, 2.1, 0.7), Vec3::new(-0.43, 1.2, 0.0), &glass);
        b.cube(Some(g), Vec3::new(0.05, 0.4, 0.06), Vec3::new(-0.46, 1.25, 0.26), &steel);
    }
    b.block(Vec2::new(HALF_W - 0.45, -1.75), Vec2::new(0.45, 1.45));

    // first aid box
    let aid = b.group(None, Transform::from_xyz(HALF_W - 0.12, 2.1, 3.9));
    b.cube(Some(aid), Vec3::new(0.24, 0.75, 0.95), Vec3::ZERO, &white);
    b.cube(Some(aid), Vec3::new(0.02, 0.45, 0.13), Vec3::new(-0.125, 0.0, 0.0), &green);
    b.cube(Some(aid), Vec3::new(0.02, 0.13, 0.45), Vec3::new(-0.125, 0.0, 0.0), &green);

    // ---------- control desk ----------
    let desk = b.group(None, Transform::from_xyz(3.3, 0.0, 1.1));
    b.rounded_box(Some(desk), Vec3::new(3.0, 1.3, 1.7), 0.06, Transform::from_xyz(0.0, 0.65, 0.0), &white);
    // slanted console face with two monitors
    let face = b.group(
        Some(desk),
        Transform::from_xyz(0.0, 1.0, 0.9).with_rotation(Quat::from_rotation_x(-0.25)),
    );
    b.cube(Some(face), Vec3::new(2.9, 1.15, 0.08), Vec3::ZERO, &dark);
    for s in [-1.0, 1.0] {
        b.cube(Some(face), Vec3::new(1.25, 0.75, 0.02), Vec3::new(s * 0.7, 0.1, 0.05), &screen);
        // keypads
        b.cube(Some(face), Vec3::new(0.5, 0.18, 0.05), Vec3::new(s * 0.7, -0.45, 0.06), &white);
        b.cube(Some(face), Vec3::new(0.2, 0.08, 0.02), Vec3::new(s * 0.7 + 0.1, -0.45, 0.09), &lcd);
    }
    b.cube(Some(desk), Vec3::new(2.9, 0.06, 0.35), Vec3::new(0.0, 0.5, 1.05), &dark);
    // knobs on top
    for i in 0..3 {
        let x = -0.75 + i as f32 * 0.3;
        b.part(Some(desk), Cylinder::new(0.09, 0.4), &dark, Transform::from_xyz(x, 1.5, -0.1));
        b.part(Some(desk), Sphere::new(0.09).mesh().uv(12, 6), &dark, Transform::from_xyz(x, 1.7, -0.1));
    }
    b.cube(Some(desk), Vec3::new(0.7, 0.01, 0.05), Vec3::new(0.6, 1.305, -0.3), &dark);
    b.block(Vec2::new(3.3, 1.25), Vec2::new(1.55, 1.0));

    // ---------- bins, extinguisher, broom ----------
    for (x, z) in [(-7.1, 3.3), (7.25, 4.4)] {
        let g = b.group(None, Transform::from_xyz(x, 0.0, z));
        b.part(Some(g), Cylinder::new(0.48, 1.05), &steel, Transform::from_xyz(0.0, 0.525, 0.0));
        b.part(
            Some(g),
            Torus::new(0.46, 0.53),
            &steel,
            Transform::from_xyz(0.0, 1.05, 0.0),
        );
        b.part(Some(g), Cylinder::new(0.46, 0.04), &trim, Transform::from_xyz(0.0, 1.06, 0.0));
        b.block(Vec2::new(x, z), Vec2::splat(0.5));
    }
    let ext = b.group(None, Transform::from_xyz(-6.6, 0.0, 2.3));
    b.part(Some(ext), Cylinder::new(0.25, 0.9), &orange, Transform::from_xyz(0.0, 0.45, 0.0));
    b.part(Some(ext), Sphere::new(0.25).mesh().uv(16, 8), &orange, Transform::from_xyz(0.0, 0.9, 0.0));
    b.part(Some(ext), Cylinder::new(0.06, 0.25), &dark, Transform::from_xyz(0.0, 1.2, 0.0));
    b.part(
        Some(ext),
        Cylinder::new(0.035, 0.5),
        &dark,
        Transform::from_xyz(0.2, 1.25, 0.0).with_rotation(Quat::from_rotation_z(-1.2)),
    );
    b.block(Vec2::new(-6.6, 2.3), Vec2::splat(0.3));

    let broom = b.group(
        None,
        Transform::from_xyz(6.3, 0.0, 4.3).with_rotation(Quat::from_rotation_y(0.5)),
    );
    b.part(
        Some(broom),
        Cylinder::new(0.04, 2.2),
        &wood,
        Transform::from_xyz(0.9, 0.35, 0.0).with_rotation(Quat::from_rotation_z(1.25)),
    );
    b.cube(Some(broom), Vec3::new(0.25, 0.14, 0.9), Vec3::new(-0.15, 0.07, 0.0), &wood);
    b.cube(Some(broom), Vec3::new(0.22, 0.1, 0.85), Vec3::new(-0.15, 0.05, 0.0), &dark);

    // ---------- giant desk clutter (pushable!) ----------
    for (x, z, yaw) in [(-3.9, 2.9, 0.6), (-4.7, 1.2, -0.4), (-1.9, 3.4, 2.4)] {
        let g = b.group(None, Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(yaw)));
        b.commands.entity(g).insert(Pushable { radius: 0.4 });
        // The screw lies on its side, resting on the rim of its head and the tip of its
        // shaft. `body` sits at the centre of the head and its local X axis is the screw's
        // axis (head at x = 0, tip toward -X), tilted so the tip touches the floor.
        let (head_r, shaft_r, shaft_len): (f32, f32, f32) = (0.25, 0.11, 0.6);
        let tip = 0.06 + shaft_len;
        let tilt = ((head_r - shaft_r) / tip).asin();
        let body = b.group(
            Some(g),
            Transform::from_xyz(0.3, head_r, 0.0).with_rotation(Quat::from_rotation_z(tilt)),
        );
        b.part(
            Some(body),
            Cylinder::new(shaft_r, shaft_len),
            &chrome,
            Transform::from_xyz(-0.06 - shaft_len / 2.0, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
        );
        for i in 0..5 {
            b.part(
                Some(body),
                Torus::new(0.1, 0.135),
                &chrome,
                Transform::from_xyz(-0.58 + i as f32 * 0.11, 0.0, 0.0)
                    .with_rotation(Quat::from_rotation_z(FRAC_PI_2 + 0.15)),
            );
        }
        let head = b.group(
            Some(body),
            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
        );
        b.part(Some(head), Cylinder::new(head_r, 0.12), &chrome, Transform::IDENTITY);
        b.cube(Some(head), Vec3::new(0.32, 0.02, 0.06), Vec3::new(0.0, -0.06, 0.0), &dark);
        b.cube(Some(head), Vec3::new(0.06, 0.02, 0.32), Vec3::new(0.0, -0.06, 0.0), &dark);
    }
    for (x, z, tilt) in [(-0.7, 2.2, 0.0), (-1.1, 2.9, 1.3)] {
        let g = b.group(None, Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(tilt)));
        b.commands.entity(g).insert(Pushable { radius: 0.3 });
        let pin = b.group(
            Some(g),
            Transform::from_xyz(0.0, 0.22, 0.0).with_rotation(Quat::from_rotation_z(if tilt > 0.5 { 1.3 } else { 0.0 })),
        );
        b.part(Some(pin), Cylinder::new(0.2, 0.14), &red, Transform::from_xyz(0.0, 0.18, 0.0));
        b.part(Some(pin), Cylinder::new(0.12, 0.25), &red, Transform::from_xyz(0.0, 0.0, 0.0));
        b.part(Some(pin), Cylinder::new(0.17, 0.08), &red, Transform::from_xyz(0.0, -0.15, 0.0));
        b.part(Some(pin), Cylinder::new(0.02, 0.3), &chrome, Transform::from_xyz(0.0, -0.32, 0.0));
    }
    // binder clip
    let clip = b.group(None, Transform::from_xyz(0.2, 0.0, 3.1).with_rotation(Quat::from_rotation_y(-0.25)));
    b.commands.entity(clip).insert(Pushable { radius: 0.6 });
    for s in [-1.0, 1.0] {
        b.part(
            Some(clip),
            Cuboid::new(1.1, 0.05, 0.75),
            &dark,
            Transform::from_xyz(0.0, 0.33, s * 0.18).with_rotation(Quat::from_rotation_x(s * 1.08)),
        );
        // wire handle loops
        for side in [-1.0, 1.0] {
            b.part(
                Some(clip),
                Cylinder::new(0.02, 0.9),
                &chrome,
                Transform::from_xyz(side * 0.42, 1.0, s * 0.12).with_rotation(Quat::from_rotation_x(s * 0.25)),
            );
        }
        b.part(
            Some(clip),
            Cylinder::new(0.02, 0.84),
            &chrome,
            Transform::from_xyz(0.0, 1.43, s * 0.23).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
        );
    }
    b.part(
        Some(clip),
        Cylinder::new(0.07, 1.1),
        &dark,
        Transform::from_xyz(0.0, 0.62, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
    );

    // ---------- lights ----------
    b.commands.spawn((
        DirectionalLight {
            color: Color::srgb(0.95, 0.97, 1.0),
            illuminance: 5_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(5.0, 12.0, 6.0).looking_at(Vec3::new(0.0, 0.0, 0.0), Vec3::Y),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 18.0,
            maximum_distance: 40.0,
            ..default()
        }
        .build(),
    ));
    // a soft "skylight" pool on the taped area
    b.commands.spawn((
        SpotLight {
            color: Color::srgb(0.95, 0.98, 1.0),
            intensity: 9_000_000.0,
            range: 30.0,
            radius: 1.0,
            inner_angle: 0.32,
            outer_angle: 0.5,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-0.8, 13.0, 3.5).looking_at(Vec3::new(-0.3, 0.0, 1.8), Vec3::Y),
    ));

    crate::room2::build(&mut b);
    crate::outdoor::build(&mut b);
    crate::depot::build(&mut b);

    let obstacles = Obstacles(std::mem::take(&mut b.obstacles));
    let ground = Ground(std::mem::take(&mut b.ground));
    commands.insert_resource(obstacles);
    commands.insert_resource(ground);
}

/// The wall between room 1 and room 2, split around a framed doorway.
fn shared_wall(b: &mut Builder, wall: &Handle<StandardMaterial>, trim: &Handle<StandardMaterial>) {
    let x = HALF_W + 0.15;
    let (d0, d1) = DOOR_Z;
    let z_back = -HALF_D - 0.3;
    let z_front = FRONT_Z + 0.3;
    for (za, zb) in [(z_back, d0), (d1, z_front)] {
        let e = b.cube(
            None,
            Vec3::new(0.3, WALL_H, zb - za),
            Vec3::new(x, WALL_H / 2.0, (za + zb) / 2.0),
            wall,
        );
        b.commands.entity(e).insert(NotShadowCaster);
        b.obstacles.push((Vec2::new(x - 0.25, za), Vec2::new(x + 0.25, zb)));
    }
    // wall above the door
    let e = b.cube(
        None,
        Vec3::new(0.3, WALL_H - DOOR_H, d1 - d0),
        Vec3::new(x, (WALL_H + DOOR_H) / 2.0, (d0 + d1) / 2.0),
        wall,
    );
    b.commands.entity(e).insert(NotShadowCaster);
    // door frame
    // (2 cm into the opening, so it never shares a plane with the wall's cut edges)
    for z in [d0 - 0.06, d1 + 0.06] {
        b.cube(None, Vec3::new(0.5, DOOR_H + 0.16, 0.16), Vec3::new(x, (DOOR_H + 0.16) / 2.0, z), trim);
    }
    b.cube(
        None,
        Vec3::new(0.5, 0.16, d1 - d0 + 0.32),
        Vec3::new(x, DOOR_H + 0.06, (d0 + d1) / 2.0),
        trim,
    );
    // skirting on both sides of the shared wall
    for side in [-1.0, 1.0] {
        let sx = x + side * 0.18;
        for (za, zb) in [(-HALF_D, d0 - 0.16), (d1 + 0.16, FRONT_Z)] {
            b.cube(None, Vec3::new(0.06, 0.12, zb - za), Vec3::new(sx, 0.06, (za + zb) / 2.0), trim);
        }
    }
}

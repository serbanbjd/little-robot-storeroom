//! The second room: a loading bay with a ramp up to a raised platform,
//! plus a couple of crates to jump onto.

use crate::build::{Builder, Surface};
use crate::scene::{FRONT_Z, HALF_D, ROOM2_MAX_X, ROOM2_MIN_X, WALL_H};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Raised platform in the back-right corner.
pub const PLATFORM_MIN: Vec2 = Vec2::new(17.0, -HALF_D);
pub const PLATFORM_MAX: Vec2 = Vec2::new(ROOM2_MAX_X, -0.6);
pub const PLATFORM_H: f32 = 1.3;
/// Ramp leading up to the platform's left edge.
pub const RAMP_MIN: Vec2 = Vec2::new(12.6, -3.7);
pub const RAMP_MAX: Vec2 = Vec2::new(17.0, -1.7);

pub fn build(b: &mut Builder) {
    let t = b.tex.clone();
    let wall = b.textured(Color::srgb(0.84, 0.92, 0.91), &t.wall, Vec2::new(3.5, 1.25), 0.9, 0.0);
    let floor = b.textured(Color::srgb(0.61, 0.70, 0.73), &t.floor, Vec2::new(3.5, 2.7), 0.85, 0.0);
    let trim = b.mat(Color::srgb(0.69, 0.77, 0.78), 0.8, 0.0);
    let concrete = b.textured(Color::srgb(0.76, 0.81, 0.85), &t.floor, Vec2::new(1.4, 1.1), 0.95, 0.0);
    let ramp = b.textured(Color::srgb(0.70, 0.76, 0.80), &t.plate, Vec2::new(3.0, 3.0), 0.45, 0.6);
    let yellow = b.mat(Color::srgb(0.95, 0.78, 0.15), 0.6, 0.0);
    let dark = b.mat(Color::srgb(0.06, 0.06, 0.07), 0.5, 0.2);
    let wood = b.textured(Color::srgb(0.98, 0.80, 0.50), &t.wood, Vec2::ONE, 0.9, 0.0);
    let crate_wood = b.textured(Color::srgb(0.90, 0.68, 0.42), &t.wood, Vec2::ONE, 0.9, 0.0);
    let cardboard = b.textured(Color::srgb(1.0, 0.86, 0.86), &t.cardboard, Vec2::ONE, 0.9, 0.0);
    let box_tape = b.mat(Color::srgb(0.78, 0.64, 0.66), 0.6, 0.0);
    let warm_glow = b.glow(Color::srgb(1.0, 0.82, 0.5), 3.0);

    let (x0, x1) = (ROOM2_MIN_X - 0.3, ROOM2_MAX_X);
    let cx = (x0 + x1) / 2.0;

    // ---------- shell ----------
    let e = b.cube(
        None,
        Vec3::new(x1 - x0 + 0.6, 0.3, HALF_D + FRONT_Z + 0.6),
        Vec3::new(cx + 0.3, -0.15, (FRONT_Z - HALF_D) / 2.0),
        &floor,
    );
    b.commands.entity(e).insert(NotShadowCaster);
    let e = b.cube(
        None,
        Vec3::new(x1 - x0 + 0.6, WALL_H, 0.3),
        Vec3::new(cx + 0.3, WALL_H / 2.0, -HALF_D - 0.15),
        &wall,
    );
    b.commands.entity(e).insert(NotShadowCaster);
    let e = b.cube(
        None,
        Vec3::new(0.3, WALL_H, HALF_D + FRONT_Z + 0.3),
        Vec3::new(x1 + 0.15, WALL_H / 2.0, (FRONT_Z - HALF_D) / 2.0 - 0.15),
        &wall,
    );
    b.commands.entity(e).insert(NotShadowCaster);
    b.cube(None, Vec3::new(x1 - ROOM2_MIN_X, 0.12, 0.06), Vec3::new((ROOM2_MIN_X + x1) / 2.0, 0.06, -HALF_D + 0.03), &trim);
    b.cube(
        None,
        Vec3::new(0.06, 0.12, HALF_D + FRONT_Z),
        Vec3::new(x1 - 0.03, 0.06, (FRONT_Z - HALF_D) / 2.0),
        &trim,
    );

    // ---------- platform ----------
    let size = PLATFORM_MAX - PLATFORM_MIN;
    let mid = (PLATFORM_MIN + PLATFORM_MAX) / 2.0;
    b.cube(
        None,
        Vec3::new(size.x, PLATFORM_H, size.y),
        Vec3::new(mid.x, PLATFORM_H / 2.0, mid.y),
        &concrete,
    );
    b.ground.push(Surface::Flat {
        min: PLATFORM_MIN,
        max: PLATFORM_MAX,
        h: PLATFORM_H,
    });
    // hazard stripes along the open edges
    let stripe = 0.3;
    let n = (size.x / stripe) as i32;
    for i in 0..n {
        let m = if i % 2 == 0 { &yellow } else { &dark };
        b.cube(
            None,
            Vec3::new(stripe, 0.012, 0.14),
            Vec3::new(PLATFORM_MIN.x + (i as f32 + 0.5) * stripe, PLATFORM_H + 0.006, PLATFORM_MAX.y - 0.08),
            m,
        );
    }
    let n = (size.y / stripe) as i32;
    for i in 0..n {
        let z = PLATFORM_MIN.y + (i as f32 + 0.5) * stripe;
        if z > RAMP_MIN.y && z < RAMP_MAX.y {
            continue;
        }
        let m = if i % 2 == 0 { &yellow } else { &dark };
        b.cube(None, Vec3::new(0.14, 0.012, stripe), Vec3::new(PLATFORM_MIN.x + 0.08, PLATFORM_H + 0.006, z), m);
    }

    // ---------- ramp (a wedge rising along +X) ----------
    let run = RAMP_MAX.x - RAMP_MIN.x;
    let width = RAMP_MAX.y - RAMP_MIN.y;
    let wedge = Extrusion::new(
        Triangle2d::new(Vec2::ZERO, Vec2::new(run, 0.0), Vec2::new(run, PLATFORM_H)),
        width,
    );
    b.part(
        None,
        wedge,
        &ramp,
        Transform::from_xyz(RAMP_MIN.x, 0.0, (RAMP_MIN.y + RAMP_MAX.y) / 2.0),
    );
    // grip strips across the ramp
    let slope = (PLATFORM_H / run).atan();
    for i in 1..8 {
        let t = i as f32 / 8.0;
        b.part(
            None,
            Cuboid::new(0.08, 0.02, width - 0.1),
            &yellow,
            Transform::from_xyz(RAMP_MIN.x + t * run, t * PLATFORM_H + 0.01, (RAMP_MIN.y + RAMP_MAX.y) / 2.0)
                .with_rotation(Quat::from_rotation_z(slope)),
        );
    }
    b.ground.push(Surface::RampX {
        min: RAMP_MIN,
        max: RAMP_MAX,
        h0: 0.0,
        h1: PLATFORM_H,
    });

    // ---------- stuff on the platform ----------
    let (px, pz) = (20.4, -3.6);
    b.pallet_at(Vec3::new(px, pz, PLATFORM_H), Vec2::new(2.4, 1.6), &wood);
    for (dx, dz, s, layer) in [(-0.6, 0.0, 1.0, 0), (0.55, 0.0, 1.0, 0), (0.0, -0.1, 0.85, 1)] {
        let y = PLATFORM_H + 0.18 + s / 2.0 + layer as f32 * 1.0;
        b.cube(None, Vec3::splat(s), Vec3::new(px + dx, y, pz + dz), &cardboard);
        b.cube(None, Vec3::new(0.16, 0.01, s + 0.01), Vec3::new(px + dx, y + s / 2.0, pz + dz), &box_tape);
    }
    b.block(Vec2::new(px, pz), Vec2::new(1.25, 0.85));

    // ---------- crates to jump on ----------
    for (x, z, h) in [(11.2, 2.6, 0.45), (12.5, 3.3, 0.9)] {
        let s = 1.1;
        let g = b.group(None, Transform::from_xyz(x, 0.0, z));
        b.cube(Some(g), Vec3::new(s, h, s), Vec3::new(0.0, h / 2.0, 0.0), &crate_wood);
        // plank lines
        for i in 0..3 {
            let y = h * (i as f32 + 0.5) / 3.0;
            b.cube(Some(g), Vec3::new(s + 0.01, 0.025, s + 0.01), Vec3::new(0.0, y, 0.0), &wood);
        }
        b.ground.push(Surface::Flat {
            min: Vec2::new(x - s / 2.0, z - s / 2.0),
            max: Vec2::new(x + s / 2.0, z + s / 2.0),
            h,
        });
    }

    // ---------- wall decor ----------
    // a big chevron sign pointing up the ramp
    let sign = b.group(None, Transform::from_xyz(14.6, 2.9, -HALF_D + 0.03));
    b.cube(Some(sign), Vec3::new(2.0, 0.9, 0.03), Vec3::ZERO, &yellow);
    for i in 0..3 {
        let x = -0.55 + i as f32 * 0.55;
        for s in [-1.0, 1.0] {
            b.part(
                Some(sign),
                Cuboid::new(0.36, 0.09, 0.02),
                &dark,
                Transform::from_xyz(x, s * 0.11, 0.02).with_rotation(Quat::from_rotation_z(-s * 0.7)),
            );
        }
    }
    // hanging lamp over the platform
    b.cube(None, Vec3::new(0.03, 1.2, 0.03), Vec3::new(19.5, WALL_H - 0.6, -2.6), &dark);
    let shade = b.part(
        None,
        Cone {
            radius: 0.35,
            height: 0.3,
        },
        &dark,
        Transform::from_xyz(19.5, WALL_H - 1.25, -2.6),
    );
    b.commands.entity(shade).insert(NotShadowCaster);
    b.part(
        None,
        Sphere::new(0.12).mesh().uv(16, 8),
        &warm_glow,
        Transform::from_xyz(19.5, WALL_H - 1.4, -2.6),
    );
    b.commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.8, 0.5),
            intensity: 250_000.0,
            range: 10.0,
            radius: 0.1,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(19.5, WALL_H - 1.55, -2.6),
    ));
    // soft pool of light in the middle of the room
    b.commands.spawn((
        SpotLight {
            color: Color::srgb(0.95, 0.98, 1.0),
            intensity: 7_000_000.0,
            range: 30.0,
            radius: 1.0,
            inner_angle: 0.32,
            outer_angle: 0.55,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(cx, 13.0, 1.8).looking_at(Vec3::new(cx, 0.0, 1.2), Vec3::Y),
    ));
}

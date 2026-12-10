//! The little cardboard robot the player drives around.

use crate::build::{Builder, Obstacles};
use crate::scene::{Pushable, FRONT_Z, HALF_D, HALF_W};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

const SCALE: f32 = 1.35;
const RADIUS: f32 = 0.42 * SCALE;
const MAX_SPEED: f32 = 3.2;
const ACCEL: f32 = 12.0;
const WHEEL_R: f32 = 0.09;

#[derive(Component)]
pub struct Robot {
    pub velocity: Vec2,
    pub yaw: f32,
}

#[derive(Component)]
struct Wheel;

#[derive(Component)]
struct Chassis;

#[derive(Component)]
struct Headlight;

pub struct RobotPlugin;

impl Plugin for RobotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_robot)
            .add_systems(
                Update,
                (drive, (push_props, animate_robot, toggle_headlights)).chain(),
            );
    }
}

fn spawn_robot(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut b = Builder::new(&mut commands, &mut meshes, &mut materials);
    let tan = b.mat(Color::srgb(0.80, 0.63, 0.42), 0.85, 0.0);
    let seam = b.mat(Color::srgb(0.66, 0.50, 0.32), 0.9, 0.0);
    let rubber = b.mat(Color::srgb(0.07, 0.07, 0.08), 0.7, 0.0);
    let eye = b.glow(Color::srgb(1.0, 0.98, 0.92), 8.0);

    let yaw = 0.35;
    let root = b.group(
        None,
        Transform::from_xyz(-2.4, 0.0, 1.0)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(SCALE)),
    );
    b.commands.entity(root).insert(Robot {
        velocity: Vec2::ZERO,
        yaw,
    });

    // body (local +Z is forward)
    let chassis = b.group(Some(root), Transform::from_xyz(0.0, 0.0, 0.0));
    b.commands.entity(chassis).insert(Chassis);
    b.rounded_box(
        Some(chassis),
        Vec3::new(0.72, 0.5, 0.62),
        0.12,
        Transform::from_xyz(0.0, 0.43, 0.0),
        &tan,
    );
    // cardboard flap seam on top + front lip
    b.cube(Some(chassis), Vec3::new(0.5, 0.012, 0.02), Vec3::new(0.0, 0.681, 0.0), &seam);
    b.cube(Some(chassis), Vec3::new(0.52, 0.03, 0.02), Vec3::new(0.0, 0.3, 0.311), &seam);
    // headlight eyes
    for s in [-1.0, 1.0] {
        b.part(
            Some(chassis),
            Sphere::new(0.075).mesh().uv(16, 8),
            &eye,
            Transform::from_xyz(s * 0.17, 0.47, 0.29).with_scale(Vec3::new(1.0, 0.85, 0.6)),
        );
    }
    let light = b
        .commands
        .spawn((
            SpotLight {
                color: Color::srgb(1.0, 0.96, 0.85),
                intensity: 400_000.0,
                range: 8.0,
                radius: 0.05,
                inner_angle: 0.25,
                outer_angle: 0.6,
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_xyz(0.0, 0.47, 0.36)
                .looking_at(Vec3::new(0.0, 0.0, 3.0), Vec3::Y),
            Headlight,
            ChildOf(chassis),
        ))
        .id();
    let _ = light;

    // wheels
    for sx in [-1.0, 1.0] {
        for sz in [-1.0, 1.0] {
            let hub = b.group(Some(root), Transform::from_xyz(sx * 0.33, WHEEL_R, sz * 0.2));
            b.commands.entity(hub).insert(Wheel);
            b.part(
                Some(hub),
                Cylinder::new(WHEEL_R, 0.07),
                &rubber,
                Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            );
            // a stub so the spin is visible
            b.cube(Some(hub), Vec3::new(0.075, 0.03, 0.12), Vec3::ZERO, &seam);
        }
    }
}

fn drive(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    obstacles: Res<Obstacles>,
    mut q: Query<(&mut Robot, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    let mut input = Vec2::ZERO;
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        input.y -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        input.y += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        input.x -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        input.x += 1.0;
    }
    let boost = if keys.pressed(KeyCode::ShiftLeft) { 1.6 } else { 1.0 };

    for (mut robot, mut tf) in &mut q {
        let target = input.normalize_or_zero() * MAX_SPEED * boost;
        let dv = target - robot.velocity;
        let step = ACCEL * dt;
        robot.velocity += if dv.length() > step { dv.normalize() * step } else { dv };

        let mut pos = Vec2::new(tf.translation.x, tf.translation.z) + robot.velocity * dt;
        pos = resolve(pos, RADIUS, &obstacles);

        // face the direction of travel
        if robot.velocity.length() > 0.2 {
            let want = robot.velocity.x.atan2(robot.velocity.y);
            let mut diff = want - robot.yaw;
            diff = (diff + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            robot.yaw += diff * (10.0 * dt).min(1.0);
        }
        tf.translation.x = pos.x;
        tf.translation.z = pos.y;
        tf.rotation = Quat::from_rotation_y(robot.yaw);
    }
}

/// Keep a circle inside the room and out of every obstacle box.
fn resolve(mut p: Vec2, r: f32, obstacles: &Obstacles) -> Vec2 {
    for _ in 0..2 {
        for (min, max) in &obstacles.0 {
            let closest = p.clamp(*min, *max);
            let d = p - closest;
            let len = d.length();
            if len < r {
                if len > 1e-4 {
                    p = closest + d / len * r;
                } else {
                    // centre is inside the box: push out the shortest way
                    let push = [
                        (p.x - min.x + r, Vec2::NEG_X),
                        (max.x - p.x + r, Vec2::X),
                        (p.y - min.y + r, Vec2::NEG_Y),
                        (max.y - p.y + r, Vec2::Y),
                    ];
                    let (amt, dir) = push
                        .into_iter()
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .unwrap();
                    p += dir * amt;
                }
            }
        }
        p.x = p.x.clamp(-HALF_W + r, HALF_W - r);
        p.y = p.y.clamp(-HALF_D + r, FRONT_Z - r);
    }
    p
}

fn push_props(
    time: Res<Time>,
    obstacles: Res<Obstacles>,
    robot: Single<(&Robot, &Transform), Without<Pushable>>,
    mut props: Query<(&Pushable, &mut Transform)>,
) {
    let (robot, rtf) = *robot;
    let rp = Vec2::new(rtf.translation.x, rtf.translation.z);
    let dt = time.delta_secs().min(0.05);
    for (prop, mut tf) in &mut props {
        let pp = Vec2::new(tf.translation.x, tf.translation.z);
        let d = pp - rp;
        let min = RADIUS + prop.radius;
        if d.length() < min && d.length() > 1e-4 {
            let n = d.normalize();
            let target = rp + n * min;
            let new = resolve(target, prop.radius, &obstacles);
            tf.translation.x = new.x;
            tf.translation.z = new.y;
            // spin a little depending on how hard we hit it
            let side = n.perp_dot(robot.velocity);
            tf.rotate_y(side * dt * 1.5);
        }
    }
}

fn animate_robot(
    time: Res<Time>,
    robot: Single<&Robot>,
    mut wheels: Query<&mut Transform, (With<Wheel>, Without<Chassis>)>,
    mut chassis: Query<&mut Transform, (With<Chassis>, Without<Wheel>)>,
) {
    let speed = robot.velocity.length();
    let dt = time.delta_secs();
    for mut w in &mut wheels {
        w.rotate_local_x(speed * dt / (WHEEL_R * SCALE));
    }
    let t = time.elapsed_secs();
    for mut c in &mut chassis {
        let bob = (t * 18.0).sin() * 0.012 * (speed / MAX_SPEED).min(1.0) + (t * 2.0).sin() * 0.006;
        c.translation.y = bob;
        // lean back slightly when accelerating
        c.rotation = Quat::from_rotation_x(-0.04 * (speed / MAX_SPEED).min(1.0));
    }
}

fn toggle_headlights(keys: Res<ButtonInput<KeyCode>>, mut q: Query<&mut Visibility, With<Headlight>>) {
    if keys.just_pressed(KeyCode::KeyF) {
        for mut v in &mut q {
            *v = match *v {
                Visibility::Hidden => Visibility::Inherited,
                _ => Visibility::Hidden,
            };
        }
    }
}

//! The little cardboard robots the players drive around, with a bit of
//! home-made physics: gravity, ramps, falling off ledges and jumping.
//!
//! A robot never looks at the keyboard or a controller itself. It only reads
//! its `PlayerInput` (see `players.rs`), so the same code can drive a robot
//! from a local device now and from inputs sent over the network later.

use crate::build::{Builder, Ground, Obstacles};
use crate::players::{Player, PlayerInput};
use crate::textures::Textures;
use crate::outdoor::{self, YARD_MAX, YARD_MIN};
use crate::scene::{Pushable, HALF_W};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

pub const SCALE: f32 = 1.35;
pub const RADIUS: f32 = 0.42 * SCALE;
const MAX_SPEED: f32 = 3.2;
const ACCEL: f32 = 12.0;
/// How fast the robot turns, in radians per second.
const TURN_RATE: f32 = 2.6;
/// Top speed in reverse, as a fraction of forward speed.
const REVERSE: f32 = 0.6;
/// How much steering you keep while in the air.
const AIR_CONTROL: f32 = 0.6;
const WHEEL_R: f32 = 0.09;
const GRAVITY: f32 = 22.0;
/// Upward speed of a jump; gives a hop of roughly JUMP_V² / 2g ≈ 0.85 m.
const JUMP_V: f32 = 6.1;
/// Highest ledge the robot can roll up without jumping.
const STEP_UP: f32 = 0.22;
/// Largest drop the wheels stay glued to the ground for (ramps, small steps).
const SNAP_DOWN: f32 = 0.2;
/// Grace period after leaving a ledge where a jump still works.
const COYOTE_TIME: f32 = 0.1;

#[derive(Component, Default)]
pub struct Robot {
    pub velocity: Vec2,
    pub yaw: f32,
    /// Height of the robot's base above the floor.
    pub y: f32,
    pub vy: f32,
    pub grounded: bool,
    /// How much something heavy in tow slows the robot: 0 not at all, 1 to a stop.
    pub drag: f32,
    air_time: f32,
    /// Body tilt (slope / tumble), applied on top of the yaw.
    tilt: Quat,
    /// Landing squash: amplitude and time since landing.
    squash: f32,
    since_land: f32,
    /// When hanging over an edge: the axis it tips about, how far, and the
    /// pivot point (the supporting edge) relative to the robot's base.
    edge_axis: Vec3,
    edge_angle: f32,
    pivot: Vec3,
}

/// Where the robot starts (x, z) and which way it faces; used again on restart.
#[derive(Resource, Clone, Copy)]
pub struct StartPos {
    pub pos: Vec2,
    pub yaw: f32,
}

/// When true the robot ignores the driving keys (e.g. after a run ends).
#[derive(Resource, Default)]
pub struct InputLock(pub bool);

impl StartPos {
    /// Where player `id` lines up: in a row, to the right of player one.
    pub fn for_player(self, id: u8, obstacles: &Obstacles) -> StartPos {
        let right = Vec2::new(self.yaw.cos(), -self.yaw.sin());
        let pos = resolve(self.pos + right * 1.3 * id as f32, RADIUS, &obstacles.0);
        StartPos { pos, yaw: self.yaw }
    }
}

/// A robot whose player is leaving; it is removed at the end of the frame, once
/// everything else has had a chance to let go of it.
#[derive(Component)]
pub struct Leaving;

impl Robot {
    /// Put the robot back at the start, at rest.
    pub fn reset(&mut self, tf: &mut Transform, start: StartPos) {
        *self = Robot {
            yaw: start.yaw,
            ..default()
        };
        tf.translation = Vec3::new(start.pos.x, 0.0, start.pos.y);
        tf.rotation = Quat::from_rotation_y(start.yaw);
    }
}

#[derive(Component)]
struct Wheel;

#[derive(Component)]
pub struct Chassis;

/// A robot's headlight, and the robot it belongs to.
#[derive(Component)]
struct Headlight(Entity);

pub struct RobotPlugin;

impl Plugin for RobotPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputLock>()
            .add_systems(Startup, spawn_first_robot)
            .add_systems(
                Update,
                (drive, bump_robots, (push_props, animate_robot, toggle_headlights)).chain(),
            )
            .add_systems(PostUpdate, remove_leavers);
    }
}

fn spawn_first_robot(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    tex: Res<Textures>,
) {
    let mut b = Builder::new(&mut commands, &mut meshes, &mut materials, &tex);
    // `WAREHOUSE_START=x,z` overrides where the robot starts.
    let start = std::env::var("WAREHOUSE_START")
        .ok()
        .and_then(|v| {
            let mut it = v.split(',').map(|n| n.trim().parse::<f32>().ok());
            Some(Vec2::new(it.next()??, it.next()??))
        })
        .unwrap_or(Vec2::new(-2.4, 1.0));
    let yaw = 0.35;
    b.commands.insert_resource(StartPos { pos: start, yaw });
    spawn_robot(&mut b, Player { id: 0 }, start, 0.0, yaw);
}

/// Build a robot for `player` at (x, z) = `pos`, `y` above the floor. Player
/// one is plain cardboard; the others are painted blue, green and pink so you
/// can tell them apart.
pub fn spawn_robot(b: &mut Builder, player: Player, pos: Vec2, y: f32, yaw: f32) -> Entity {
    let t = b.tex.clone();
    let (body, trim) = match player.id {
        0 => (Color::srgb(0.92, 0.73, 0.50), Color::srgb(0.66, 0.50, 0.32)),
        1 => (Color::srgb(0.42, 0.68, 0.95), Color::srgb(0.22, 0.40, 0.66)),
        2 => (Color::srgb(0.50, 0.86, 0.56), Color::srgb(0.24, 0.52, 0.32)),
        _ => (Color::srgb(0.96, 0.52, 0.62), Color::srgb(0.66, 0.26, 0.36)),
    };
    let tan = b.textured(body, &t.cardboard, Vec2::ONE, 0.85, 0.0);
    let seam = b.mat(trim, 0.9, 0.0);
    let rubber = b.mat(Color::srgb(0.07, 0.07, 0.08), 0.7, 0.0);
    let eye = b.glow(Color::srgb(1.0, 0.98, 0.92), 8.0);

    let root = b.group(
        None,
        Transform::from_xyz(pos.x, y, pos.y)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(SCALE)),
    );
    b.commands.entity(root).insert((
        Robot {
            yaw,
            y,
            // dropped in from above: let it fall onto whatever is below
            grounded: y <= 0.0,
            ..default()
        },
        player,
        PlayerInput::default(),
    ));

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
            Headlight(root),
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
    root
}

pub fn drive(
    time: Res<Time>,
    lock: Res<InputLock>,
    obstacles: Res<Obstacles>,
    ground: Res<Ground>,
    mut q: Query<(&mut Robot, &mut Transform, &PlayerInput)>,
) {
    let dt = time.delta_secs().min(0.05);

    for (mut robot, mut tf, input) in &mut q {
        // throttle: forward and reverse. steer: left (+) and right (-).
        let (throttle, steer, mut jump) = (input.throttle, input.steer, input.jump);
        let boost = if input.boost { 1.6 } else { 1.0 };
        let (throttle, steer) = if lock.0 { (0.0, 0.0) } else { (throttle, steer) };
        jump &= !lock.0;
        let r = &mut *robot;

        // --- horizontal ---
        let cur = Vec2::new(tf.translation.x, tf.translation.z);
        // --- steering ---
        // Turns on the spot too. In reverse the steering flips, like a car,
        // so the back of the robot goes the way you press.
        let control = if r.grounded { 1.0 } else { AIR_CONTROL };
        let flip = if throttle < 0.0 { -1.0 } else { 1.0 };
        r.yaw += steer * flip * TURN_RATE * control * dt;
        let forward = Vec2::new(r.yaw.sin(), r.yaw.cos());

        let dir = forward * throttle;
        // outdoors, hills and paths change the top speed
        let terrain = if r.grounded { outdoor::speed_factor(cur, dir) } else { 1.0 };
        // a half-pressed trigger reverses slowly, so cap rather than scale
        let top = MAX_SPEED * boost * terrain * (1.0 - r.drag);
        let target = if throttle < 0.0 { dir.clamp_length_max(REVERSE) * top } else { dir * top };
        let dv = target - r.velocity;
        let step = ACCEL * control * dt;
        r.velocity += if dv.length() > step { dv.normalize() * step } else { dv };

        // Raised surfaces too tall to roll onto act like walls.
        let mut walls = obstacles.0.clone();
        walls.extend(ground.walls_above(r.y + STEP_UP));
        let next = resolve(cur + r.velocity * dt, RADIUS, &walls);

        // --- vertical ---
        let g = support_height(&ground, next, r.y);
        if jump && (r.grounded || r.air_time < COYOTE_TIME) && r.vy <= 0.0 {
            r.vy = JUMP_V;
            r.grounded = false;
            r.air_time = COYOTE_TIME;
        }
        if r.grounded {
            if g >= r.y - SNAP_DOWN {
                // rolling along the ground, up small steps and along ramps
                r.y = g;
            } else {
                // drove off a ledge
                r.grounded = false;
                r.vy = 0.0;
                r.air_time = 0.0;
            }
        }
        if !r.grounded {
            r.air_time += dt;
            r.vy -= GRAVITY * dt;
            r.y += r.vy * dt;
            if r.y <= g {
                let impact = -r.vy;
                r.y = g;
                if impact > 7.0 {
                    // hard landing: a little bounce
                    r.vy = impact * 0.3;
                    r.velocity *= 0.7;
                } else {
                    r.vy = 0.0;
                    r.grounded = true;
                    r.air_time = 0.0;
                }
                if impact > 1.5 {
                    r.squash = (impact / 14.0).min(0.35);
                    r.since_land = 0.0;
                    // knock the body around a bit
                    let right = Quat::from_rotation_y(r.yaw) * Vec3::X;
                    r.tilt = Quat::from_axis_angle(right, -(impact / 25.0).min(0.35)) * r.tilt;
                }
            }
        }

        // --- tilt ---
        // On the ground: follow the slope, and lean toward any side that hangs
        // over an edge, more the less of the robot is supported. In the air:
        // keep tipping the way it was leaning and pitch with the fall.
        let target_pivot;
        let target_tilt = if r.grounded {
            let n = ground_normal(&ground, next, r.y);
            let (axis, angle, pivot) = edge_tilt(&ground, next, r.y, r.yaw);
            r.edge_axis = axis;
            r.edge_angle = angle;
            target_pivot = pivot;
            Quat::from_axis_angle(axis, angle) * Quat::from_rotation_arc(Vec3::Y, n)
        } else {
            target_pivot = Vec3::ZERO;
            let right = Quat::from_rotation_y(r.yaw) * Vec3::X;
            let pitch = (-r.vy * 0.07).clamp(-0.3, 0.7);
            let tumble = if r.edge_angle > 0.0 {
                (r.edge_angle + r.air_time * 2.5).min(1.2)
            } else {
                0.0
            };
            Quat::from_axis_angle(r.edge_axis, tumble) * Quat::from_axis_angle(right, pitch)
        };
        let rate = if r.grounded { 9.0 } else { 4.0 };
        let k = (rate * dt).min(1.0);
        r.tilt = r.tilt.slerp(target_tilt, k);
        r.pivot = r.pivot.lerp(target_pivot, k);
        r.since_land += dt;

        // Rotate about the supporting edge rather than the centre, so the
        // supported wheels stay on the ground while the others dip.
        let lift = (r.pivot - r.tilt * r.pivot).y;
        tf.translation = Vec3::new(next.x, r.y + lift.max(0.0), next.y);
        tf.rotation = r.tilt * Quat::from_rotation_y(r.yaw);
    }
}

/// Height the robot rests on: the highest surface under its centre or near it
/// (so it tips off a ledge once about half of it hangs over, i.e. its
/// centre of mass is past the edge), ignoring anything
/// too tall to be standing on.
fn support_height(ground: &Ground, p: Vec2, y: f32) -> f32 {
    let limit = y + STEP_UP;
    let mut h = f32::MIN;
    let mut consider = |q: Vec2| {
        let g = ground.height_at_below(q, limit);
        h = h.max(g);
    };
    consider(p);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        consider(p + Vec2::from_angle(a) * RADIUS * 0.15);
    }
    h
}

/// How much of the robot's footprint hangs over a drop. Returns the axis to tip
/// about, the tip angle (bigger the more is unsupported, never past touching
/// the lower ground), and the pivot: the supporting edge, relative to the base.
fn edge_tilt(ground: &Ground, p: Vec2, y: f32, yaw: f32) -> (Vec3, f32, Vec3) {
    const HALF: Vec2 = Vec2::new(0.45, 0.4); // footprint half-size (local x, z)
    const N: i32 = 6;
    let rot = Quat::from_rotation_y(yaw);
    let base = outdoor::base_height(p);
    let mut unsupported = 0;
    let mut dir = Vec3::ZERO;
    let mut lowest = y;
    for ix in 0..N {
        for iz in 0..N {
            let local = Vec3::new(
                -HALF.x + 2.0 * HALF.x * ix as f32 / (N - 1) as f32,
                0.0,
                -HALF.y + 2.0 * HALF.y * iz as f32 / (N - 1) as f32,
            );
            let w = rot * local;
            let q = p + Vec2::new(w.x, w.z);
            // Measure the drop against the lie of the land, so that a hillside
            // (lower on one side, but still ground) doesn't count as an edge.
            let slope = outdoor::base_height(q) - base;
            let h = ground.height_at_below(q, y + STEP_UP + slope.max(0.0)) - slope;
            if h < y - SNAP_DOWN {
                unsupported += 1;
                dir += w;
                lowest = lowest.min(h);
            }
        }
    }
    let d = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
    if unsupported == 0 || d == Vec3::ZERO {
        return (Vec3::X, 0.0, Vec3::ZERO);
    }
    let f = unsupported as f32 / (N * N) as f32;
    // how far the footprint reaches along `d`
    let local_d = rot.inverse() * d;
    let extent = local_d.x.abs() * HALF.x + local_d.z.abs() * HALF.y;
    // the supporting edge sits roughly where the unsupported part begins
    let e = extent * (1.0 - 2.0 * f).max(0.0);
    let reach = (extent - e).max(0.05);
    let touch = (y - lowest).atan2(reach);
    let angle = (f * 1.2).min(touch).min(0.9);
    (Vec3::Y.cross(d).normalize(), angle, d * e)
}

/// Surface normal under the robot, ignoring cliffs (only slopes tilt it).
fn ground_normal(ground: &Ground, p: Vec2, y: f32) -> Vec3 {
    let d = 0.3;
    let sample = |q: Vec2| {
        let h = ground.height_at(q);
        if (h - y).abs() > 0.3 { y } else { h }
    };
    let hx = sample(p + Vec2::X * d) - sample(p - Vec2::X * d);
    let hz = sample(p + Vec2::Y * d) - sample(p - Vec2::Y * d);
    Vec3::new(-hx / (2.0 * d), 1.0, -hz / (2.0 * d)).normalize()
}

/// Keep a circle out of every obstacle box (walls and fences included).
pub fn resolve(mut p: Vec2, r: f32, boxes: &[(Vec2, Vec2)]) -> Vec2 {
    for _ in 0..2 {
        for (min, max) in boxes {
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
        // walls and the yard fence are obstacle boxes; this is only a backstop
        p.x = p.x.clamp(-HALF_W + r, YARD_MAX.x - r);
        p.y = p.y.clamp(YARD_MIN.y + r, YARD_MAX.y - r);
    }
    p
}

/// Two robots can't share a spot: push them apart when they bump.
fn bump_robots(obstacles: Res<Obstacles>, mut q: Query<(&Robot, &mut Transform)>) {
    let mut pairs = q.iter_combinations_mut();
    while let Some([(ra, mut ta), (rb, mut tb)]) = pairs.fetch_next() {
        if (ra.y - rb.y).abs() > 0.8 {
            continue; // one is jumping over, or up on a ledge above, the other
        }
        let a = Vec2::new(ta.translation.x, ta.translation.z);
        let b = Vec2::new(tb.translation.x, tb.translation.z);
        let d = b - a;
        let overlap = 2.0 * RADIUS - d.length();
        if overlap <= 0.0 {
            continue;
        }
        let n = if d.length() > 1e-4 { d.normalize() } else { Vec2::X };
        let a = resolve(a - n * overlap / 2.0, RADIUS, &obstacles.0);
        let b = resolve(b + n * overlap / 2.0, RADIUS, &obstacles.0);
        (ta.translation.x, ta.translation.z) = (a.x, a.y);
        (tb.translation.x, tb.translation.z) = (b.x, b.y);
    }
}

fn remove_leavers(mut commands: Commands, q: Query<Entity, With<Leaving>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

fn push_props(
    time: Res<Time>,
    obstacles: Res<Obstacles>,
    robots: Query<(&Robot, &Transform), Without<Pushable>>,
    mut props: Query<(&Pushable, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    for (robot, rtf) in &robots {
        if robot.y > 0.3 {
            continue; // flying over / standing above the props
        }
        let rp = Vec2::new(rtf.translation.x, rtf.translation.z);
        for (prop, mut tf) in &mut props {
            let pp = Vec2::new(tf.translation.x, tf.translation.z);
            let d = pp - rp;
            let min = RADIUS + prop.radius;
            if d.length() < min && d.length() > 1e-4 {
                let n = d.normalize();
                let target = rp + n * min;
                let new = resolve(target, prop.radius, &obstacles.0);
                tf.translation.x = new.x;
                tf.translation.z = new.y;
                // spin a little depending on how hard we hit it
                let side = n.perp_dot(robot.velocity);
                tf.rotate_y(side * dt * 1.5);
            }
        }
    }
}

fn animate_robot(
    time: Res<Time>,
    robots: Query<&Robot>,
    mut wheels: Query<(&mut Transform, &ChildOf), (With<Wheel>, Without<Chassis>)>,
    mut chassis: Query<(&mut Transform, &ChildOf), (With<Chassis>, Without<Wheel>)>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    // wheels spin with ground speed, backwards in reverse (and keep spinning freely in the air)
    for (mut w, parent) in &mut wheels {
        let Ok(robot) = robots.get(parent.parent()) else { continue };
        let rolling = robot.velocity.dot(Vec2::new(robot.yaw.sin(), robot.yaw.cos()));
        w.rotate_local_x(rolling * dt / (WHEEL_R * SCALE));
    }
    for (mut c, parent) in &mut chassis {
        let Ok(robot) = robots.get(parent.parent()) else { continue };
        let moving = (robot.velocity.length() / MAX_SPEED).min(1.0);
        // landing squash: a damped wobble
        let s = robot.squash * (-6.0 * robot.since_land).exp() * (22.0 * robot.since_land).cos();
        let bob = if robot.grounded {
            (t * 18.0).sin() * 0.012 * moving + (t * 2.0).sin() * 0.006
        } else {
            0.0
        };
        c.translation.y = bob;
        c.scale = Vec3::new(1.0 + s * 0.5, 1.0 - s, 1.0 + s * 0.5);
        // lean back slightly when driving
        c.rotation = Quat::from_rotation_x(-0.04 * moving);
    }
}

fn toggle_headlights(players: Query<&PlayerInput>, mut q: Query<(&Headlight, &mut Visibility)>) {
    for (light, mut v) in &mut q {
        if players.get(light.0).is_ok_and(|input| input.headlights) {
            *v = match *v {
                Visibility::Hidden => Visibility::Inherited,
                _ => Visibility::Hidden,
            };
        }
    }
}

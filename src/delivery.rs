//! Delivery Run 1: pick up a parcel in the storeroom and drop it off on the
//! loading-bay platform before the clock runs out.

use crate::build::Builder;
use crate::robot::{Chassis, InputLock, Robot, StartPos, SCALE};
use crate::room2::PLATFORM_H;
use crate::textures::Textures;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::PI;

/// Where the parcel waits (storeroom, by the side arch).
pub const PICKUP: Vec2 = Vec2::new(-6.0, -0.9);
/// Drop-off pad on the raised platform in the loading bay.
pub const DROPOFF: Vec2 = Vec2::new(20.9, -1.5);
/// The delivered parcel hops onto a shelf on the wall behind the pad.
const SHELF: Vec3 = Vec3::new(21.93, PLATFORM_H + 1.2, -1.5);
const PAD_R: f32 = 0.75;
/// How close (horizontally) the robot's centre must get to a pad.
const REACH: f32 = 0.8;
/// Seconds allowed for the run (`WAREHOUSE_TIME_LIMIT=n` overrides it, for testing).
pub const TIME_LIMIT: f32 = 35.0;

fn time_limit() -> f32 {
    static LIMIT: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        std::env::var("WAREHOUSE_TIME_LIMIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(TIME_LIMIT)
    })
}
/// Finish times for three and two stars.
const STARS: [f32; 2] = [12.0, 18.0];
const PARCEL: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Fetch,
    Carry,
    Delivered,
    OutOfTime,
}

#[derive(Resource)]
pub struct Run {
    pub phase: Phase,
    /// The clock starts when the robot first moves.
    pub started: bool,
    pub elapsed: f32,
    pub best: Option<f32>,
    /// Time since the phase last changed (for little animations).
    since_change: f32,
}

impl Default for Run {
    fn default() -> Self {
        Run {
            phase: Phase::Fetch,
            started: false,
            elapsed: 0.0,
            best: None,
            since_change: 0.0,
        }
    }
}

impl Run {
    fn set(&mut self, phase: Phase) {
        self.phase = phase;
        self.since_change = 0.0;
        info!("delivery phase: {:?} at {:.2}s", phase, self.elapsed);
    }
    pub fn stars(&self) -> usize {
        if self.elapsed <= STARS[0] {
            3
        } else if self.elapsed <= STARS[1] {
            2
        } else {
            1
        }
    }
}

#[derive(Component)]
struct Parcel;
#[derive(Component)]
struct Beacon;
#[derive(Component)]
struct PadRing {
    drop: bool,
}
#[derive(Component)]
struct ObjectiveText;
#[derive(Component)]
struct TimerText;
#[derive(Component)]
struct BestText;
#[derive(Component)]
struct EndCard;
#[derive(Component)]
struct EndTitle;
#[derive(Component)]
struct EndDetail;
#[derive(Component)]
struct EndStars;

#[derive(Resource)]
struct PadMats {
    drop_idle: Handle<StandardMaterial>,
    drop_done: Handle<StandardMaterial>,
}

pub struct DeliveryPlugin;

impl Plugin for DeliveryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Run>()
            .add_systems(Startup, (spawn_level, spawn_hud))
            .add_systems(
                Update,
                (restart, tick_clock, pick_up_and_drop, animate_markers, update_hud)
                    .chain()
                    .after(crate::robot::drive),
            );
    }
}

fn spawn_level(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    tex: Res<Textures>,
) {
    let mut b = Builder::new(&mut commands, &mut meshes, &mut materials, &tex);
    let t = b.tex.clone();
    let pad_base = b.mat(Color::srgb(0.20, 0.24, 0.27), 0.6, 0.3);
    let teal = b.glow(Color::srgb(0.25, 0.95, 0.85), 2.5);
    let orange = b.glow(Color::srgb(1.0, 0.55, 0.12), 2.5);
    let green = b.glow(Color::srgb(0.35, 1.0, 0.4), 3.0);
    let beacon = b.glow(Color::srgb(1.0, 0.85, 0.2), 4.0);

    for (p, h, ring, drop) in [(PICKUP, 0.0, &teal, false), (DROPOFF, PLATFORM_H, &orange, true)] {
        let g = b.group(None, Transform::from_xyz(p.x, h, p.y));
        let e = b.part(Some(g), Cylinder::new(PAD_R, 0.02), &pad_base, Transform::from_xyz(0.0, 0.01, 0.0));
        b.commands.entity(e).insert(NotShadowCaster);
        let e = b.part(
            Some(g),
            Torus::new(PAD_R - 0.09, PAD_R),
            ring,
            Transform::from_xyz(0.0, 0.025, 0.0).with_scale(Vec3::new(1.0, 0.25, 1.0)),
        );
        b.commands.entity(e).insert((NotShadowCaster, PadRing { drop }));
        // a chevron on the pad: an arrow for the pickup, a cross-hair dot for the drop
        let e = b.part(Some(g), Cylinder::new(0.16, 0.02), ring, Transform::from_xyz(0.0, 0.03, 0.0));
        b.commands.entity(e).insert(NotShadowCaster);
    }

    // wall shelf the delivered parcel ends up on
    let steel = b.textured(Color::srgb(0.80, 0.86, 0.90), &t.brushed, Vec2::ONE, 0.45, 0.6);
    b.cube(None, Vec3::new(0.74, 0.04, 0.9), SHELF - Vec3::new(0.0, 0.02, 0.0), &steel);
    for dz in [-0.38, 0.38] {
        b.cube(None, Vec3::new(0.6, 0.22, 0.03), SHELF + Vec3::new(0.07, -0.15, dz), &steel);
    }
    b.cube(None, Vec3::new(0.02, 0.1, 0.9), SHELF + Vec3::new(-0.36, 0.03, 0.0), &orange);

    // the parcel
    let brown = b.textured(Color::srgb(0.80, 0.56, 0.32), &t.cardboard, Vec2::ONE, 0.9, 0.0);
    let tape = b.mat(Color::srgb(0.95, 0.85, 0.55), 0.5, 0.0);
    let label = b.mat(Color::srgb(0.90, 0.15, 0.12), 0.6, 0.0);
    let paper = b.mat(Color::srgb(0.97, 0.96, 0.92), 0.8, 0.0);
    let g = b.group(None, parcel_on_pad(PICKUP, 0.0));
    b.commands.entity(g).insert(Parcel);
    let s = PARCEL;
    b.cube(Some(g), Vec3::splat(s), Vec3::new(0.0, s / 2.0, 0.0), &brown);
    b.cube(Some(g), Vec3::new(0.12, 0.01, s + 0.01), Vec3::new(0.0, s + 0.002, 0.0), &tape);
    b.cube(Some(g), Vec3::new(0.12, s * 0.45, 0.01), Vec3::new(0.0, s * 0.78, s / 2.0 + 0.002), &tape);
    b.cube(Some(g), Vec3::new(0.12, s * 0.45, 0.01), Vec3::new(0.0, s * 0.78, -s / 2.0 - 0.002), &tape);
    // address label and a red "fragile" sticker
    b.cube(Some(g), Vec3::new(0.01, 0.16, 0.24), Vec3::new(s / 2.0 + 0.003, s * 0.45, 0.0), &paper);
    b.cube(Some(g), Vec3::new(0.01, 0.1, 0.1), Vec3::new(-s / 2.0 - 0.003, s * 0.5, 0.08), &label);
    b.cube(Some(g), Vec3::new(0.16, 0.1, 0.01), Vec3::new(-0.1, s * 0.4, s / 2.0 + 0.004), &label);

    // floating marker over whatever to head for next
    let e = b.part(
        None,
        Cone {
            radius: 0.22,
            height: 0.45,
        },
        &beacon,
        Transform::from_rotation(Quat::from_rotation_x(PI)),
    );
    b.commands.entity(e).insert((Beacon, NotShadowCaster));

    commands.insert_resource(PadMats {
        drop_idle: orange,
        drop_done: green,
    });
}

fn parcel_on_pad(p: Vec2, h: f32) -> Transform {
    Transform::from_xyz(p.x, h + 0.03, p.y).with_rotation(Quat::from_rotation_y(0.5))
}

// ---------------------------------------------------------------- HUD

fn card() -> (Node, BackgroundColor) {
    (
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(18), px(12)),
            row_gap: px(4),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.72)),
    )
}

fn text(s: &str, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

const YELLOW: Color = Color::srgb(0.98, 0.80, 0.25);
const WHITE: Color = Color::srgb(0.95, 0.96, 0.98);
const DIM: Color = Color::srgba(0.85, 0.88, 0.92, 0.7);

fn spawn_hud(mut commands: Commands) {
    // objective, top left
    let (mut node, bg) = card();
    node.top = px(16);
    node.left = px(16);
    commands.spawn((node, bg)).with_children(|c| {
        c.spawn(text("DELIVERY RUN 1  -  FIRST PARCEL", 15.0, YELLOW));
        c.spawn((text("", 24.0, WHITE), ObjectiveText));
    });

    // clock, top right
    let (mut node, bg) = card();
    node.top = px(16);
    node.right = px(16);
    node.align_items = AlignItems::FlexEnd;
    commands.spawn((node, bg)).with_children(|c| {
        c.spawn(text("TIME LEFT", 15.0, YELLOW));
        c.spawn((text("", 34.0, WHITE), TimerText));
        c.spawn((text("", 15.0, DIM), BestText));
    });

    // end-of-run card, centred
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::top(px(110)),
                ..default()
            },
            Visibility::Hidden,
            EndCard,
        ))
        .with_children(|c| {
            let (mut node, bg) = card();
            node.position_type = PositionType::Relative;
            node.align_items = AlignItems::Center;
            node.padding = UiRect::axes(px(56), px(28));
            node.row_gap = px(10);
            c.spawn((node, bg)).with_children(|c| {
                c.spawn((text("", 52.0, WHITE), EndTitle));
                c.spawn((text("", 30.0, YELLOW), EndStars));
                c.spawn((text("", 22.0, WHITE), EndDetail));
                c.spawn(text("Press R to play again", 18.0, DIM));
            });
        });
}

fn fmt_time(s: f32) -> String {
    let s = s.max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

fn update_hud(
    run: Res<Run>,
    mut objective: Single<&mut Text, With<ObjectiveText>>,
    mut timer: Single<(&mut Text, &mut TextColor), (With<TimerText>, Without<ObjectiveText>)>,
    mut best: Single<&mut Text, (With<BestText>, Without<TimerText>, Without<ObjectiveText>)>,
    mut end: Single<&mut Visibility, With<EndCard>>,
    mut end_texts: Query<
        (&mut Text, &mut TextColor, Has<EndTitle>, Has<EndStars>, Has<EndDetail>),
        (Without<ObjectiveText>, Without<TimerText>, Without<BestText>),
    >,
) {
    objective.0 = match run.phase {
        Phase::Fetch => "Grab the parcel in the storeroom",
        Phase::Carry => "Take it up the ramp to the loading-bay platform",
        Phase::Delivered => "Delivered!",
        Phase::OutOfTime => "The parcel is late...",
    }
    .into();

    let left = time_limit() - run.elapsed;
    let (t, color) = &mut *timer;
    t.0 = fmt_time(left);
    color.0 = if run.phase == Phase::Delivered {
        Color::srgb(0.45, 1.0, 0.5)
    } else if left < 10.0 {
        Color::srgb(1.0, 0.35, 0.3)
    } else {
        WHITE
    };
    best.0 = match run.best {
        Some(b) => format!("Best run {:.1} s", b),
        None if !run.started => "Clock starts when you move".into(),
        None => format!("3 stars under {:.0} s", STARS[0]),
    };

    let done = matches!(run.phase, Phase::Delivered | Phase::OutOfTime);
    **end = if done { Visibility::Inherited } else { Visibility::Hidden };
    if !done {
        return;
    }
    let won = run.phase == Phase::Delivered;
    for (mut t, mut c, title, stars, detail) in &mut end_texts {
        if title {
            t.0 = if won { "Delivered!" } else { "Out of time!" }.into();
            c.0 = if won { Color::srgb(0.55, 1.0, 0.55) } else { Color::srgb(1.0, 0.45, 0.4) };
        } else if stars {
            let n = if won { run.stars() } else { 0 };
            t.0 = if won { format!("{n} of 3 stars") } else { "No stars this time".into() };
        } else if detail {
            t.0 = if won {
                let best = run.best.unwrap_or(run.elapsed);
                if (best - run.elapsed).abs() < 1e-3 {
                    format!("Time {:.1} s   -   new best!", run.elapsed)
                } else {
                    format!("Time {:.1} s   -   best {:.1} s", run.elapsed, best)
                }
            } else {
                "The robot needs to be quicker next time".into()
            };
        }
    }
}

// ---------------------------------------------------------------- gameplay

fn tick_clock(
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    robot: Single<&Robot>,
) {
    let dt = time.delta_secs().min(0.05);
    run.since_change += dt;
    if !matches!(run.phase, Phase::Fetch | Phase::Carry) {
        return;
    }
    if !run.started && robot.velocity.length() > 0.05 {
        run.started = true;
    }
    if run.started {
        run.elapsed += dt;
    }
    if run.elapsed >= time_limit() {
        run.elapsed = time_limit();
        run.set(Phase::OutOfTime);
        lock.0 = true;
    }
}

fn pick_up_and_drop(
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    robot: Single<(&Robot, &Transform), Without<Parcel>>,
    chassis: Single<Entity, With<Chassis>>,
    parcel: Single<(Entity, &mut Transform), With<Parcel>>,
    mut rings: Query<(&PadRing, &mut MeshMaterial3d<StandardMaterial>)>,
    mats: Res<PadMats>,
) {
    let (robot, rtf) = *robot;
    let p = Vec2::new(rtf.translation.x, rtf.translation.z);
    let (pe, mut ptf) = parcel.into_inner();
    match run.phase {
        Phase::Fetch if p.distance(PICKUP) < REACH && robot.y < 0.3 => {
            // hop onto the robot's back
            commands.entity(pe).insert(ChildOf(*chassis));
            *ptf = Transform::from_xyz(0.0, 0.69, -0.03)
                .with_rotation(Quat::from_rotation_y(0.12))
                .with_scale(Vec3::splat(1.0 / SCALE));
            run.set(Phase::Carry);
        }
        Phase::Carry if p.distance(DROPOFF) < REACH && robot.grounded && robot.y > PLATFORM_H - 0.1 => {
            commands.entity(pe).remove::<ChildOf>();
            *ptf = Transform::from_translation(SHELF).with_rotation(Quat::from_rotation_y(0.2));
            run.set(Phase::Delivered);
            let t = run.elapsed;
            run.best = Some(run.best.map_or(t, |b| b.min(t)));
            lock.0 = true;
            for (ring, mut m) in &mut rings {
                if ring.drop {
                    m.0 = mats.drop_done.clone();
                }
            }
        }
        _ => {}
    }
}

fn animate_markers(
    time: Res<Time>,
    run: Res<Run>,
    mut beacon: Single<(&mut Transform, &mut Visibility), With<Beacon>>,
    mut rings: Query<(&PadRing, &mut Transform), Without<Beacon>>,
    mut parcel: Single<&mut Transform, (With<Parcel>, Without<Beacon>, Without<PadRing>)>,
) {
    let t = time.elapsed_secs();
    let (target, h) = match run.phase {
        Phase::Fetch => (Some(PICKUP), PARCEL),
        Phase::Carry => (Some(DROPOFF), PLATFORM_H),
        _ => (None, 0.0),
    };
    let (btf, vis) = &mut *beacon;
    match target {
        Some(p) => {
            **vis = Visibility::Inherited;
            btf.translation = Vec3::new(p.x, h + 1.45 + (t * 3.0).sin() * 0.12, p.y);
            btf.rotation = Quat::from_rotation_y(t * 1.5) * Quat::from_rotation_x(PI);
        }
        None => **vis = Visibility::Hidden,
    }
    for (ring, mut tf) in &mut rings {
        let active = match run.phase {
            Phase::Fetch => !ring.drop,
            Phase::Carry => ring.drop,
            Phase::Delivered => ring.drop,
            Phase::OutOfTime => false,
        };
        let s = if active { 1.0 + 0.06 * (t * 4.0).sin() } else { 1.0 };
        tf.scale = Vec3::new(s, 0.25, s);
    }
    // the parcel gives a little bounce when it lands on the drop-off pad
    if run.phase == Phase::Delivered {
        let k = run.since_change;
        let hop = (k * 9.0).sin().abs() * 0.35 * (-k * 4.0).exp();
        parcel.translation.y = SHELF.y + hop;
    }
}

fn restart(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    start: Res<StartPos>,
    robot: Single<(&mut Robot, &mut Transform), Without<Parcel>>,
    parcel: Single<(Entity, &mut Transform), With<Parcel>>,
    mut rings: Query<(&PadRing, &mut MeshMaterial3d<StandardMaterial>)>,
    mats: Res<PadMats>,
) {
    if !keys.just_pressed(KeyCode::KeyR) {
        return;
    }
    let (mut r, mut rtf) = robot.into_inner();
    r.reset(&mut rtf, *start);
    let (pe, mut ptf) = parcel.into_inner();
    commands.entity(pe).remove::<ChildOf>();
    *ptf = parcel_on_pad(PICKUP, 0.0);
    for (ring, mut m) in &mut rings {
        if ring.drop {
            m.0 = mats.drop_idle.clone();
        }
    }
    let best = run.best;
    *run = Run { best, ..default() };
    lock.0 = false;
    info!("delivery run restarted");
}

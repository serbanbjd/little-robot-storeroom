//! Delivery runs: pick up a parcel and drop it off before the clock runs out.
//! Run 1 stays indoors (storeroom to the loading-bay platform); run 2 heads
//! out of the loading-bay door and up the path to the mailbox on the knoll.
//! There is also a free-roam mode with no clock at all.
//!
//! With two players the run is shared: one parcel, one clock. Either robot can
//! grab the parcel and either can deliver it, and bumping into the carrier
//! passes the parcel across, so the robots can run it as a relay.

use crate::build::{Builder, Ground, Obstacles};
use crate::players::Player;
use crate::outdoor::{self, CRATE_H, EXIT_X, KNOLL, PARCEL_CRATE};
use crate::robot::{Chassis, InputLock, Leaving, Robot, StartPos, RADIUS, SCALE};
use crate::room2::PLATFORM_H;
use crate::textures::Textures;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::PI;

const PAD_R: f32 = 0.75;
/// How close (horizontally) the robot's centre must get to a pad.
const REACH: f32 = 0.8;
const PARCEL: f32 = 0.5;

/// One delivery run.
pub struct Level {
    title: &'static str,
    /// Objective text while fetching and while carrying.
    fetch: &'static str,
    carry: &'static str,
    /// Where the robot starts and which way it faces (`None`: the usual spot).
    start: Option<(Vec2, f32)>,
    /// Pads: (x, z) and the height of the ground there.
    pickup: Vec2,
    pickup_h: f32,
    dropoff: Vec2,
    dropoff_h: f32,
    /// Where the delivered parcel ends up.
    rest: Vec3,
    /// Seconds allowed, and the finish times for three and two stars.
    limit: f32,
    stars: [f32; 2],
}

pub fn levels() -> &'static [Level; 2] {
    static LEVELS: std::sync::OnceLock<[Level; 2]> = std::sync::OnceLock::new();
    LEVELS.get_or_init(|| {
        let mailbox_pad = KNOLL + Vec2::new(0.0, 0.3);
        let ground = outdoor::terrain();
        [
            Level {
                title: "DELIVERY RUN 1  -  FIRST PARCEL",
                fetch: "Grab the parcel in the storeroom",
                carry: "Take it up the ramp to the loading-bay platform",
                start: None,
                pickup: Vec2::new(-6.0, -0.9),
                pickup_h: 0.0,
                dropoff: Vec2::new(20.9, -1.5),
                dropoff_h: PLATFORM_H,
                // a shelf on the wall behind the pad
                rest: SHELF,
                limit: 35.0,
                stars: [12.0, 18.0],
            },
            Level {
                title: "DELIVERY RUN 2  -  THE MAILBOX ON THE HILL",
                fetch: "Grab the parcel by the loading-bay door",
                carry: "Head outside and follow the path up to the mailbox",
                start: Some((Vec2::new(16.0, 2.6), std::f32::consts::FRAC_PI_2)),
                pickup: Vec2::new(19.6, 2.6),
                pickup_h: 0.0,
                dropoff: mailbox_pad,
                dropoff_h: ground.height(mailbox_pad),
                rest: Vec3::new(PARCEL_CRATE.x, ground.height(PARCEL_CRATE) + CRATE_H, PARCEL_CRATE.y),
                limit: 50.0,
                stars: [16.0, 24.0],
            },
        ]
    })
}
/// The delivered parcel of run 1 hops onto a shelf on the wall behind the pad.
const SHELF: Vec3 = Vec3::new(21.93, PLATFORM_H + 1.2, -1.5);

/// `WAREHOUSE_TIME_LIMIT=n` overrides every run's time limit, for testing.
fn time_limit(level: &Level) -> f32 {
    time_limit_override().unwrap_or(level.limit)
}

/// `WAREHOUSE_TIME_LIMIT=n`, if set.
pub fn time_limit_override() -> Option<f32> {
    static LIMIT: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| std::env::var("WAREHOUSE_TIME_LIMIT").ok().and_then(|v| v.parse().ok()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Fetch,
    Carry,
    Delivered,
    OutOfTime,
    /// No run in progress: just driving around.
    Roam,
    /// The Rush Hour Depot shift (see `depot.rs`) is on instead of a run.
    Depot,
}

#[derive(Resource)]
pub struct Run {
    /// Index into `levels()`.
    pub level: usize,
    pub phase: Phase,
    /// The clock starts when the robot first moves.
    pub started: bool,
    pub elapsed: f32,
    /// Best time for each run.
    pub best: [Option<f32>; 2],
    /// Time since the phase last changed (for little animations).
    since_change: f32,
    /// The robot with the parcel on its back. `None` while carrying means the
    /// parcel is lying on the ground (its carrier left the game).
    pub carrier: Option<Entity>,
    /// A short pause after a pass, so the parcel doesn't ping-pong.
    pass_cooldown: f32,
    /// Goes up by one each time a depot shift is (re)started.
    pub depot_starts: u32,
}

impl Default for Run {
    fn default() -> Self {
        Run {
            level: 0,
            phase: Phase::Fetch,
            started: false,
            elapsed: 0.0,
            best: [None; 2],
            since_change: 0.0,
            carrier: None,
            pass_cooldown: 0.0,
            depot_starts: 0,
        }
    }
}

impl Run {
    fn set(&mut self, phase: Phase) {
        self.phase = phase;
        self.since_change = 0.0;
        info!("delivery phase: {:?} at {:.2}s", phase, self.elapsed);
    }
    fn lvl(&self) -> &'static Level {
        &levels()[self.level]
    }
    pub fn stars(&self) -> usize {
        let stars = self.lvl().stars;
        if self.elapsed <= stars[0] {
            3
        } else if self.elapsed <= stars[1] {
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
/// A pad's root (moved to wherever the current run needs it).
#[derive(Component)]
struct Pad {
    drop: bool,
}
/// The two cards along the top that belong to the delivery runs.
#[derive(Component)]
struct RunCard;
#[derive(Component)]
struct TitleText;
#[derive(Component)]
struct ClockLabel;
#[derive(Component)]
struct EndHint;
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
                (switch_run, tick_clock, pick_up_and_drop, animate_markers, update_hud)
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

    let first = &levels()[0];
    for (p, h, ring, drop) in [
        (first.pickup, first.pickup_h, &teal, false),
        (first.dropoff, first.dropoff_h, &orange, true),
    ] {
        let g = b.group(None, Transform::from_xyz(p.x, h, p.y));
        b.commands.entity(g).insert(Pad { drop });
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
    let g = b.group(None, parcel_on_pad(first.pickup, first.pickup_h));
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

pub fn card() -> (Node, BackgroundColor) {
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

pub fn text(s: &str, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

pub const YELLOW: Color = Color::srgb(0.98, 0.80, 0.25);
pub const WHITE: Color = Color::srgb(0.95, 0.96, 0.98);
pub const DIM: Color = Color::srgba(0.85, 0.88, 0.92, 0.7);

fn spawn_hud(mut commands: Commands) {
    // objective, top left
    let (mut node, bg) = card();
    node.top = px(16);
    node.left = px(16);
    commands.spawn((node, bg, RunCard)).with_children(|c| {
        c.spawn((text("", 15.0, YELLOW), TitleText));
        c.spawn((text("", 24.0, WHITE), ObjectiveText));
    });

    // clock, top right
    let (mut node, bg) = card();
    node.top = px(16);
    node.right = px(16);
    node.align_items = AlignItems::FlexEnd;
    commands.spawn((node, bg, RunCard)).with_children(|c| {
        c.spawn((text("TIME LEFT", 15.0, YELLOW), ClockLabel));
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
                c.spawn((text("", 18.0, DIM), EndHint));
            });
        });
}

pub fn fmt_time(s: f32) -> String {
    let s = s.max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

fn update_hud(
    run: Res<Run>,
    mut texts: Query<(
        &mut Text,
        &mut TextColor,
        AnyOf<(&TitleText, &ObjectiveText, &ClockLabel, &TimerText, &BestText, &EndTitle, &EndStars, &EndDetail, &EndHint)>,
    )>,
    mut end: Single<&mut Visibility, With<EndCard>>,
    mut cards: Query<&mut Visibility, (With<RunCard>, Without<EndCard>)>,
) {
    // the depot shift brings its own HUD
    let shown = if run.phase == Phase::Depot { Visibility::Hidden } else { Visibility::Inherited };
    for mut vis in &mut cards {
        if *vis != shown {
            *vis = shown;
        }
    }
    let level = run.lvl();
    let roam = run.phase == Phase::Roam;
    let won = run.phase == Phase::Delivered;
    let done = matches!(run.phase, Phase::Delivered | Phase::OutOfTime);
    **end = if done { Visibility::Inherited } else { Visibility::Hidden };
    let left = time_limit(level) - run.elapsed;
    let best = run.best[run.level];
    let last = run.level + 1 == levels().len();

    for (mut t, mut color, kind) in &mut texts {
        let (title, objective, clock_label, timer, best_text, end_title, end_stars, end_detail, end_hint) = kind;
        let s: String = if title.is_some() {
            if roam { "FREE ROAM" } else { level.title }.into()
        } else if objective.is_some() {
            match run.phase {
                Phase::Fetch => level.fetch,
                Phase::Carry if run.carrier.is_none() => "The parcel is on the ground: grab it!",
                Phase::Carry => level.carry,
                Phase::Delivered => "Delivered!",
                Phase::OutOfTime => "The parcel is late...",
                Phase::Roam | Phase::Depot => "No clock. Go wherever you like",
            }
            .into()
        } else if clock_label.is_some() {
            if roam { "NO CLOCK" } else { "TIME LEFT" }.into()
        } else if timer.is_some() {
            color.0 = if won {
                Color::srgb(0.45, 1.0, 0.5)
            } else if left < 10.0 && !roam {
                Color::srgb(1.0, 0.35, 0.3)
            } else {
                WHITE
            };
            if roam { "-:--".into() } else { fmt_time(left) }
        } else if best_text.is_some() {
            match best {
                _ if roam => "1 or 2 starts a delivery run".into(),
                Some(b) => format!("Best run {:.1} s", b),
                None if !run.started => "Clock starts when you move".into(),
                None => format!("3 stars under {:.0} s", level.stars[0]),
            }
        } else if end_title.is_some() {
            color.0 = if won { Color::srgb(0.55, 1.0, 0.55) } else { Color::srgb(1.0, 0.45, 0.4) };
            if won { "Delivered!" } else { "Out of time!" }.into()
        } else if end_stars.is_some() {
            if won { format!("{} of 3 stars", run.stars()) } else { "No stars this time".into() }
        } else if end_detail.is_some() {
            if won {
                let best = best.unwrap_or(run.elapsed);
                if (best - run.elapsed).abs() < 1e-3 {
                    format!("Time {:.1} s   -   new best!", run.elapsed)
                } else {
                    format!("Time {:.1} s   -   best {:.1} s", run.elapsed, best)
                }
            } else {
                "The robot needs to be quicker next time".into()
            }
        } else if end_hint.is_some() {
            match (won, last) {
                (true, false) => "N: next run   -   R: play again   -   3: free roam",
                (true, true) => "N: roam freely   -   R: play again",
                _ => "R: try again   -   3: free roam",
            }
            .into()
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
    }
}

// ---------------------------------------------------------------- gameplay

fn tick_clock(
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    robots: Query<&Robot>,
) {
    let dt = time.delta_secs().min(0.05);
    run.since_change += dt;
    if !matches!(run.phase, Phase::Fetch | Phase::Carry) {
        return;
    }
    if !run.started && robots.iter().any(|r| r.velocity.length() > 0.05) {
        run.started = true;
    }
    if run.started {
        run.elapsed += dt;
    }
    let limit = time_limit(run.lvl());
    if run.elapsed >= limit {
        run.elapsed = limit;
        run.set(Phase::OutOfTime);
        lock.0 = true;
    }
}

/// How close two robots' centres must be to hand the parcel over.
const PASS_REACH: f32 = 2.0 * RADIUS + 0.12;

fn pick_up_and_drop(
    time: Res<Time>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    ground: Res<Ground>,
    robots: Query<(Entity, &Player, &Robot, &Transform, Has<Leaving>), Without<Parcel>>,
    chassis: Query<(Entity, &ChildOf), With<Chassis>>,
    parcel: Single<(Entity, &mut Transform), With<Parcel>>,
    mut rings: Query<(&PadRing, &mut MeshMaterial3d<StandardMaterial>)>,
    mats: Res<PadMats>,
) {
    let (pe, mut ptf) = parcel.into_inner();
    let level = run.lvl();
    run.pass_cooldown -= time.delta_secs().min(0.05);
    let flat = |tf: &Transform| Vec2::new(tf.translation.x, tf.translation.z);
    // the parcel hops onto a robot's back
    let load = |commands: &mut Commands, ptf: &mut Transform, robot: Entity| {
        let Some((body, _)) = chassis.iter().find(|(_, parent)| parent.parent() == robot) else { return false };
        commands.entity(pe).insert(ChildOf(body));
        *ptf = Transform::from_xyz(0.0, 0.69, -0.03)
            .with_rotation(Quat::from_rotation_y(0.12))
            .with_scale(Vec3::splat(1.0 / SCALE));
        true
    };

    if run.phase == Phase::Carry {
        // a carrier who leaves the game sets the parcel down where they stood
        if let Some(carrier) = run.carrier {
            match robots.get(carrier) {
                Ok((.., false)) => {}
                gone => {
                    let at = gone.map(|(_, _, r, tf, _)| (flat(tf), r.y)).unwrap_or((level.pickup, level.pickup_h));
                    let h = ground.height_at_below(at.0, at.1 + 0.2);
                    commands.entity(pe).remove::<ChildOf>();
                    *ptf = parcel_on_pad(at.0, h);
                    run.carrier = None;
                    info!("parcel set down at ({:.1}, {:.1})", at.0.x, at.0.y);
                }
            }
        }
    }

    match (run.phase, run.carrier) {
        // waiting on its pad, or lying where a leaving player set it down
        (Phase::Fetch, _) | (Phase::Carry, None) => {
            let at = Vec2::new(ptf.translation.x, ptf.translation.z);
            let h = ptf.translation.y - 0.03;
            let taker = robots
                .iter()
                .find(|(_, _, r, tf, leaving)| !leaving && flat(tf).distance(at) < REACH && (r.y - h).abs() < 0.3);
            if let Some((e, player, ..)) = taker {
                if load(&mut commands, &mut ptf, e) {
                    run.carrier = Some(e);
                    if run.phase == Phase::Fetch {
                        run.set(Phase::Carry);
                    }
                    info!("player {} has the parcel", player.id + 1);
                }
            }
        }
        (Phase::Carry, Some(carrier)) => {
            let Ok((_, _, robot, rtf, _)) = robots.get(carrier) else { return };
            let p = flat(rtf);
            if p.distance(level.dropoff) < REACH && robot.grounded && (robot.y - level.dropoff_h).abs() < 0.3 {
                commands.entity(pe).remove::<ChildOf>();
                *ptf = Transform::from_translation(level.rest).with_rotation(Quat::from_rotation_y(0.2));
                run.carrier = None;
                run.set(Phase::Delivered);
                let t = run.elapsed;
                let i = run.level;
                run.best[i] = Some(run.best[i].map_or(t, |b| b.min(t)));
                lock.0 = true;
                for (ring, mut m) in &mut rings {
                    if ring.drop {
                        m.0 = mats.drop_done.clone();
                    }
                }
            } else if run.pass_cooldown <= 0.0 {
                // bump into a team-mate to hand the parcel over
                let mate = robots.iter().find(|(e, _, r, tf, leaving)| {
                    *e != carrier && !leaving && flat(tf).distance(p) < PASS_REACH && (r.y - robot.y).abs() < 0.8
                });
                if let Some((e, player, ..)) = mate {
                    if load(&mut commands, &mut ptf, e) {
                        run.carrier = Some(e);
                        run.pass_cooldown = 1.2;
                        info!("parcel passed to player {} at {:.2}s", player.id + 1, run.elapsed);
                    }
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
    let level = run.lvl();
    let (target, h) = match run.phase {
        Phase::Fetch => (Some(level.pickup), level.pickup_h + PARCEL),
        // set down on the ground: point at the parcel itself
        Phase::Carry if run.carrier.is_none() => {
            (Some(Vec2::new(parcel.translation.x, parcel.translation.z)), parcel.translation.y + PARCEL)
        }
        Phase::Carry => (Some(level.dropoff), level.dropoff_h),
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
            Phase::OutOfTime | Phase::Roam | Phase::Depot => false,
        };
        let s = if active { 1.0 + 0.06 * (t * 4.0).sin() } else { 1.0 };
        tf.scale = Vec3::new(s, 0.25, s);
    }
    // the parcel gives a little bounce when it lands on the drop-off pad
    if run.phase == Phase::Delivered {
        let k = run.since_change;
        let hop = (k * 9.0).sin().abs() * 0.35 * (-k * 4.0).exp();
        parcel.translation.y = level.rest.y + hop;
    }
}

/// R restarts the current run, N moves on after a delivery, 1 and 2 pick a
/// run, 3 switches to free roam and 4 starts a Rush Hour Depot shift, which is
/// also where the game opens. `WAREHOUSE_RUN=2` (or 1, 3) starts there instead.
fn switch_run(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut lock: ResMut<InputLock>,
    start: Res<StartPos>,
    obstacles: Res<Obstacles>,
    mut robots: Query<(&Player, &mut Robot, &mut Transform), (Without<Parcel>, Without<Pad>)>,
    parcel: Single<(Entity, &mut Transform, &mut Visibility), (With<Parcel>, Without<Pad>)>,
    mut pads: Query<(&Pad, &mut Transform, &mut Visibility), Without<Parcel>>,
    mut rings: Query<(&PadRing, &mut MeshMaterial3d<StandardMaterial>)>,
    mats: Res<PadMats>,
    mut frames: Local<u32>,
) {
    let count = levels().len();
    let mut choice = None;
    // (on the third frame, so a `WAREHOUSE_PLAYERS=2` robot is there to line up too)
    *frames += 1;
    if *frames == 3 {
        // the game opens on the depot shift
        choice = Some(match std::env::var("WAREHOUSE_RUN").ok().and_then(|v| v.parse::<usize>().ok()) {
            Some(n) => n.max(1) - 1,
            None => count + 1,
        });
    }
    if keys.just_pressed(KeyCode::KeyR) {
        choice = Some(match run.phase {
            Phase::Roam => count,
            Phase::Depot => count + 1,
            _ => run.level,
        });
    } else if keys.just_pressed(KeyCode::KeyN) && run.phase == Phase::Delivered {
        choice = Some(run.level + 1);
    } else if keys.just_pressed(KeyCode::Digit1) {
        choice = Some(0);
    } else if keys.just_pressed(KeyCode::Digit2) {
        choice = Some(1);
    } else if keys.just_pressed(KeyCode::Digit3) {
        choice = Some(count);
    } else if keys.just_pressed(KeyCode::Digit4) {
        choice = Some(count + 1);
    }
    let Some(choice) = choice else { return };

    let (pe, mut ptf, mut pvis) = parcel.into_inner();
    commands.entity(pe).remove::<ChildOf>();
    lock.0 = false;
    for (ring, mut m) in &mut rings {
        if ring.drop {
            m.0 = mats.drop_idle.clone();
        }
    }
    let best = run.best;
    let depot_starts = run.depot_starts;

    if choice > count {
        // Rush Hour Depot: everyone lines up in the storeroom, the parcel and
        // its pads are put away, and `depot.rs` takes it from there.
        for (player, mut r, mut rtf) in &mut robots {
            r.reset(&mut rtf, start.for_player(player.id, &obstacles));
        }
        *pvis = Visibility::Hidden;
        for (_, _, mut vis) in &mut pads {
            *vis = Visibility::Hidden;
        }
        *run = Run { level: run.level, phase: Phase::Depot, best, depot_starts: depot_starts + 1, ..default() };
        info!("depot shift started");
        return;
    }
    if choice >= count {
        // Free roam: stay where you are, unless asked to restart, which
        // puts the robot just outside the loading-bay door.
        if run.phase == Phase::Roam && keys.just_pressed(KeyCode::KeyR) {
            let yaw = std::f32::consts::FRAC_PI_2;
            let door = StartPos { pos: Vec2::new(EXIT_X + 2.0, 2.6), yaw };
            for (player, mut r, mut rtf) in &mut robots {
                r.reset(&mut rtf, door.for_player(player.id, &obstacles));
            }
        }
        // a parcel that was delivered stays put; one still on the robot's back goes away
        if run.phase != Phase::Delivered {
            *pvis = Visibility::Hidden;
        }
        for (_, _, mut vis) in &mut pads {
            *vis = Visibility::Hidden;
        }
        *run = Run { level: run.level, phase: Phase::Roam, best, depot_starts, ..default() };
        info!("free roam");
        return;
    }

    let level = &levels()[choice];
    // `WAREHOUSE_START` (kept in `StartPos`) wins when set, so tests can start anywhere.
    let begin = match level.start {
        Some((pos, yaw)) if std::env::var("WAREHOUSE_START").is_err() => StartPos { pos, yaw },
        _ => *start,
    };
    for (player, mut r, mut rtf) in &mut robots {
        r.reset(&mut rtf, begin.for_player(player.id, &obstacles));
    }
    *ptf = parcel_on_pad(level.pickup, level.pickup_h);
    *pvis = Visibility::Inherited;
    for (pad, mut tf, mut vis) in &mut pads {
        let (p, h) = if pad.drop { (level.dropoff, level.dropoff_h) } else { (level.pickup, level.pickup_h) };
        tf.translation = Vec3::new(p.x, h, p.y);
        *vis = Visibility::Inherited;
    }
    *run = Run { level: choice, best, depot_starts, ..default() };
    info!("delivery run {} started", choice + 1);
}

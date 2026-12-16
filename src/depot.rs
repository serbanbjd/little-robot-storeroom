//! Rush Hour Depot: a co-op shift for one to four robots.
//!
//! Orders come in at the depot mailbox just outside the loading-bay door and
//! show up as tickets along the top of the screen. Most orders are for a
//! product made of two parts:
//!
//! 1. fetch the parts from the dispensers in the storeroom,
//! 2. drop them at the workbench in the loading bay, which puts them together,
//! 3. carry the finished product out to the mailbox.
//!
//! Now and then a heavy crate is left in the yard and has to be brought into
//! the loading bay. One robot can only drag it slowly; with a second robot
//! close by the two lift it and carry it at full speed.
//!
//! Everything is picked up and put down by driving onto a pad, so there is no
//! extra button to learn. Every order has its own patience bar, the shift has
//! one clock, and orders come faster as the day goes on.

use crate::build::{Builder, Ground};
use crate::delivery::{self, card, fmt_time, text, Phase, Run, DIM, WHITE, YELLOW};
use crate::outdoor;
use crate::players::{Player, Seats};
use crate::robot::{Chassis, InputLock, Leaving, Robot, SCALE};
use bevy::light::NotShadowCaster;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

// ---------------------------------------------------------------- what there is

/// Something a robot can carry on its back: a part, or a finished product.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    Gear,
    Battery,
    Bulb,
    Lamp,
    Fan,
    Projector,
}
use Item::*;

const PRODUCTS: [Item; 3] = [Lamp, Fan, Projector];

impl Item {
    fn index(self) -> usize {
        self as usize
    }
    fn name(self) -> &'static str {
        match self {
            Gear => "gear",
            Battery => "battery",
            Bulb => "bulb",
            Lamp => "LAMP",
            Fan => "FAN",
            Projector => "PROJECTOR",
        }
    }
    /// The two parts a product is made of (`None` for a part).
    fn recipe(self) -> Option<[Item; 2]> {
        match self {
            Lamp => Some([Bulb, Battery]),
            Fan => Some([Gear, Battery]),
            Projector => Some([Gear, Bulb]),
            _ => None,
        }
    }
    /// The colour a part goes by, on its dispenser and on the tickets.
    fn color(self) -> Color {
        match self {
            Gear => Color::srgb(0.45, 0.72, 1.0),
            Battery => Color::srgb(0.40, 0.90, 0.45),
            Bulb => Color::srgb(1.0, 0.84, 0.25),
            _ => WHITE,
        }
    }
}

const HEAVY: Color = Color::srgb(0.80, 0.55, 1.0);

/// Part dispensers in the storeroom.
const DISPENSERS: [(Item, Vec2); 3] = [
    (Gear, Vec2::new(-6.2, 0.8)),
    (Battery, Vec2::new(-2.0, -3.3)),
    (Bulb, Vec2::new(5.1, 3.3)),
];
/// The workbench against the loading bay's back wall, and the pad in front.
const BENCH: Vec2 = Vec2::new(10.4, -4.35);
const BENCH_PAD: Vec2 = Vec2::new(10.4, -2.9);
const BENCH_TOP: f32 = 0.9;
/// The depot mailbox outside the door, and the pad products are dropped on.
const MAILBOX: Vec2 = Vec2::new(27.6, 0.7);
const OUTBOX_PAD: Vec2 = Vec2::new(27.6, 2.6);
/// Where heavy crates are left in the yard, and where they have to go.
const CRATE_DROP: Vec2 = Vec2::new(31.0, 4.6);
const BAY: Vec2 = Vec2::new(15.6, 4.0);
const BAY_HALF: Vec2 = Vec2::new(1.3, 1.0);

const PAD_R: f32 = 0.75;
/// How close (horizontally) a robot's centre must get to a pad.
const REACH: f32 = 0.8;
/// How long the bench takes to put a product together.
const BUILD_TIME: f32 = 1.2;
/// How close a second robot must be to share a heavy crate.
const HELP_REACH: f32 = 2.6;
/// How much dragging a heavy crate alone slows a robot.
const SOLO_DRAG: f32 = 0.68;

/// Seconds in a shift.
const SHIFT: f32 = 180.0;
/// No new orders this close to the end.
const LAST_ORDERS: f32 = 15.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    Make(Item),
    Haul,
}

struct Order {
    id: u32,
    job: Job,
    age: f32,
    patience: f32,
}

#[derive(Resource, Default)]
pub struct Shift {
    /// `Run::depot_starts` when this shift began.
    seen_start: u32,
    /// The depot is the mode being played.
    active: bool,
    over: bool,
    /// The clock starts when a robot first moves.
    started: bool,
    elapsed: f32,
    players: usize,
    next_order: f32,
    spawned: u32,
    orders: Vec<Order>,
    shipped: u32,
    missed: u32,
    score: u32,
    best: Option<u32>,
    rng: u32,
    /// Parts lying on the bench, the product being put together and how far
    /// along it is, and finished products waiting to be collected.
    bench_parts: Vec<Item>,
    building: Option<(Item, f32)>,
    ready: Vec<Item>,
    bench_dirty: bool,
    /// What each robot has on its back: the item and its model.
    cargo: HashMap<Entity, (Item, Entity)>,
    notice: String,
    notice_age: f32,
    /// Time since the last order arrived (the mailbox flag pops up).
    since_order: f32,
}

impl Shift {
    fn length(&self) -> f32 {
        delivery::time_limit_override().unwrap_or(SHIFT)
    }
    fn rand(&mut self) -> f32 {
        // xorshift: the same shift plays out the same way every time
        let mut x = self.rng.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    fn say(&mut self, s: impl Into<String>) {
        let s = s.into();
        if self.notice != s {
            info!("depot: {s}");
        }
        self.notice = s;
        self.notice_age = 0.0;
    }
    /// More players get more orders at once, and less time for each.
    fn max_open(&self) -> usize {
        (2 + self.players).min(4)
    }
    fn patience(&self, job: Job) -> f32 {
        let base = if job == Job::Haul { 75.0 } else { 60.0 };
        base * [1.4, 1.0, 0.9, 0.8][self.players.clamp(1, 4) - 1]
    }
    fn order_gap(&self) -> f32 {
        if let Some(gap) = std::env::var("WAREHOUSE_ORDER_EVERY").ok().and_then(|v| v.parse().ok()) {
            return gap;
        }
        let day = (self.elapsed / self.length()).clamp(0.0, 1.0);
        (13.0 - 6.0 * day) * [1.35, 1.0, 0.8, 0.68][self.players.clamp(1, 4) - 1]
    }
    /// Score needed for three and for two stars.
    fn star_scores(&self) -> [u32; 2] {
        [[700, 400], [1100, 650], [1500, 900], [1800, 1100]][self.players.clamp(1, 4) - 1]
    }
    pub fn stars(&self) -> usize {
        let [three, two] = self.star_scores();
        if self.score >= three {
            3
        } else if self.score >= two {
            2
        } else if self.shipped > 0 {
            1
        } else {
            0
        }
    }
    /// What the next order is for. `WAREHOUSE_ORDERS="lamp,heavy,fan"` sets
    /// the first few, for testing.
    fn pick_job(&mut self) -> Job {
        static SCRIPT: std::sync::OnceLock<Vec<Job>> = std::sync::OnceLock::new();
        let script = SCRIPT.get_or_init(|| {
            let list = std::env::var("WAREHOUSE_ORDERS").unwrap_or_default();
            list.split(',')
                .filter_map(|w| match w.trim().to_ascii_lowercase().as_str() {
                    "lamp" => Some(Job::Make(Lamp)),
                    "fan" => Some(Job::Make(Fan)),
                    "projector" => Some(Job::Make(Projector)),
                    "heavy" => Some(Job::Haul),
                    _ => None,
                })
                .collect()
        });
        if let Some(job) = script.get(self.spawned as usize) {
            return *job;
        }
        // the day starts gently: two plain orders, and no heavy crates yet
        let hauling = self.orders.iter().any(|o| o.job == Job::Haul);
        let (dice, which) = (self.rand(), self.rand());
        match self.spawned {
            0 => Job::Make(Lamp),
            1 => Job::Make(Fan),
            _ if self.elapsed > 25.0 && !hauling && dice < 0.28 => Job::Haul,
            _ => Job::Make(PRODUCTS[((which * 3.0) as usize).min(2)]),
        }
    }
    /// The order at `i` is done: score it and take its ticket down.
    fn complete(&mut self, i: usize) -> u32 {
        let o = self.orders.remove(i);
        let left = (1.0 - o.age / o.patience).clamp(0.0, 1.0);
        let points = if o.job == Job::Haul { 150 } else { 100 } + (50.0 * left).round() as u32;
        self.shipped += 1;
        self.score += points;
        points
    }
    /// How many more of `part` the bench could use for the orders that are open.
    fn wanted(&self, part: Item) -> i32 {
        let mut need = 0;
        for product in PRODUCTS {
            let ordered = self.orders.iter().filter(|o| o.job == Job::Make(product)).count() as i32;
            let made = self.ready.iter().filter(|p| **p == product).count() as i32
                + self.cargo.values().filter(|(i, _)| *i == product).count() as i32
                + self.building.is_some_and(|(p, _)| p == product) as i32;
            let short = (ordered - made).max(0);
            need += short * product.recipe().unwrap().iter().filter(|p| **p == part).count() as i32;
        }
        need - self.bench_parts.iter().filter(|p| **p == part).count() as i32
    }
    /// If the bench is free and holds every part of something on order, start on it.
    fn start_building(&mut self) {
        if self.building.is_some() {
            return;
        }
        let jobs: Vec<Item> = self
            .orders
            .iter()
            .filter_map(|o| match o.job {
                Job::Make(p) => Some(p),
                Job::Haul => None,
            })
            .collect();
        for product in jobs {
            let [a, b] = product.recipe().unwrap();
            let (Some(ia), Some(ib)) =
                (self.bench_parts.iter().position(|p| *p == a), self.bench_parts.iter().position(|p| *p == b))
            else {
                continue;
            };
            self.bench_parts.remove(ia.max(ib));
            self.bench_parts.remove(ia.min(ib));
            self.building = Some((product, 0.0));
            self.bench_dirty = true;
            return;
        }
    }
}

// ---------------------------------------------------------------- models

type ModelParts = Vec<(Handle<Mesh>, Handle<StandardMaterial>, Transform)>;

/// Meshes for every item (indexed by `Item::index`) and for the heavy crate,
/// made once so that items can be spawned from any system.
#[derive(Resource)]
struct Models {
    items: Vec<ModelParts>,
    heavy: ModelParts,
}

fn spawn_model(commands: &mut Commands, parts: &ModelParts, parent: Option<Entity>, tf: Transform) -> Entity {
    let mut root = commands.spawn((tf, Visibility::default()));
    if let Some(p) = parent {
        root.insert(ChildOf(p));
    }
    let root = root.id();
    for (mesh, mat, t) in parts {
        commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), *t, ChildOf(root)));
    }
    root
}

fn make_models(b: &mut Builder) -> Models {
    let t = b.tex.clone();
    let blue = b.mat(Color::srgb(0.36, 0.60, 0.92), 0.4, 0.5);
    let green = b.mat(Color::srgb(0.25, 0.72, 0.34), 0.5, 0.1);
    let steel = b.textured(Color::srgb(0.80, 0.86, 0.90), &t.brushed, Vec2::ONE, 0.45, 0.6);
    let dark = b.mat(Color::srgb(0.08, 0.08, 0.10), 0.5, 0.2);
    let glass = b.glow(Color::srgb(1.0, 0.86, 0.35), 3.0);
    let wood = b.textured(Color::srgb(0.80, 0.58, 0.36), &t.wood, Vec2::ONE, 0.9, 0.0);
    let band = b.glow(HEAVY, 1.2);

    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let mut items: Vec<Vec<(Mesh, Handle<StandardMaterial>, Transform)>> = Vec::new();

    // gear: a toothed wheel standing on edge
    let mut gear = vec![
        (Cylinder::new(0.2, 0.12).into(), blue.clone(), Transform::from_xyz(0.0, 0.28, 0.0).with_rotation(upright)),
        (Cylinder::new(0.07, 0.14).into(), dark.clone(), Transform::from_xyz(0.0, 0.28, 0.0).with_rotation(upright)),
    ];
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0;
        gear.push((
            Cuboid::new(0.1, 0.1, 0.12).into(),
            blue.clone(),
            Transform::from_xyz(a.cos() * 0.22, 0.28 + a.sin() * 0.22, 0.0).with_rotation(Quat::from_rotation_z(a)),
        ));
    }
    items.push(gear);
    // battery
    items.push(vec![
        (Cylinder::new(0.15, 0.4).into(), green.clone(), Transform::from_xyz(0.0, 0.2, 0.0)),
        (Cylinder::new(0.155, 0.1).into(), dark.clone(), Transform::from_xyz(0.0, 0.06, 0.0)),
        (Cylinder::new(0.06, 0.07).into(), steel.clone(), Transform::from_xyz(0.0, 0.43, 0.0)),
    ]);
    // bulb
    items.push(vec![
        (Cylinder::new(0.1, 0.16).into(), steel.clone(), Transform::from_xyz(0.0, 0.08, 0.0)),
        (Sphere::new(0.19).mesh().uv(16, 8).into(), glass.clone(), Transform::from_xyz(0.0, 0.32, 0.0)),
    ]);
    // lamp: a bulb under a green shade
    items.push(vec![
        (Cylinder::new(0.2, 0.06).into(), green.clone(), Transform::from_xyz(0.0, 0.03, 0.0)),
        (Cylinder::new(0.035, 0.4).into(), steel.clone(), Transform::from_xyz(0.0, 0.24, 0.0)),
        (Sphere::new(0.11).mesh().uv(16, 8).into(), glass.clone(), Transform::from_xyz(0.0, 0.42, 0.0)),
        (Cone { radius: 0.27, height: 0.22 }.into(), green.clone(), Transform::from_xyz(0.0, 0.55, 0.0)),
    ]);
    // fan: blades in a ring on a green stand
    items.push(vec![
        (Cylinder::new(0.18, 0.06).into(), green.clone(), Transform::from_xyz(0.0, 0.03, 0.0)),
        (Cylinder::new(0.035, 0.2).into(), steel.clone(), Transform::from_xyz(0.0, 0.14, 0.0)),
        (Torus::new(0.2, 0.25).into(), blue.clone(), Transform::from_xyz(0.0, 0.46, 0.0).with_rotation(upright)),
        (Cuboid::new(0.4, 0.08, 0.02).into(), steel.clone(), Transform::from_xyz(0.0, 0.46, 0.0).with_rotation(Quat::from_rotation_z(0.6))),
        (Cuboid::new(0.08, 0.4, 0.02).into(), steel.clone(), Transform::from_xyz(0.0, 0.46, 0.0).with_rotation(Quat::from_rotation_z(0.6))),
        (Cylinder::new(0.05, 0.06).into(), dark.clone(), Transform::from_xyz(0.0, 0.46, 0.0).with_rotation(upright)),
    ]);
    // projector: a box with a glowing lens and two reels
    let reel = Quat::from_rotation_z(FRAC_PI_2);
    items.push(vec![
        (Cuboid::new(0.34, 0.26, 0.5).into(), blue.clone(), Transform::from_xyz(0.0, 0.17, 0.0)),
        (Cylinder::new(0.09, 0.12).into(), dark.clone(), Transform::from_xyz(0.0, 0.18, 0.28).with_rotation(upright)),
        (Sphere::new(0.075).mesh().uv(12, 6).into(), glass.clone(), Transform::from_xyz(0.0, 0.18, 0.33)),
        (Cylinder::new(0.13, 0.05).into(), steel.clone(), Transform::from_xyz(0.0, 0.42, 0.12).with_rotation(reel)),
        (Cylinder::new(0.13, 0.05).into(), steel.clone(), Transform::from_xyz(0.0, 0.42, -0.14).with_rotation(reel)),
    ]);

    // the heavy crate: a big wooden box with glowing bands
    let mut heavy = vec![(Cuboid::new(1.0, 0.8, 1.0).into(), wood.clone(), Transform::from_xyz(0.0, 0.4, 0.0))];
    for y in [0.18, 0.62] {
        heavy.push((Cuboid::new(1.02, 0.06, 1.02).into(), band.clone(), Transform::from_xyz(0.0, y, 0.0)));
    }
    for (x, z) in [(-0.47, -0.47), (0.47, -0.47), (-0.47, 0.47), (0.47, 0.47)] {
        heavy.push((Cuboid::new(0.1, 0.82, 0.1).into(), dark.clone(), Transform::from_xyz(x, 0.4, z)));
    }

    let mut store = |parts: Vec<(Mesh, Handle<StandardMaterial>, Transform)>| -> ModelParts {
        parts.into_iter().map(|(mesh, mat, tf)| (b.meshes.add(mesh), mat, tf)).collect()
    };
    Models {
        items: items.into_iter().map(&mut store).collect(),
        heavy: store(heavy),
    }
}

// ---------------------------------------------------------------- scenery

/// A model floating over a dispenser, turning slowly.
#[derive(Component)]
struct Hover {
    y: f32,
}
/// The spot on the bench where its contents are shown.
#[derive(Component)]
struct BenchDisplay;
/// The product on the bench that is still being put together.
#[derive(Component)]
struct Building;
/// The mailbox's flag, which pops up when an order comes in.
#[derive(Component)]
struct Flag;
/// A pad's glowing ring (they pulse while a shift is on).
#[derive(Component)]
struct Ring;

/// Height of the ground at the mailbox pad.
fn outbox_h() -> f32 {
    outdoor::terrain().height(OUTBOX_PAD)
}

fn pad(b: &mut Builder, at: Vec2, h: f32, ring: &Handle<StandardMaterial>) -> Entity {
    let base = b.mat(Color::srgb(0.20, 0.24, 0.27), 0.6, 0.3);
    let g = b.group(None, Transform::from_xyz(at.x, h, at.y));
    let e = b.part(Some(g), Cylinder::new(PAD_R, 0.02), &base, Transform::from_xyz(0.0, 0.01, 0.0));
    b.commands.entity(e).insert(NotShadowCaster);
    let e = b.part(
        Some(g),
        Torus::new(PAD_R - 0.09, PAD_R),
        ring,
        Transform::from_xyz(0.0, 0.025, 0.0).with_scale(Vec3::new(1.0, 0.25, 1.0)),
    );
    b.commands.entity(e).insert((NotShadowCaster, Ring));
    g
}

/// Build the depot's fixtures. Called while the rooms are being built, so the
/// bench and the mailbox can register as obstacles.
pub fn build(b: &mut Builder) {
    let models = make_models(b);
    let t = b.tex.clone();
    let steel = b.textured(Color::srgb(0.80, 0.86, 0.90), &t.brushed, Vec2::ONE, 0.45, 0.6);
    let wood = b.textured(Color::srgb(0.98, 0.80, 0.50), &t.wood, Vec2::ONE, 0.9, 0.0);
    let dark = b.mat(Color::srgb(0.06, 0.06, 0.07), 0.5, 0.2);
    let board = b.mat(Color::srgb(0.30, 0.38, 0.44), 0.9, 0.0);
    let white = b.glow(Color::srgb(0.9, 0.97, 1.0), 2.0);
    let orange = b.glow(Color::srgb(1.0, 0.55, 0.12), 2.5);
    let purple = b.glow(HEAVY, 2.0);
    let post_blue = b.mat(Color::srgb(0.16, 0.36, 0.78), 0.45, 0.1);
    let cream = b.mat(Color::srgb(0.97, 0.95, 0.88), 0.7, 0.0);
    let red = b.mat(Color::srgb(0.90, 0.18, 0.14), 0.5, 0.0);

    // ---------- dispensers: a pad, a colour and the part turning above it ----------
    for (item, at) in DISPENSERS {
        let glow = b.glow(item.color(), 2.2);
        let g = pad(b, at, 0.0, &glow);
        b.part(Some(g), Cylinder::new(0.2, 0.02), &glow, Transform::from_xyz(0.0, 0.03, 0.0));
        let m = spawn_model(b.commands, &models.items[item.index()], None, Transform::from_xyz(at.x, 1.5, at.y).with_scale(Vec3::splat(1.5)));
        b.commands.entity(m).insert(Hover { y: 1.5 });
    }

    // ---------- the workbench ----------
    let g = b.group(None, Transform::from_xyz(BENCH.x, 0.0, BENCH.y));
    b.cube(Some(g), Vec3::new(2.9, 0.1, 0.95), Vec3::new(0.0, BENCH_TOP - 0.05, 0.0), &wood);
    for sx in [-1.3, 1.3] {
        for sz in [-0.36, 0.36] {
            b.cube(Some(g), Vec3::new(0.1, BENCH_TOP - 0.1, 0.1), Vec3::new(sx, (BENCH_TOP - 0.1) / 2.0, sz), &steel);
        }
    }
    b.cube(Some(g), Vec3::new(2.7, 0.06, 0.8), Vec3::new(0.0, 0.3, 0.0), &steel);
    // a pegboard on the wall behind, with a few tools
    b.cube(Some(g), Vec3::new(2.9, 1.3, 0.05), Vec3::new(0.0, 1.9, -0.6), &board);
    b.cube(Some(g), Vec3::new(0.08, 0.6, 0.04), Vec3::new(-1.0, 1.95, -0.56), &steel);
    b.cube(Some(g), Vec3::new(0.3, 0.14, 0.05), Vec3::new(-1.0, 2.3, -0.56), &dark);
    b.part(Some(g), Torus::new(0.13, 0.18), &steel, Transform::from_xyz(-0.4, 2.0, -0.56).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    b.cube(Some(g), Vec3::new(0.06, 0.7, 0.04), Vec3::new(0.2, 1.9, -0.56), &wood);
    b.cube(Some(g), Vec3::new(0.5, 0.05, 0.04), Vec3::new(0.85, 2.1, -0.56), &red);
    // a tray at the right-hand end, where finished products wait
    b.cube(Some(g), Vec3::new(0.8, 0.03, 0.75), Vec3::new(0.95, BENCH_TOP + 0.015, 0.0), &white);
    // a work light
    b.cube(Some(g), Vec3::new(2.4, 0.05, 0.12), Vec3::new(0.0, 2.62, -0.5), &white);
    b.block(BENCH, Vec2::new(1.45, 0.5));
    let display = b.group(None, Transform::from_xyz(BENCH.x, BENCH_TOP, BENCH.y));
    b.commands.entity(display).insert(BenchDisplay);
    let g = pad(b, BENCH_PAD, 0.0, &white);
    b.cube(Some(g), Vec3::new(0.4, 0.02, 0.1), Vec3::new(0.0, 0.03, 0.0), &white);
    b.cube(Some(g), Vec3::new(0.1, 0.02, 0.4), Vec3::new(0.0, 0.03, 0.0), &white);

    // ---------- the depot mailbox outside the door ----------
    let ground = outdoor::terrain();
    let g = b.group(None, Transform::from_xyz(MAILBOX.x, ground.height(MAILBOX), MAILBOX.y));
    b.cube(Some(g), Vec3::new(0.18, 1.1, 0.18), Vec3::new(0.0, 0.55, 0.0), &dark);
    b.cube(Some(g), Vec3::new(1.0, 0.55, 0.75), Vec3::new(0.0, 1.38, 0.0), &post_blue);
    b.part(
        Some(g),
        Cylinder::new(0.375, 1.0),
        &post_blue,
        Transform::from_xyz(0.0, 1.65, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
    );
    // the slot faces the path
    b.cube(Some(g), Vec3::new(0.6, 0.07, 0.02), Vec3::new(0.0, 1.55, 0.385), &dark);
    b.cube(Some(g), Vec3::new(0.5, 0.2, 0.02), Vec3::new(0.0, 1.25, 0.38), &cream);
    let flag = b.group(Some(g), Transform::from_xyz(0.52, 1.5, 0.1));
    b.commands.entity(flag).insert(Flag);
    b.cube(Some(flag), Vec3::new(0.04, 0.55, 0.04), Vec3::new(0.0, 0.27, 0.0), &cream);
    b.cube(Some(flag), Vec3::new(0.04, 0.22, 0.32), Vec3::new(0.0, 0.44, -0.16), &red);
    b.block(MAILBOX, Vec2::new(0.55, 0.42));
    let g = pad(b, OUTBOX_PAD, outbox_h() + 0.07, &orange);
    b.part(Some(g), Cylinder::new(0.16, 0.02), &orange, Transform::from_xyz(0.0, 0.03, 0.0));

    // ---------- heavy crates: where they turn up, and the bay they go to ----------
    let g = pad(b, CRATE_DROP, ground.height(CRATE_DROP) + 0.07, &purple);
    b.cube(Some(g), Vec3::new(0.5, 0.02, 0.5), Vec3::new(0.0, 0.025, 0.0), &purple);
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        // corner marks of the bay
        let c = Vec3::new(BAY.x + sx * BAY_HALF.x, 0.006, BAY.y + sz * BAY_HALF.y);
        b.cube(None, Vec3::new(0.7, 0.012, 0.12), c - Vec3::new(sx * 0.29, 0.0, 0.0), &purple);
        b.cube(None, Vec3::new(0.12, 0.012, 0.7), c - Vec3::new(0.0, 0.0, sz * 0.29), &purple);
    }
    b.cube(None, Vec3::new(0.5, 0.012, 0.5), Vec3::new(BAY.x, 0.006, BAY.y), &purple);

    b.commands.insert_resource(models);
}

// ---------------------------------------------------------------- plugin

pub struct DepotPlugin;

impl Plugin for DepotPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shift>().add_systems(Startup, spawn_hud).add_systems(
            Update,
            (start_and_stop, tick_shift, handle_items, haul_crates, animate, update_hud)
                .chain()
                .after(crate::robot::drive),
        );
    }
}

/// A heavy crate out in the world, for the order with this id.
#[derive(Component)]
struct HeavyCrate {
    order: u32,
    hauler: Option<Entity>,
    /// Set once it is in the bay: seconds since it got there.
    done: Option<f32>,
}

/// Begin a new shift when the depot mode is (re)started, and tidy up when the
/// players switch to something else.
fn start_and_stop(
    mut commands: Commands,
    run: Res<Run>,
    seats: Res<Seats>,
    mut shift: ResMut<Shift>,
    crates: Query<Entity, With<HeavyCrate>>,
) {
    let on = run.phase == Phase::Depot;
    let restart = on && run.depot_starts != shift.seen_start;
    if restart || (!on && shift.active) {
        for (_, (_, model)) in shift.cargo.drain() {
            commands.entity(model).try_despawn();
        }
        for e in &crates {
            commands.entity(e).try_despawn();
        }
        *shift = Shift {
            seen_start: run.depot_starts,
            active: on,
            best: shift.best,
            rng: 0x2545_F491,
            next_order: 0.5,
            bench_dirty: true,
            since_order: 99.0,
            notice_age: 99.0,
            ..default()
        };
    }
    shift.players = seats.count();
}

fn tick_shift(
    time: Res<Time>,
    mut commands: Commands,
    mut shift: ResMut<Shift>,
    mut lock: ResMut<InputLock>,
    models: Res<Models>,
    robots: Query<&Robot>,
) {
    if !shift.active || shift.over {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    shift.notice_age += dt;
    shift.since_order += dt;
    if !shift.started && robots.iter().any(|r| r.velocity.length() > 0.05) {
        shift.started = true;
    }
    if !shift.started {
        return;
    }
    shift.elapsed += dt;

    // orders run out of patience
    for o in &mut shift.orders {
        o.age += dt;
    }
    while let Some(i) = shift.orders.iter().position(|o| o.age >= o.patience) {
        let o = shift.orders.remove(i);
        shift.missed += 1;
        shift.say(match o.job {
            Job::Make(p) => format!("Too late: the {} order was cancelled", p.name()),
            Job::Haul => "Too late: the heavy crate was sent back".into(),
        });
    }

    // new orders
    shift.next_order -= dt;
    let length = shift.length();
    if shift.next_order <= 0.0 && shift.orders.len() < shift.max_open() && shift.elapsed < length - LAST_ORDERS {
        let job = shift.pick_job();
        let id = shift.spawned;
        shift.spawned += 1;
        let patience = shift.patience(job);
        shift.orders.push(Order { id, job, age: 0.0, patience });
        shift.next_order = shift.order_gap();
        shift.since_order = 0.0;
        match job {
            Job::Make(p) => {
                let [a, b] = p.recipe().unwrap();
                shift.say(format!("New order: {} ({} + {})", p.name(), a.name(), b.name()));
            }
            Job::Haul => {
                shift.say("New order: a HEAVY CRATE is waiting in the yard");
                let at = CRATE_DROP;
                let tf = Transform::from_xyz(at.x, outdoor::terrain().height(at), at.y);
                let e = spawn_model(&mut commands, &models.heavy, None, tf);
                commands.entity(e).insert(HeavyCrate { order: id, hauler: None, done: None });
            }
        }
        // parts already on the bench may be just what the new order needs
        shift.start_building();
    }

    // the bench puts a product together
    if let Some((product, t)) = shift.building {
        if t + dt >= BUILD_TIME {
            shift.building = None;
            shift.ready.push(product);
            shift.bench_dirty = true;
            shift.say(format!("The {} is ready: take it to the mailbox", product.name()));
            shift.start_building();
        } else {
            shift.building = Some((product, t + dt));
        }
    }

    if shift.elapsed >= length {
        shift.elapsed = length;
        shift.over = true;
        lock.0 = true;
        shift.best = Some(shift.best.map_or(shift.score, |b| b.max(shift.score)));
        info!(
            "depot: shift over, shipped {} missed {} score {} stars {}",
            shift.shipped,
            shift.missed,
            shift.score,
            shift.stars()
        );
    }
}

/// Dispensers, the bench and the mailbox: everything that happens when a
/// robot drives onto a pad.
fn handle_items(
    mut commands: Commands,
    mut shift: ResMut<Shift>,
    models: Res<Models>,
    robots: Query<(Entity, &Player, &Robot, &Transform, Has<Leaving>)>,
    chassis: Query<(Entity, &ChildOf), With<Chassis>>,
) {
    if !shift.active || shift.over {
        return;
    }
    // forget what robots that have left were carrying
    shift.cargo.retain(|robot, _| robots.get(*robot).is_ok_and(|(.., leaving)| !leaving));

    for (robot, player, r, tf, leaving) in &robots {
        if leaving {
            continue;
        }
        let p = Vec2::new(tf.translation.x, tf.translation.z);
        let who = player.id + 1;
        let holding = shift.cargo.get(&robot).map(|(item, _)| *item);
        // swap what is on the robot's back for `item` (or for nothing)
        let mut give = |shift: &mut Shift, item: Option<Item>| {
            if let Some((_, model)) = shift.cargo.remove(&robot) {
                commands.entity(model).try_despawn();
            }
            let Some(item) = item else { return };
            let Some((body, _)) = chassis.iter().find(|(_, parent)| parent.parent() == robot) else { return };
            let tf = Transform::from_xyz(0.0, 0.69, -0.03).with_scale(Vec3::splat(1.0 / SCALE));
            let model = spawn_model(&mut commands, &models.items[item.index()], Some(body), tf);
            shift.cargo.insert(robot, (item, model));
        };

        if r.y < 0.3 {
            // a dispenser hands over its part, or swaps it for the part you carry
            for (part, at) in DISPENSERS {
                let free = holding.is_none_or(|h| h.recipe().is_none() && h != part);
                if p.distance(at) < REACH && free {
                    give(&mut shift, Some(part));
                    info!("depot: player {who} took a {}", part.name());
                }
            }
            if p.distance(BENCH_PAD) < REACH {
                match holding {
                    Some(part) if part.recipe().is_none() => {
                        if shift.wanted(part) > 0 {
                            give(&mut shift, None);
                            shift.bench_parts.push(part);
                            shift.bench_dirty = true;
                            info!("depot: player {who} put a {} on the bench", part.name());
                            shift.start_building();
                        } else {
                            shift.say(format!("No open order needs a {} right now: swap it at a dispenser", part.name()));
                        }
                    }
                    None if !shift.ready.is_empty() => {
                        let product = shift.ready.remove(0);
                        shift.bench_dirty = true;
                        give(&mut shift, Some(product));
                        info!("depot: player {who} picked up the {}", product.name());
                    }
                    _ => {}
                }
            }
        }
        // the mailbox takes a finished product that someone ordered
        if let Some(product) = holding.filter(|h| h.recipe().is_some()) {
            if p.distance(OUTBOX_PAD) < REACH && (r.y - outbox_h()).abs() < 0.4 {
                if let Some(i) = shift.orders.iter().position(|o| o.job == Job::Make(product)) {
                    give(&mut shift, None);
                    let points = shift.complete(i);
                    shift.say(format!("{} shipped by player {who}: +{points}", product.name()));
                } else {
                    shift.say(format!("Nobody is waiting for a {}: keep it for the next order", product.name()));
                }
            }
        }
    }
}

/// Heavy crates: a robot that touches one takes hold of it. Alone it drags
/// the crate behind it, slowly. With a second robot close by, the two carry
/// it between them at full speed.
fn haul_crates(
    time: Res<Time>,
    mut commands: Commands,
    mut shift: ResMut<Shift>,
    ground: Res<Ground>,
    mut robots: Query<(Entity, &mut Robot, &Transform, Has<Leaving>), Without<HeavyCrate>>,
    mut crates: Query<(Entity, &mut HeavyCrate, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    // (entity, x z, height, heading) of every robot still in the game
    let mut bots = Vec::new();
    for (e, mut r, tf, leaving) in &mut robots {
        if r.drag != 0.0 {
            r.drag = 0.0;
        }
        if !leaving {
            bots.push((e, Vec2::new(tf.translation.x, tf.translation.z), r.y, r.yaw));
        }
    }
    if !shift.active {
        return;
    }
    let mut busy: Vec<Entity> = crates.iter().filter_map(|(_, c, _)| c.hauler).collect();

    for (entity, mut c, mut tf) in &mut crates {
        // in the bay: sit there a moment, then shrink away
        if let Some(t) = c.done {
            let t = t + dt;
            c.done = Some(t);
            tf.scale = Vec3::splat((1.0 - (t - 1.5).max(0.0) / 0.6).max(0.0));
            if t > 2.1 {
                commands.entity(entity).try_despawn();
            }
            continue;
        }
        if !shift.orders.iter().any(|o| o.id == c.order) {
            // the order ran out
            commands.entity(entity).try_despawn();
            continue;
        }
        if shift.over {
            continue;
        }
        let at = Vec2::new(tf.translation.x, tf.translation.z);
        let mut hauler = c.hauler.and_then(|h| bots.iter().find(|b| b.0 == h).copied());
        if hauler.is_none() {
            c.hauler = None;
            hauler = bots
                .iter()
                .find(|b| !busy.contains(&b.0) && b.1.distance(at) < 1.15 && (b.2 - tf.translation.y).abs() < 0.6)
                .copied();
            if let Some(h) = hauler {
                c.hauler = Some(h.0);
                busy.push(h.0);
                shift.say("Heavy crate hooked up: stay close together to carry it fast");
            }
        }
        let Some((he, hp, hy, yaw)) = hauler else { continue };
        let helper = bots
            .iter()
            .filter(|b| b.0 != he && b.1.distance(hp) < HELP_REACH && (b.2 - hy).abs() < 0.8)
            .min_by(|a, b| a.1.distance(hp).total_cmp(&b.1.distance(hp)));
        let (target, facing) = match helper {
            // carried between the two, up on their backs
            Some(&(_, mp, my, _)) => {
                let mid = (hp + mp) / 2.0;
                let d = mp - hp;
                (Vec3::new(mid.x, hy.max(my) + 1.0, mid.y), d.x.atan2(d.y))
            }
            // dragged along behind
            None => {
                let back = hp - Vec2::new(yaw.sin(), yaw.cos()) * 1.2;
                if let Ok((_, mut r, ..)) = robots.get_mut(he) {
                    r.drag = SOLO_DRAG;
                }
                (Vec3::new(back.x, ground.height_at_below(back, hy + 0.3), back.y), yaw)
            }
        };
        let k = (12.0 * dt).min(1.0);
        tf.translation = tf.translation.lerp(target, k);
        tf.rotation = tf.rotation.slerp(Quat::from_rotation_y(facing), k);

        // set down in the bay
        let d = (Vec2::new(target.x, target.z) - BAY).abs();
        if d.x < BAY_HALF.x && d.y < BAY_HALF.y && hy < 0.3 {
            c.done = Some(0.0);
            c.hauler = None;
            tf.translation = Vec3::new(target.x, 0.0, target.z);
            if let Some(i) = shift.orders.iter().position(|o| o.id == c.order) {
                let points = shift.complete(i);
                shift.say(format!("Heavy crate stored: +{points}"));
            }
        }
    }
}

fn animate(
    time: Res<Time>,
    mut commands: Commands,
    mut shift: ResMut<Shift>,
    models: Res<Models>,
    display: Single<Entity, With<BenchDisplay>>,
    mut shown: Local<Vec<Entity>>,
    mut hovering: Query<(&Hover, &mut Transform), (Without<Flag>, Without<Building>, Without<Ring>)>,
    mut flag: Single<&mut Transform, (With<Flag>, Without<Building>, Without<Ring>)>,
    mut building: Query<&mut Transform, (With<Building>, Without<Ring>)>,
    mut rings: Query<&mut Transform, With<Ring>>,
) {
    let t = time.elapsed_secs();
    for (hover, mut tf) in &mut hovering {
        tf.translation.y = hover.y + (t * 2.0).sin() * 0.08;
        tf.rotation = Quat::from_rotation_y(t * 1.2);
    }
    let live = shift.active && !shift.over;
    let s = if live { 1.0 + 0.05 * (t * 4.0).sin() } else { 1.0 };
    for mut tf in &mut rings {
        tf.scale = Vec3::new(s, 0.25, s);
    }
    // the flag stands up for a few seconds after an order arrives
    let up = shift.active && shift.since_order < 4.0;
    let want = Quat::from_rotation_x(if up { 0.0 } else { -FRAC_PI_2 });
    flag.rotation = flag.rotation.slerp(want, (8.0 * time.delta_secs()).min(1.0));

    // lay the bench's contents out again whenever they change
    if shift.bench_dirty {
        shift.bench_dirty = false;
        for e in shown.drain(..) {
            commands.entity(e).try_despawn();
        }
        for (i, part) in shift.bench_parts.iter().take(5).enumerate() {
            let tf = Transform::from_xyz(-1.15 + i as f32 * 0.38, 0.0, 0.05).with_scale(Vec3::splat(0.8));
            shown.push(spawn_model(&mut commands, &models.items[part.index()], Some(*display), tf));
        }
        if let Some((product, _)) = shift.building {
            let e = spawn_model(&mut commands, &models.items[product.index()], Some(*display), Transform::from_xyz(0.95, 0.03, 0.0));
            commands.entity(e).insert(Building);
            shown.push(e);
        }
        for (i, product) in shift.ready.iter().take(2).enumerate() {
            let tf = Transform::from_xyz(0.95 - i as f32 * 0.3, 0.03, 0.1 - i as f32 * 0.25);
            shown.push(spawn_model(&mut commands, &models.items[product.index()], Some(*display), tf));
        }
    }
    // a product being built spins up out of the tray
    if let Some((_, k)) = shift.building {
        let k = (k / BUILD_TIME).clamp(0.05, 1.0);
        for mut tf in &mut building {
            tf.scale = Vec3::splat(k);
            tf.rotation = Quat::from_rotation_y(k * TAU * 2.0);
        }
    }
}

// ---------------------------------------------------------------- HUD

const SLOTS: usize = 4;

/// What a piece of depot HUD text shows.
#[derive(Component, Clone, Copy)]
enum Label {
    Info,
    Stats,
    Timer,
    Best,
    Ticket(usize),
    TicketNote(usize),
    Chip(usize, usize),
    EndTitle,
    EndStars,
    EndDetail,
}
/// A piece of depot HUD that is shown or hidden.
#[derive(Component, Clone, Copy)]
enum Shown {
    /// Up whenever the depot is being played.
    Always,
    Ticket(usize),
    Chip(usize),
    End,
}
/// A piece of depot HUD whose colour changes.
#[derive(Component, Clone, Copy)]
enum Tint {
    Chip(usize, usize),
    /// A ticket's patience bar (its width changes too).
    Bar(usize),
}

fn spawn_hud(mut commands: Commands) {
    // title, what to do and the score, top left
    let (mut node, bg) = card();
    node.top = px(16);
    node.left = px(16);
    commands.spawn((node, bg, Shown::Always, Visibility::Hidden)).with_children(|c| {
        c.spawn(text("RUSH HOUR DEPOT", 15.0, YELLOW));
        c.spawn((text("", 22.0, WHITE), Label::Info));
        c.spawn((text("", 15.0, DIM), Label::Stats));
    });

    // the shift clock, top right
    let (mut node, bg) = card();
    node.top = px(16);
    node.right = px(16);
    node.align_items = AlignItems::FlexEnd;
    commands.spawn((node, bg, Shown::Always, Visibility::Hidden)).with_children(|c| {
        c.spawn(text("SHIFT ENDS IN", 15.0, YELLOW));
        c.spawn((text("", 34.0, WHITE), Label::Timer));
        c.spawn((text("", 15.0, DIM), Label::Best));
    });

    // order tickets, in a row under the title card
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(122),
                left: px(16),
                column_gap: px(10),
                ..default()
            },
            Shown::Always,
            Visibility::Hidden,
        ))
        .with_children(|row| {
            for i in 0..SLOTS {
                let (mut node, bg) = card();
                node.position_type = PositionType::Relative;
                node.width = px(214);
                node.padding = UiRect::axes(px(12), px(10));
                node.row_gap = px(6);
                row.spawn((node, bg, Shown::Ticket(i), Visibility::Hidden)).with_children(|c| {
                    c.spawn((text("", 20.0, WHITE), Label::Ticket(i)));
                    c.spawn(Node {
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|chips| {
                        for j in 0..2 {
                            chips
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(px(8), px(2)),
                                        border_radius: BorderRadius::all(px(6)),
                                        ..default()
                                    },
                                    BackgroundColor(WHITE),
                                    Shown::Chip(i),
                                    Tint::Chip(i, j),
                                ))
                                .with_children(|chip| {
                                    chip.spawn((text("", 15.0, Color::srgb(0.06, 0.07, 0.10)), Label::Chip(i, j)));
                                });
                        }
                    });
                    c.spawn((text("", 14.0, DIM), Label::TicketNote(i)));
                    // patience bar
                    c.spawn((
                        Node {
                            width: percent(100),
                            height: px(6),
                            border_radius: BorderRadius::all(px(3)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.15)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            Node {
                                width: percent(100),
                                height: percent(100),
                                border_radius: BorderRadius::all(px(3)),
                                ..default()
                            },
                            BackgroundColor(WHITE),
                            Tint::Bar(i),
                        ));
                    });
                });
            }
        });

    // end-of-shift card, centred
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::top(px(250)),
                ..default()
            },
            Visibility::Hidden,
            Shown::End,
        ))
        .with_children(|c| {
            let (mut node, bg) = card();
            node.position_type = PositionType::Relative;
            node.align_items = AlignItems::Center;
            node.padding = UiRect::axes(px(56), px(28));
            node.row_gap = px(10);
            c.spawn((node, bg)).with_children(|c| {
                c.spawn((text("", 52.0, WHITE), Label::EndTitle));
                c.spawn((text("", 30.0, YELLOW), Label::EndStars));
                c.spawn((text("", 22.0, WHITE), Label::EndDetail));
                c.spawn(text("R: another shift   -   1 2: delivery runs   -   3: free roam", 18.0, DIM));
            });
        });
}

fn update_hud(
    shift: Res<Shift>,
    mut texts: Query<(&Label, &mut Text, &mut TextColor)>,
    mut shown: Query<(&Shown, &mut Visibility)>,
    mut tints: Query<(&Tint, &mut BackgroundColor, &mut Node)>,
) {
    let order = |i: usize| shift.orders.get(i);
    let recipe = |i: usize| match order(i)?.job {
        Job::Make(p) => p.recipe(),
        Job::Haul => None,
    };
    for (kind, mut vis) in &mut shown {
        let on = shift.active
            && match *kind {
                Shown::Always => true,
                Shown::Ticket(i) => order(i).is_some(),
                Shown::Chip(i) => recipe(i).is_some(),
                Shown::End => shift.over,
            };
        let want = match (on, *kind) {
            (false, _) => Visibility::Hidden,
            // children of a ticket follow the ticket
            (true, Shown::Chip(..)) => Visibility::Inherited,
            (true, _) => Visibility::Visible,
        };
        if *vis != want {
            *vis = want;
        }
    }
    if !shift.active {
        return;
    }
    let left = |o: &Order| (1.0 - o.age / o.patience).clamp(0.0, 1.0);
    for (kind, mut bg, mut node) in &mut tints {
        match *kind {
            Tint::Chip(i, j) => {
                if let Some(parts) = recipe(i) {
                    bg.0 = parts[j].color();
                }
            }
            Tint::Bar(i) => {
                if let Some(o) = order(i) {
                    let k = left(o);
                    node.width = percent(k * 100.0);
                    bg.0 = if k > 0.5 {
                        Color::srgb(0.45, 0.95, 0.5)
                    } else if k > 0.25 {
                        YELLOW
                    } else {
                        Color::srgb(1.0, 0.35, 0.3)
                    };
                }
            }
        }
    }

    let time_left = shift.length() - shift.elapsed;
    let [three, _] = shift.star_scores();
    for (kind, mut t, mut color) in &mut texts {
        let s: String = match *kind {
            Label::Info => {
                if !shift.started {
                    "The shift starts when you move".into()
                } else if shift.notice_age < 4.0 {
                    shift.notice.clone()
                } else if shift.orders.is_empty() {
                    "All caught up: wait for the next order".into()
                } else {
                    "Parts: storeroom  >  bench: loading bay  >  mailbox: out the door".into()
                }
            }
            Label::Stats => format!("Shipped {}     Missed {}     Score {}", shift.shipped, shift.missed, shift.score),
            Label::Timer => {
                color.0 = if time_left < 20.0 && !shift.over { Color::srgb(1.0, 0.35, 0.3) } else { WHITE };
                fmt_time(time_left)
            }
            Label::Best => match shift.best {
                Some(b) => format!("Best score {b}"),
                None => format!("3 stars from {three} points"),
            },
            Label::Ticket(i) => match order(i).map(|o| o.job) {
                Some(Job::Make(p)) => {
                    color.0 = WHITE;
                    p.name().into()
                }
                Some(Job::Haul) => {
                    color.0 = HEAVY;
                    "HEAVY CRATE".into()
                }
                None => continue,
            },
            Label::TicketNote(i) => match order(i) {
                Some(o) => {
                    let secs = (o.patience - o.age).max(0.0).ceil();
                    match o.job {
                        Job::Make(_) => format!("bench, then mailbox   {secs:.0} s"),
                        Job::Haul => format!("yard > bay, best with two   {secs:.0} s"),
                    }
                }
                None => continue,
            },
            Label::Chip(i, j) => match recipe(i) {
                Some(parts) => parts[j].name().into(),
                None => continue,
            },
            Label::EndTitle => "Shift over!".into(),
            Label::EndStars => match shift.stars() {
                0 => "No stars this time".into(),
                n => format!("{n} of 3 stars"),
            },
            Label::EndDetail => {
                let best = shift.best.unwrap_or(shift.score);
                let record = if shift.score >= best && shift.score > 0 { "new best!".into() } else { format!("best {best}") };
                format!("Shipped {}   -   missed {}   -   score {}   -   {record}", shift.shipped, shift.missed, shift.score)
            }
        };
        if t.0 != s {
            t.0 = s;
        }
    }
}

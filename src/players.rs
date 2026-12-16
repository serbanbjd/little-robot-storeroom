//! Players: who is in the game, and what each of them is asking their robot to do.
//!
//! The game is split in two layers so that online play can slot in later:
//!
//! - `PlayerInput` is one player's intent for a frame (throttle, steering,
//!   jump...). It is plain data, and it is the only thing the driving code
//!   reads. Over a network this is what a client would send to the server.
//! - `Seats` and the systems here are the local part: they decide which
//!   keyboard keys or controller fill in which player's `PlayerInput`.
//!
//! Up to four robots share the screen. Player one always has W A S D, and
//! while playing alone also the arrow keys and any controller. Others join
//! with Enter (arrow keys), O (the I J K L keys), + on the number pad, or
//! Start on a controller, and take the next free seat.

use crate::build::{Builder, Obstacles};
use crate::robot::{self, Leaving, Robot, RADIUS};
use crate::textures::Textures;
use bevy::prelude::*;

pub const MAX_PLAYERS: usize = 4;

/// Marks a robot as belonging to a player: 0 is player one, up to 3.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Player {
    pub id: u8,
}

/// What a player wants their robot to do this frame.
#[derive(Component, Clone, Copy, Default, Debug)]
pub struct PlayerInput {
    /// 1 is full speed ahead, -1 is reverse.
    pub throttle: f32,
    /// 1 is hard left, -1 is hard right.
    pub steer: f32,
    pub boost: bool,
    /// True only on the frame the jump button went down.
    pub jump: bool,
    /// True only on the frame the headlight button went down.
    pub headlights: bool,
}

/// What a player after the first plays with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    /// Arrow keys, Right Shift to jump, Enter to boost.
    Arrows,
    /// I J K L, U to jump, O to boost.
    Ijkl,
    /// Number pad 8 4 5 6, 0 to jump, + to boost.
    Numpad,
    /// A controller (the gamepad's entity).
    Pad(Entity),
}

/// A set of keys on the keyboard that one player drives with.
struct KeySet {
    forward: KeyCode,
    back: KeyCode,
    left: KeyCode,
    right: KeyCode,
    jump: KeyCode,
    /// Also the key that joins the game with this set.
    boost: KeyCode,
    lights: KeyCode,
    leave: KeyCode,
}

const ARROWS: KeySet = KeySet {
    forward: KeyCode::ArrowUp,
    back: KeyCode::ArrowDown,
    left: KeyCode::ArrowLeft,
    right: KeyCode::ArrowRight,
    jump: KeyCode::ShiftRight,
    boost: KeyCode::Enter,
    lights: KeyCode::Slash,
    leave: KeyCode::Backspace,
};
const IJKL: KeySet = KeySet {
    forward: KeyCode::KeyI,
    back: KeyCode::KeyK,
    left: KeyCode::KeyJ,
    right: KeyCode::KeyL,
    jump: KeyCode::KeyU,
    boost: KeyCode::KeyO,
    lights: KeyCode::KeyY,
    leave: KeyCode::KeyP,
};
const NUMPAD: KeySet = KeySet {
    forward: KeyCode::Numpad8,
    back: KeyCode::Numpad5,
    left: KeyCode::Numpad4,
    right: KeyCode::Numpad6,
    jump: KeyCode::Numpad0,
    boost: KeyCode::NumpadAdd,
    lights: KeyCode::NumpadDecimal,
    leave: KeyCode::NumpadSubtract,
};

impl Device {
    fn keys(self) -> Option<&'static KeySet> {
        match self {
            Device::Arrows => Some(&ARROWS),
            Device::Ijkl => Some(&IJKL),
            Device::Numpad => Some(&NUMPAD),
            Device::Pad(_) => None,
        }
    }
}

/// Which device each player after the first holds: `others[0]` is player two.
#[derive(Resource, Default)]
pub struct Seats {
    pub others: [Option<Device>; MAX_PLAYERS - 1],
}

impl Seats {
    fn taken(&self, device: Device) -> bool {
        self.others.contains(&Some(device))
    }
    /// How many players are in the game.
    pub fn count(&self) -> usize {
        1 + self.others.iter().flatten().count()
    }
}

/// The line of help text along the bottom of the screen.
#[derive(Component)]
pub struct HintText;

pub struct PlayersPlugin;

impl Plugin for PlayersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Seats>().add_systems(
            Update,
            (join_and_leave, read_input, update_hint).chain().before(robot::drive),
        );
    }
}

/// Players join with their boost key (Enter, O, number pad +) or a
/// controller's Start button, and leave with Backspace, P, number pad - or the
/// controller's Select button. `WAREHOUSE_PLAYERS=n` starts with n players
/// already in, on the keyboard.
fn join_and_leave(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    tex: Res<Textures>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    obstacles: Res<Obstacles>,
    mut seats: ResMut<Seats>,
    robots: Query<(Entity, &Player, &Robot, &Transform), Without<Leaving>>,
    mut booted: Local<bool>,
) {
    let mut joining: Vec<Device> = Vec::new();
    if !*booted {
        let n = std::env::var("WAREHOUSE_PLAYERS").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1);
        joining.extend([Device::Arrows, Device::Ijkl, Device::Numpad].into_iter().take(n.saturating_sub(1)));
    }
    *booted = true;
    for device in [Device::Arrows, Device::Ijkl, Device::Numpad] {
        if !seats.taken(device) && keys.just_pressed(device.keys().unwrap().boost) {
            joining.push(device);
        }
    }
    for (pad, g) in &pads {
        if !seats.taken(Device::Pad(pad)) && g.just_pressed(GamepadButton::Start) {
            joining.push(Device::Pad(pad));
        }
    }

    // leaving first, so a seat can't be given away and emptied in one frame
    for seat in 0..seats.others.len() {
        let Some(device) = seats.others[seat] else { continue };
        let id = seat as u8 + 1;
        let Some((entity, ..)) = robots.iter().find(|(_, p, ..)| p.id == id) else { continue };
        let quit = match device {
            Device::Pad(pad) => pads.get(pad).is_ok_and(|(_, g)| g.just_pressed(GamepadButton::Select)),
            _ => keys.just_pressed(device.keys().unwrap().leave),
        };
        if quit {
            commands.entity(entity).insert(Leaving);
            seats.others[seat] = None;
            info!("player {} left", id + 1);
        }
    }

    for device in joining {
        if seats.taken(device) {
            continue;
        }
        // the first free seat whose last robot has gone
        let Some(seat) = (0..seats.others.len())
            .find(|&s| seats.others[s].is_none() && !robots.iter().any(|(_, p, ..)| p.id == s as u8 + 1))
        else {
            break;
        };
        let Some((_, _, first, tf)) = robots.iter().find(|(_, p, ..)| p.id == 0) else { return };
        // drop in beside player one, from a little way up
        let right = Vec2::new(first.yaw.cos(), -first.yaw.sin());
        let side = [1.3, -1.3, 2.6][seat];
        let beside = Vec2::new(tf.translation.x, tf.translation.z) + right * side;
        let pos = robot::resolve(beside, RADIUS, &obstacles.0);
        let mut b = Builder::new(&mut commands, &mut meshes, &mut materials, &tex);
        robot::spawn_robot(&mut b, Player { id: seat as u8 + 1 }, pos, first.y + 0.8, first.yaw);
        seats.others[seat] = Some(device);
        info!("player {} joined on {:?}", seat + 2, device);
    }
}

fn keys_wasd(keys: &ButtonInput<KeyCode>) -> PlayerInput {
    PlayerInput {
        throttle: axis(keys, KeyCode::KeyW, KeyCode::KeyS),
        steer: axis(keys, KeyCode::KeyA, KeyCode::KeyD),
        boost: keys.pressed(KeyCode::ShiftLeft),
        jump: keys.just_pressed(KeyCode::Space),
        headlights: keys.just_pressed(KeyCode::KeyF),
    }
}

/// `boosts` is off while the set's boost key still means "a player joins".
fn keys_set(keys: &ButtonInput<KeyCode>, set: &KeySet, boosts: bool) -> PlayerInput {
    PlayerInput {
        throttle: axis(keys, set.forward, set.back),
        steer: axis(keys, set.left, set.right),
        boost: boosts && keys.pressed(set.boost),
        jump: keys.just_pressed(set.jump),
        headlights: keys.just_pressed(set.lights),
    }
}

fn axis(keys: &ButtonInput<KeyCode>, plus: KeyCode, minus: KeyCode) -> f32 {
    (keys.pressed(plus) as i8 - keys.pressed(minus) as i8) as f32
}

/// Right trigger drives, left trigger reverses (or push the stick or d-pad up
/// and down), the left stick or d-pad steers. A jumps, X or a bumper boosts,
/// Y toggles the headlights.
fn pad_input(pad: &Gamepad) -> PlayerInput {
    let stick = pad.left_stick() + pad.dpad();
    let triggers = pad.get(GamepadButton::RightTrigger2).unwrap_or(0.0)
        - pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0);
    let throttle = if triggers.abs() > 0.05 {
        triggers
    } else if stick.y.abs() > 0.3 {
        // steering on the same stick: don't make a diagonal push crawl
        stick.y * 1.6
    } else {
        0.0
    };
    PlayerInput {
        throttle: throttle.clamp(-1.0, 1.0),
        steer: (-stick.x * 1.2).clamp(-1.0, 1.0),
        boost: pad.any_pressed([GamepadButton::West, GamepadButton::RightTrigger, GamepadButton::LeftTrigger]),
        jump: pad.just_pressed(GamepadButton::South),
        headlights: pad.just_pressed(GamepadButton::North),
    }
}

/// Several devices driving one robot: the strongest push wins.
fn merge(a: PlayerInput, b: PlayerInput) -> PlayerInput {
    let stronger = |x: f32, y: f32| if y.abs() > x.abs() { y } else { x };
    PlayerInput {
        throttle: stronger(a.throttle, b.throttle),
        steer: stronger(a.steer, b.steer),
        boost: a.boost || b.boost,
        jump: a.jump || b.jump,
        headlights: a.headlights || b.headlights,
    }
}

/// Turn keys and controllers into each player's `PlayerInput`.
fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    seats: Res<Seats>,
    mut players: Query<(&Player, &mut PlayerInput)>,
) {
    for (player, mut input) in &mut players {
        *input = if player.id == 0 {
            // the arrow keys and every controller nobody else is holding
            let mut i = keys_wasd(&keys);
            if !seats.taken(Device::Arrows) {
                i = merge(i, keys_set(&keys, &ARROWS, false));
            }
            for (e, pad) in &pads {
                if !seats.taken(Device::Pad(e)) {
                    i = merge(i, pad_input(pad));
                }
            }
            i
        } else {
            match seats.others.get(player.id as usize - 1).copied().flatten() {
                Some(Device::Pad(e)) => pads.get(e).map(|(_, pad)| pad_input(pad)).unwrap_or_default(),
                Some(device) => keys_set(&keys, device.keys().unwrap(), true),
                None => PlayerInput::default(),
            }
        };
    }
}

const MODES: &str = "R: restart   1 2: delivery runs   3: free roam   4: Rush Hour Depot";

fn update_hint(seats: Res<Seats>, mut hint: Single<&mut Text, With<HintText>>) {
    if !seats.is_changed() {
        return;
    }
    hint.0 = hint_text(&seats);
}

pub fn hint_text(seats: &Seats) -> String {
    if seats.count() == 1 {
        return format!(
            "W S: forward, reverse   A D: steer   Space: jump   Shift: boost   F: headlights   {MODES}\n\
             More players (up to 4): Enter joins on the arrow keys, O on I J K L, + on the number pad, Start on a controller"
        );
    }
    let mut line = String::from("Drive / jump / boost:   P1 WASD / Space / L-Shift");
    let mut leave = Vec::new();
    for (seat, device) in seats.others.iter().enumerate() {
        let Some(device) = device else { continue };
        let (keys, out) = match device {
            Device::Arrows => ("arrows / R-Shift / Enter", "Backspace"),
            Device::Ijkl => ("IJKL / U / O", "P"),
            Device::Numpad => ("numpad 8456 / 0 / +", "numpad -"),
            Device::Pad(_) => ("controller / A / X", "Select"),
        };
        line += &format!("   P{} {keys}", seat + 2);
        leave.push(out);
    }
    let join = if seats.count() < MAX_PLAYERS { "   Join: Enter, O, numpad + or Start" } else { "" };
    format!("{line}\n{MODES}   Leave: {}{join}", leave.join(", "))
}

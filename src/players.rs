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
//! Player one always has W A S D. While playing alone they also get the arrow
//! keys and any controller. Player two joins with Enter (and takes the arrow
//! keys) or with Start on a controller (and takes that controller).

use crate::build::{Builder, Obstacles};
use crate::robot::{self, Leaving, Robot, RADIUS};
use crate::textures::Textures;
use bevy::prelude::*;

/// Marks a robot as belonging to a player: 0 is player one, 1 is player two.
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

/// What player two plays with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    /// Arrow keys, Right Shift to jump, Enter to boost.
    Arrows,
    /// A controller (the gamepad's entity).
    Pad(Entity),
}

/// Which device player two holds, if they have joined.
#[derive(Resource, Default)]
pub struct Seats {
    pub second: Option<Device>,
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

/// Player two joins with Enter or a controller's Start button, and leaves with
/// Backspace or the controller's Select button. `WAREHOUSE_PLAYERS=2` starts
/// with player two already in, on the arrow keys.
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
    let from_env = !*booted && std::env::var("WAREHOUSE_PLAYERS").is_ok_and(|v| v.trim() == "2");
    *booted = true;

    let second = robots.iter().find(|(_, p, ..)| p.id == 1);
    match (seats.second, second) {
        (None, _) => {
            let device = if keys.just_pressed(KeyCode::Enter) || from_env {
                Device::Arrows
            } else if let Some((pad, _)) = pads.iter().find(|(_, g)| g.just_pressed(GamepadButton::Start)) {
                Device::Pad(pad)
            } else {
                return;
            };
            let Some((_, _, first, tf)) = robots.iter().find(|(_, p, ..)| p.id == 0) else { return };
            // drop in beside player one, from a little way up
            let right = Vec2::new(first.yaw.cos(), -first.yaw.sin());
            let beside = Vec2::new(tf.translation.x, tf.translation.z) + right * 1.3;
            let pos = robot::resolve(beside, RADIUS, &obstacles.0);
            let mut b = Builder::new(&mut commands, &mut meshes, &mut materials, &tex);
            robot::spawn_robot(&mut b, Player { id: 1 }, pos, first.y + 0.8, first.yaw);
            seats.second = Some(device);
            info!("player 2 joined on {:?}", device);
        }
        (Some(device), Some((entity, ..))) => {
            let quit = keys.just_pressed(KeyCode::Backspace)
                || matches!(device, Device::Pad(pad)
                    if pads.get(pad).is_ok_and(|(_, g)| g.just_pressed(GamepadButton::Select)));
            if quit {
                commands.entity(entity).insert(Leaving);
                seats.second = None;
                info!("player 2 left");
            }
        }
        // joined, but the robot only appears next frame
        (Some(_), None) => {}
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

/// `enter_boosts` is off while Enter still means "player two joins".
fn keys_arrows(keys: &ButtonInput<KeyCode>, enter_boosts: bool) -> PlayerInput {
    PlayerInput {
        throttle: axis(keys, KeyCode::ArrowUp, KeyCode::ArrowDown),
        steer: axis(keys, KeyCode::ArrowLeft, KeyCode::ArrowRight),
        boost: enter_boosts && keys.pressed(KeyCode::Enter),
        jump: keys.just_pressed(KeyCode::ShiftRight),
        headlights: keys.just_pressed(KeyCode::Slash),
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
            // everything player two isn't holding
            let mut i = keys_wasd(&keys);
            if seats.second != Some(Device::Arrows) {
                i = merge(i, keys_arrows(&keys, false));
            }
            for (e, pad) in &pads {
                if seats.second != Some(Device::Pad(e)) {
                    i = merge(i, pad_input(pad));
                }
            }
            i
        } else {
            match seats.second {
                Some(Device::Arrows) => keys_arrows(&keys, true),
                Some(Device::Pad(e)) => pads.get(e).map(|(_, pad)| pad_input(pad)).unwrap_or_default(),
                None => PlayerInput::default(),
            }
        };
    }
}

pub const HINT_SOLO: &str = "W S: forward, reverse   A D: steer   Space: jump   Shift: boost   F: headlights   R: restart   1 2: delivery runs   3: free roam\nPlayer 2: press Enter to join on the arrow keys, or Start on a controller";
const HINT_ARROWS: &str = "P1  W S A D, Space: jump, Left Shift: boost, F: lights      P2  arrow keys, Right Shift: jump, Enter: boost, /: lights\nBump into each other to pass the parcel   R: restart   1 2: delivery runs   3: free roam   Backspace: player 2 leaves";
const HINT_PAD: &str = "P1  W S A D, Space: jump, Left Shift: boost, F: lights      P2  stick: steer, triggers: drive and reverse, A: jump, X: boost, Y: lights\nBump into each other to pass the parcel   R: restart   1 2: delivery runs   3: free roam   Select or Backspace: player 2 leaves";

fn update_hint(seats: Res<Seats>, mut hint: Single<&mut Text, With<HintText>>) {
    if !seats.is_changed() {
        return;
    }
    hint.0 = match seats.second {
        None => HINT_SOLO,
        Some(Device::Arrows) => HINT_ARROWS,
        Some(Device::Pad(_)) => HINT_PAD,
    }
    .into();
}

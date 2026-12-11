//! Little Robot, Big Storeroom: a tiny Bevy demo.
//!
//! Drive a cardboard robot around a stylised storage room built entirely
//! from primitive meshes.

mod build;
mod delivery;
mod outdoor;
mod robot;
mod room2;
mod scene;
mod textures;

use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::render::view::NoIndirectDrawing;
use bevy::window::WindowResolution;
use robot::Robot;

/// Where the camera sits relative to the point it looks at.
const CAM_OFFSET: Vec3 = Vec3::new(0.0, 7.2, 17.5);
const CAM_FOCUS: Vec3 = Vec3::new(0.0, 1.2, -0.2);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Little Robot, Big Storeroom".into(),
                resolution: WindowResolution::new(1600, 900),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((textures::TexturesPlugin, scene::ScenePlugin, robot::RobotPlugin, delivery::DeliveryPlugin))
        .add_systems(Startup, (setup_camera, setup_ui))
        .add_systems(PreUpdate, autopilot.after(bevy::input::InputSystems))
        .add_systems(Update, (follow_camera, auto_screenshot))
        .run();
}

#[derive(Component)]
struct MainCamera;

fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.58,
            ..default()
        }),
        Transform::from_translation(CAM_FOCUS + CAM_OFFSET).looking_at(CAM_FOCUS, Vec3::Y),
        Bloom {
            intensity: 0.06,
            ..Bloom::NATURAL
        },
        Msaa::Off,
        ScreenSpaceAmbientOcclusion::default(),
        // far hills fade into the sky, which also hides the edge of the world
        DistanceFog {
            color: outdoor::SKY,
            falloff: FogFalloff::Linear {
                start: 42.0,
                end: 100.0,
            },
            ..default()
        },
        // Bevy 0.20's GPU-driven (indirect) drawing can draw meshes with another
        // mesh's material on some GPUs (bevyengine/bevy#26245): trees came out
        // black and flickered on Metal. Direct drawing avoids it.
        NoIndirectDrawing,
        MainCamera,
    ));
}

fn setup_ui(mut commands: Commands) {
    commands.spawn((
        Text::new("W S: forward, reverse   A D: steer   Space: jump   Shift: boost   F: headlights   R: restart   1 2: delivery runs   3: free roam"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.75)),
        Node {
            position_type: PositionType::Absolute,
            bottom: px(14),
            left: px(16),
            ..default()
        },
    ));
}

/// The camera angle is fixed. Indoors it pans to whichever room the robot is
/// in and drifts a little toward the robot; out in the yard it follows the robot.
fn follow_camera(
    time: Res<Time>,
    robot: Single<&Transform, (With<Robot>, Without<MainCamera>)>,
    mut cam: Single<&mut Transform, With<MainCamera>>,
    mut snapped: Local<bool>,
) {
    let r = robot.translation;
    let focus = if r.x > outdoor::EXIT_X + 0.6 {
        CAM_FOCUS + Vec3::new(r.x, r.y, r.z - 1.0)
    } else {
        let room_x = if r.x > scene::HALF_W + 0.15 {
            scene::ROOM_CENTERS[1]
        } else {
            scene::ROOM_CENTERS[0]
        };
        CAM_FOCUS + Vec3::new(room_x + (r.x - room_x) * 0.2, r.y * 0.3, r.z * 0.12)
    };
    let target = focus + CAM_OFFSET;
    let k = if *snapped { (2.5 * time.delta_secs()).min(1.0) } else { 1.0 };
    *snapped = true;
    cam.translation = cam.translation.lerp(target, k);
}

/// `WAREHOUSE_SCREENSHOT=out.png cargo run` renders some frames, saves one, and quits.
/// `WAREHOUSE_SCREENSHOT_FRAME=n` picks which frame (default 90).
fn auto_screenshot(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(path) = std::env::var("WAREHOUSE_SCREENSHOT") else {
        return;
    };
    let at: u32 = std::env::var("WAREHOUSE_SCREENSHOT_FRAME")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(90);
    *frame += 1;
    if *frame == at {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if *frame == at + 60 {
        exit.write(AppExit::Success);
    }
}

/// `WAREHOUSE_AUTOPILOT` presses keys on a frame schedule so the robot drives by
/// itself (handy for testing). Format: `frame:+Key,frame:-Key,...`, e.g.
/// `10:+D,50:+W,80:-D,90:+Space`. Keys: W A S D Space Shift R.
/// `WAREHOUSE_AUTOPILOT=1` runs a short default route.
/// `WAREHOUSE_GOTO="x,z;x,z;..."` instead steers through a list of waypoints
/// (add `WAREHOUSE_GOTO_BOOST=1` to hold Shift).
fn autopilot(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut frame: Local<u32>,
    mut waypoint: Local<usize>,
    robot: Query<(&Robot, &Transform)>,
) {
    *frame += 1;
    if let Ok(route) = std::env::var("WAREHOUSE_GOTO") {
        let points: Vec<Vec2> = route
            .split(';')
            .filter_map(|p| {
                let (x, z) = p.split_once(',')?;
                Some(Vec2::new(x.trim().parse().ok()?, z.trim().parse().ok()?))
            })
            .collect();
        if let Ok((r, tf)) = robot.single() {
            let p = Vec2::new(tf.translation.x, tf.translation.z);
            while *waypoint < points.len() && p.distance(points[*waypoint]) < 0.8 {
                *waypoint += 1;
            }
            // steer toward the waypoint, and drive once roughly facing it
            let (mut left, mut right, mut go) = (false, false, false);
            if let Some(w) = points.get(*waypoint) {
                let d = *w - p;
                let turn = (d.x.atan2(d.y) - r.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                left = turn > 0.08;
                right = turn < -0.08;
                go = turn.abs() < 0.9;
            }
            let wanted = [
                (KeyCode::KeyA, left),
                (KeyCode::KeyD, right),
                (KeyCode::KeyW, go),
                (KeyCode::ShiftLeft, std::env::var("WAREHOUSE_GOTO_BOOST").is_ok() && go),
            ];
            for (key, down) in wanted {
                if down && *frame > 5 {
                    keys.press(key);
                } else if keys.pressed(key) {
                    keys.release(key);
                }
            }
        }
    }
    if std::env::var("WAREHOUSE_TRACE").is_ok() {
        for (r, tf) in &robot {
            info!(
                "frame {:4} pos ({:6.2}, {:5.2}, {:6.2}) vy {:6.2} grounded {}",
                *frame, tf.translation.x, tf.translation.y, tf.translation.z, r.vy, r.grounded
            );
        }
    }
    let Ok(script) = std::env::var("WAREHOUSE_AUTOPILOT") else {
        return;
    };
    let script = if script == "1" { "10:+W,40:+D,60:-D".to_string() } else { script };
    for step in script.split(',') {
        let Some((f, action)) = step.split_once(':') else { continue };
        if f.trim().parse::<u32>().ok() != Some(*frame) {
            continue;
        }
        let (press, name) = action.split_at(1);
        let key = match name {
            "W" => KeyCode::KeyW,
            "A" => KeyCode::KeyA,
            "S" => KeyCode::KeyS,
            "D" => KeyCode::KeyD,
            "Space" => KeyCode::Space,
            "Shift" => KeyCode::ShiftLeft,
            "R" => KeyCode::KeyR,
            "N" => KeyCode::KeyN,
            "1" => KeyCode::Digit1,
            "2" => KeyCode::Digit2,
            "3" => KeyCode::Digit3,
            _ => continue,
        };
        if press == "+" {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }
}

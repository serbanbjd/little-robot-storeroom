//! Little Robot, Big Storeroom: a tiny Bevy demo.
//!
//! Drive a cardboard robot around a stylised storage room built entirely
//! from primitive meshes.

mod build;
mod delivery;
mod robot;
mod room2;
mod scene;
mod textures;

use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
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
        MainCamera,
    ));
}

fn setup_ui(mut commands: Commands) {
    commands.spawn((
        Text::new("WASD / arrows: drive   Space: jump   Shift: boost   F: headlights   R: restart"),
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

/// The camera angle is fixed. It pans to whichever room the robot is in and
/// drifts a little toward the robot.
fn follow_camera(
    time: Res<Time>,
    robot: Single<&Transform, (With<Robot>, Without<MainCamera>)>,
    mut cam: Single<&mut Transform, With<MainCamera>>,
    mut snapped: Local<bool>,
) {
    let r = robot.translation;
    let room_x = if r.x > scene::HALF_W + 0.15 {
        scene::ROOM_CENTERS[1]
    } else {
        scene::ROOM_CENTERS[0]
    };
    let focus = CAM_FOCUS
        + Vec3::new(room_x + (r.x - room_x) * 0.2, r.y * 0.3, r.z * 0.12);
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
fn autopilot(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut frame: Local<u32>,
    robot: Query<(&Robot, &Transform)>,
) {
    let Ok(script) = std::env::var("WAREHOUSE_AUTOPILOT") else {
        return;
    };
    let script = if script == "1" { "10:+D,50:+W,80:-D".to_string() } else { script };
    *frame += 1;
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
            _ => continue,
        };
        if press == "+" {
            keys.press(key);
        } else {
            keys.release(key);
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
}

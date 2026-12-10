//! Little Robot, Big Storeroom: a tiny Bevy demo.
//!
//! Drive a cardboard robot around a stylised storage room built entirely
//! from primitive meshes.

mod build;
mod robot;
mod scene;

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
        .add_plugins((scene::ScenePlugin, robot::RobotPlugin))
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
        Text::new("WASD / arrows: drive   Shift: boost   F: headlights"),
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

/// The camera angle is fixed; it only drifts a little toward the robot.
fn follow_camera(
    time: Res<Time>,
    robot: Single<&Transform, (With<Robot>, Without<MainCamera>)>,
    mut cam: Single<&mut Transform, With<MainCamera>>,
) {
    let r = robot.translation;
    let focus = CAM_FOCUS + Vec3::new(r.x * 0.2, 0.0, r.z * 0.12);
    let target = focus + CAM_OFFSET;
    let k = (2.5 * time.delta_secs()).min(1.0);
    cam.translation = cam.translation.lerp(target, k);
}

/// `WAREHOUSE_SCREENSHOT=out.png cargo run` renders a few frames, saves one, and quits.
fn auto_screenshot(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(path) = std::env::var("WAREHOUSE_SCREENSHOT") else {
        return;
    };
    *frame += 1;
    if *frame == 90 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if *frame == 150 {
        exit.write(AppExit::Success);
    }
}

/// `WAREHOUSE_AUTOPILOT=1` holds down some keys so the robot drives by itself (handy for testing).
fn autopilot(mut keys: ResMut<ButtonInput<KeyCode>>, mut frame: Local<u32>) {
    if std::env::var("WAREHOUSE_AUTOPILOT").is_err() {
        return;
    }
    *frame += 1;
    match *frame {
        10 => keys.press(KeyCode::KeyD),
        50 => keys.press(KeyCode::KeyW),
        80 => keys.release(KeyCode::KeyD),
        _ => {}
    }
}

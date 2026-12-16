//! Little Robot, Big Storeroom: a tiny Bevy demo.
//!
//! Drive a cardboard robot around a stylised storage room built entirely
//! from primitive meshes.

mod build;
mod delivery;
mod depot;
mod outdoor;
mod players;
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
        .add_plugins((textures::TexturesPlugin, scene::ScenePlugin, robot::RobotPlugin, players::PlayersPlugin, delivery::DeliveryPlugin, depot::DepotPlugin))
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
        Text::new(players::hint_text(&players::Seats::default())),
        players::HintText,
        TextFont {
            font_size: FontSize::Px(16.0),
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

/// Where one robot would like the camera to look. Indoors that is the room
/// it is in, nudged a little toward the robot; out in the yard it is the robot.
fn robot_focus(r: Vec3) -> Vec3 {
    if r.x > outdoor::EXIT_X + 0.6 {
        Vec3::new(r.x, r.y, r.z - 1.0)
    } else {
        let room_x = if r.x > scene::HALF_W + 0.15 {
            scene::ROOM_CENTERS[1]
        } else {
            scene::ROOM_CENTERS[0]
        };
        Vec3::new(room_x + (r.x - room_x) * 0.2, r.y * 0.3, r.z * 0.12)
    }
}

/// The camera angle is fixed. Everyone shares one camera: it looks at the
/// middle of the robots and backs away, as far as it needs to, to keep them
/// all in the picture.
fn follow_camera(
    time: Res<Time>,
    robots: Query<&Transform, (With<Robot>, Without<MainCamera>)>,
    cam: Single<(&mut Transform, &mut DistanceFog), With<MainCamera>>,
    mut snapped: Local<bool>,
) {
    let (mut cam, mut fog) = cam.into_inner();
    let count = robots.iter().count();
    if count == 0 {
        return;
    }
    let focus = robots.iter().map(|t| robot_focus(t.translation)).sum::<Vec3>() / count as f32;
    // how far apart the robots are, left to right and front to back
    let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
    for t in &robots {
        min = min.min(t.translation);
        max = max.max(t.translation);
    }
    let half = (max - min) / 2.0;
    // Pull back until the robot nearest the camera clears the bottom of the
    // screen, and the view is wide enough at that robot's distance.
    let deep = (half.z + 3.5) / 8.6;
    let wide = ((half.x + 2.0) / 0.53 + 0.92 * half.z) / CAM_OFFSET.length();
    let zoom = deep.max(wide).max(1.0);

    let target = CAM_FOCUS + focus + CAM_OFFSET * zoom;
    let k = if *snapped { (2.5 * time.delta_secs()).min(1.0) } else { 1.0 };
    *snapped = true;
    cam.translation = cam.translation.lerp(target, k);
    // push the fog back by as much as the camera has pulled back
    let pulled = (cam.translation - CAM_FOCUS - focus).length() / CAM_OFFSET.length();
    fog.falloff = FogFalloff::Linear {
        start: 42.0 * pulled.max(1.0),
        end: 100.0 * pulled.max(1.0),
    };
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
/// `10:+D,50:+W,80:-D,90:+Space`. Keys: W A S D Space Shift R N 1 2 3 4, for
/// player two Up Down Left Right RShift Enter Backspace, and for player three
/// I J K L U O P.
/// `WAREHOUSE_AUTOPILOT=1` runs a short default route.
/// `WAREHOUSE_GOTO="x,z;x,z;..."` instead steers player one through a list of
/// waypoints, and `WAREHOUSE_GOTO2`, `3` and `4` do the same for the other
/// players (add `WAREHOUSE_GOTO_BOOST=1` to hold boost). A waypoint can be
/// followed by `@seconds` to wait there, e.g. `10.4,-2.9@2`.
fn autopilot(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut frame: Local<u32>,
    mut waypoint: Local<[usize; 4]>,
    mut waited: Local<[f32; 4]>,
    time: Res<Time>,
    robot: Query<(&players::Player, &Robot, &Transform)>,
) {
    *frame += 1;
    let routes = [
        ("WAREHOUSE_GOTO", [KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyW, KeyCode::ShiftLeft]),
        ("WAREHOUSE_GOTO2", [KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::ArrowUp, KeyCode::Enter]),
        ("WAREHOUSE_GOTO3", [KeyCode::KeyJ, KeyCode::KeyL, KeyCode::KeyI, KeyCode::KeyO]),
        ("WAREHOUSE_GOTO4", [KeyCode::Numpad4, KeyCode::Numpad6, KeyCode::Numpad8, KeyCode::NumpadAdd]),
    ];
    for (id, (var, [key_left, key_right, key_go, key_boost])) in routes.into_iter().enumerate() {
        let Ok(route) = std::env::var(var) else { continue };
        let points: Vec<(Vec2, f32)> = route
            .split(';')
            .filter_map(|p| {
                let (p, wait) = p.split_once('@').unwrap_or((p, "0"));
                let (x, z) = p.split_once(',')?;
                Some((Vec2::new(x.trim().parse().ok()?, z.trim().parse().ok()?), wait.trim().parse().ok()?))
            })
            .collect();
        let Some((_, r, tf)) = robot.iter().find(|(p, ..)| p.id as usize == id) else { continue };
        let waypoint = &mut waypoint[id];
        let p = Vec2::new(tf.translation.x, tf.translation.z);
        while *waypoint < points.len() && p.distance(points[*waypoint].0) < 0.8 {
            // reached: wait here if asked to, then move on
            waited[id] += time.delta_secs().min(0.05);
            if waited[id] < points[*waypoint].1 {
                break;
            }
            waited[id] = 0.0;
            *waypoint += 1;
        }
        // steer toward the waypoint, and drive once roughly facing it
        let (mut left, mut right, mut go) = (false, false, false);
        if let Some((w, _)) = points.get(*waypoint).filter(|(w, _)| p.distance(*w) >= 0.8) {
            let d = *w - p;
            let turn = (d.x.atan2(d.y) - r.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            left = turn > 0.08;
            right = turn < -0.08;
            go = turn.abs() < 0.9;
        }
        let wanted = [
            (key_left, left),
            (key_right, right),
            (key_go, go),
            (key_boost, std::env::var("WAREHOUSE_GOTO_BOOST").is_ok() && go),
        ];
        for (key, down) in wanted {
            if down && *frame > 5 {
                keys.press(key);
            } else if keys.pressed(key) {
                keys.release(key);
            }
        }
    }
    if std::env::var("WAREHOUSE_TRACE").is_ok() {
        for (p, r, tf) in &robot {
            info!(
                "frame {:4} p{} pos ({:6.2}, {:5.2}, {:6.2}) vy {:6.2} grounded {}",
                *frame, p.id + 1, tf.translation.x, tf.translation.y, tf.translation.z, r.vy, r.grounded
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
            "4" => KeyCode::Digit4,
            "I" => KeyCode::KeyI,
            "J" => KeyCode::KeyJ,
            "K" => KeyCode::KeyK,
            "L" => KeyCode::KeyL,
            "U" => KeyCode::KeyU,
            "O" => KeyCode::KeyO,
            "P" => KeyCode::KeyP,
            "Up" => KeyCode::ArrowUp,
            "Down" => KeyCode::ArrowDown,
            "Left" => KeyCode::ArrowLeft,
            "Right" => KeyCode::ArrowRight,
            "RShift" => KeyCode::ShiftRight,
            "Enter" => KeyCode::Enter,
            "Backspace" => KeyCode::Backspace,
            _ => continue,
        };
        if press == "+" {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }
}

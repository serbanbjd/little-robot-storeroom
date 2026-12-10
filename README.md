# Little Robot, Big Storeroom

A small [Bevy](https://bevy.org) 0.20 demo: drive a little cardboard robot around a
stylised, cut-away storage room. Everything in the scene (walls, shelves, pallets,
boxes, the control desk, the giant screws, push pins and binder clip) is built from
primitive meshes in code. There are no external assets.

![Screenshot](docs/screenshot.png)

## Run it

You need Rust 1.97.1 or newer (`rustup update stable`).

```sh
cargo run --release
```

The first build compiles Bevy and takes a few minutes. Later builds are quick.

On Linux you may need the usual Bevy system packages, e.g. on Ubuntu:
`sudo apt install libasound2-dev libudev-dev libxkbcommon-x11-0 pkg-config`.

## Controls

| Key | Action |
| --- | --- |
| W A S D / arrow keys | Drive |
| Left Shift | Boost |
| F | Toggle headlights |

Drive into the screws, push pins and binder clip to shove them around. The camera
angle is fixed and drifts gently to follow the robot.

## Project layout

- `src/main.rs`: app setup, camera, UI hint, screenshot helper
- `src/scene.rs`: the room, props and lighting
- `src/robot.rs`: the robot, driving, collisions and prop pushing
- `src/build.rs`: helpers for building things from primitives (rounded boxes, arches, pallets)

## Handy environment variables

- `WAREHOUSE_SCREENSHOT=out.png` renders ~90 frames, saves a screenshot and exits.
- `WAREHOUSE_AUTOPILOT=1` makes the robot drive by itself for a few seconds.

# Little Robot, Big Storeroom

A small [Bevy](https://bevy.org) 0.20 demo: drive a little cardboard robot around a
stylised, cut-away storage room, then through a doorway into a loading bay with a
ramp, a raised platform to fall off, and crates to jump onto. Everything in the
scene is built from primitive meshes in code. There are no external assets.

![The storeroom](docs/screenshot.png)

![Driving off the platform in the loading bay](docs/room2-fall.png)

## The game: Delivery Run 1

Grab the parcel from the glowing pad in the storeroom, carry it through the doorway
and up the ramp, and drop it on the pad on the loading-bay platform. The clock starts
when you first move and you have 35 seconds. Finish in under 12 s for three stars
(18 s for two). Press R at any time to start over; your best time is kept while the
game is open.

![A delivered parcel](docs/delivered.png)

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
| Space | Jump |
| Left Shift | Boost |
| F | Toggle headlights |
| R | Restart the run |

Drive into the screws, push pins and binder clip to shove them around. Head through
the doorway on the right wall to reach the loading bay: drive up the ramp, roll off
the edge of the platform, or hop onto the crates (the low one first). The camera
angle is fixed; it pans to whichever room the robot is in.

## Textures

The textures (floor tiles, painted wall panels, cardboard, wood grain, brushed and
diamond-plate metal) are drawn in code when the game starts, in `src/textures.rs`,
so there are still no image files. Each one is a light greyscale pattern that a
material multiplies by its colour, and `uv_transform` makes it repeat across big
surfaces. To use an image file instead, put it in `assets/` and load it with
`asset_server.load("my_texture.png")` as the material's `base_color_texture`.

## Physics

The robot uses a small hand-rolled physics model rather than a physics engine:
gravity, a height map of walkable surfaces (floor, ramp, platform, crates), ledges
taller than a small step act as walls, the body tilts to follow slopes, leans over
an edge in proportion to how much of it is unsupported (pivoting on the supported
wheels) and tips off once its centre passes the edge, dips its
nose while falling, and squashes (with a small bounce on hard landings) when it
lands.

## Project layout

- `src/main.rs`: app setup, camera, UI hint, screenshot helper
- `src/scene.rs`: the first room, props and lighting
- `src/room2.rs`: the loading bay (ramp, platform, crates)
- `src/delivery.rs`: the delivery run (parcel, pads, clock, HUD, win and restart)
- `src/robot.rs`: the robot, driving, jumping, falling, collisions and prop pushing
- `src/textures.rs`: textures generated at startup
- `src/build.rs`: helpers for building things from primitives, plus the obstacle and ground-height data

## Handy environment variables

- `WAREHOUSE_SCREENSHOT=out.png` renders ~90 frames, saves a screenshot and exits
  (`WAREHOUSE_SCREENSHOT_FRAME=n` picks the frame).
- `WAREHOUSE_START=x,z` sets where the robot starts, e.g. `11,-2.7` is at the foot of the ramp.
- `WAREHOUSE_AUTOPILOT` presses keys on a frame schedule, e.g.
  `5:+D,90:+S,90:-D,140:+Space` (`=1` runs a short default route).
  Add `WAREHOUSE_TRACE=1` to log the robot's position every frame.
- `WAREHOUSE_TIME_LIMIT=n` changes the delivery time limit (seconds).

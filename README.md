# Little Robot, Big Storeroom

A small [Bevy](https://bevy.org) 0.20 demo: drive a little cardboard robot around a
stylised, cut-away storage room, then through a doorway into a loading bay with a
ramp, a raised platform to fall off, and crates to jump onto. A big door in the
loading bay leads outside to a small open world: a fenced yard of rolling hills,
dirt paths, a pond and woodland that the robot can roam freely. Everything in the
scene is built from primitive meshes in code. There are no external assets.

![The storeroom](docs/screenshot.png)

![Driving off the platform in the loading bay](docs/room2-fall.png)

![Out in the yard](docs/yard.png)

## The game: delivery runs

**Run 1 (key 1).** Grab the parcel from the glowing pad in the storeroom, carry it
through the doorway and up the ramp, and drop it on the pad on the loading-bay
platform. You have 35 seconds. Finish in under 12 s for three stars (18 s for two).

![A delivered parcel](docs/delivered.png)

**Run 2 (key 2).** Grab the parcel by the loading-bay door, head outside and follow
the dirt path up the hill to the red mailbox. You have 50 seconds. Finish in under
16 s for three stars (24 s for two).

![The mailbox on the hill](docs/mailbox.png)

**Free roam (key 3).** No clock and no parcel: just explore.

The clock starts when you first move. Press R at any time to start the run over,
and N after a delivery to move on to the next one. Best times are kept while the
game is open.

## Two players

A second player can drop in at any time, on the same screen:

- **Enter** joins on the arrow keys (two players on one keyboard).
- **Start** on a controller joins with that controller.

Player two's robot is blue and lands beside player one. Backspace (or Select on
the controller) takes player two out again.

The delivery runs become co-op. There is one parcel and one clock: either robot
can grab the parcel and either can deliver it. Bump into the robot carrying the
parcel and it hops across to you, so you can run it as a relay (one robot waits at
the top of the ramp, or out in the yard). The robots are solid to each other.

![Two robots in the storeroom](docs/coop.png)

Everyone shares one camera. It looks at the middle of the robots and pulls back
as far as it needs to keep both in view.

## The yard

The yard is about 77 by 70 metres, fenced all round. You can drive anywhere in it:

- The ground is a height grid (`src/outdoor.rs`). The mesh and the robot's physics
  read the same grid, so the wheels sit exactly on the hills.
- Hills slow the robot on the way up and speed it up on the way down. The dirt
  paths are 20% faster than grass.
- Trees and rocks are solid. Bushes, flowers and grass are not. The flat grey
  stepping stones can be jumped onto, and the pond is shallow enough to drive through:
  the robot makes a splash going in and leaves ripples behind it.
- The camera follows the robot outside. Trees that would hide the robot turn
  see-through until it has passed.
- Distance fog fades the far hills into the sky and hides the edge of the world.

![The pond](docs/pond.png)

## Run it

You need Rust 1.97.1 or newer (`rustup update stable`).

```sh
cargo run --release
```

The first build compiles Bevy and takes a few minutes. Later builds are quick.

On Linux you may need the usual Bevy system packages, e.g. on Ubuntu:
`sudo apt install libasound2-dev libudev-dev libxkbcommon-x11-0 pkg-config`.

## Controls

| Action | Player 1 | Player 2, keyboard | Controller |
| --- | --- | --- | --- |
| Drive forward | W | Up | Right trigger, or stick / d-pad up |
| Reverse | S | Down | Left trigger, or stick / d-pad down |
| Steer (also turns on the spot; flips in reverse, like a car) | A D | Left Right | Left stick or d-pad |
| Jump | Space | Right Shift | A (bottom button) |
| Boost | Left Shift | Enter | X (left button) or a bumper |
| Toggle headlights | F | / | Y (top button) |
| Join / leave | | Enter / Backspace | Start / Select |

While playing alone, player one can also use the arrow keys (Right Shift jumps)
or a controller.

| Key | Action |
| --- | --- |
| R | Restart the run |
| N | Next run (after a delivery) |
| 1 / 2 | Start delivery run 1 / 2 |
| 3 | Free roam |

Drive into the screws, push pins and binder clip to shove them around. Head through
the doorway on the right wall to reach the loading bay: drive up the ramp, roll off
the edge of the platform, or hop onto the crates (the low one first). The camera
angle is fixed; it pans to whichever room the robot is in, and follows the robot
out in the yard.

## Textures

The textures (floor tiles, painted wall panels, cardboard, wood grain, brushed and
diamond-plate metal) are drawn in code when the game starts, in `src/textures.rs`,
so there are still no image files. Each one is a light greyscale pattern that a
material multiplies by its colour, and `uv_transform` makes it repeat across big
surfaces. To use an image file instead, put it in `assets/` and load it with
`asset_server.load("my_texture.png")` as the material's `base_color_texture`.

## Physics

The robot uses a small hand-rolled physics model rather than a physics engine:
gravity, a height map of walkable surfaces (floor, ramp, platform, crates, and the
terrain outdoors), ledges
taller than a small step act as walls, the body tilts to follow slopes, leans over
an edge in proportion to how much of it is unsupported (pivoting on the supported
wheels) and tips off once its centre passes the edge, dips its
nose while falling, and squashes (with a small bounce on hard landings) when it
lands.

## Project layout

- `src/main.rs`: app setup, camera, UI hint, screenshot helper
- `src/scene.rs`: the first room, props and lighting
- `src/room2.rs`: the loading bay (ramp, platform, crates)
- `src/outdoor.rs`: the yard (terrain, paths, pond, trees, rocks, fence, the door outside)
- `src/delivery.rs`: the delivery runs and free roam (parcel, pads, clock, HUD, win and restart)
- `src/players.rs`: who is playing: joining and leaving, and turning keys and controllers
  into each player's `PlayerInput` (the only thing the driving code reads, which is
  what online play would send over the network later)
- `src/robot.rs`: the robots, driving, jumping, falling, collisions and prop pushing
- `src/textures.rs`: textures generated at startup
- `src/build.rs`: helpers for building things from primitives, plus the obstacle and ground-height data

## Handy environment variables

- `WAREHOUSE_SCREENSHOT=out.png` renders ~90 frames, saves a screenshot and exits
  (`WAREHOUSE_SCREENSHOT_FRAME=n` picks the frame).
- `WAREHOUSE_START=x,z` sets where the robot starts, e.g. `11,-2.7` is at the foot of the ramp.
- `WAREHOUSE_AUTOPILOT` presses keys on a frame schedule, e.g.
  `5:+W,40:+D,60:-D,140:+Space` (`=1` runs a short default route).
  Add `WAREHOUSE_TRACE=1` to log the robot's position every frame.
- `WAREHOUSE_GOTO="x,z;x,z;..."` drives through a list of waypoints instead
  (`WAREHOUSE_GOTO_BOOST=1` holds Shift), e.g. run 2 end to end:
  `WAREHOUSE_RUN=2 WAREHOUSE_GOTO="19.6,2.6;30,2.6;38,4;48,0;58,-6;68,-10;78,-13;84,-13.7"`.
- `WAREHOUSE_PLAYERS=2` starts with player two in the game on the arrow keys.
  `WAREHOUSE_GOTO2` is `WAREHOUSE_GOTO` for player two, and the autopilot also knows
  the keys `Up Down Left Right RShift Enter Backspace`. A relay on run 2:
  `WAREHOUSE_PLAYERS=2 WAREHOUSE_RUN=2 WAREHOUSE_GOTO="19.6,2.6" WAREHOUSE_GOTO2="19.6,2.6;30,2.6;38,4;48,0;58,-6;68,-10;78,-13;84,-13.7"`.
- `WAREHOUSE_RUN=2` starts on delivery run 2 (`3` for free roam).
- `WAREHOUSE_TIME_LIMIT=n` changes the delivery time limit (seconds).

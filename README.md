# City-Swinging

A small 3D Spider-Man-style movement prototype built with **Rust** and **Bevy 0.15**. The focus is on getting around a simple city using momentum, web swinging, wall movement, and charged jumps. Made the old-fashioned way, by communicating with free LLM's through web interfaces rather than letting them work agentically. Amazing!

## Inspiration

Inspired by [*Spider-Man 2*](https://en.wikipedia.org/wiki/Spider-Man_2_(2004_video_game)) (2004) fluid traversal through a city. This project is a compact prototype rather than a true recreation: it experiments with the feel of web-based movement, building-to-building traversal, wall-running, and wall-crawling.

## Current scope

- A procedurally arranged city of box-shaped buildings, with randomized sizes and heights.
- A third-person player character with a simple articulated humanoid rig.
- Web swinging with rope constraints and wrapping around building edges.
- Wall-running and wall-crawling.
- Sprinting, swing boosting, and charged jumping.
- A day/night lighting cycle and moving clouds.
- A follow camera, on-screen control hints, and a visualized web line.

## Project overview

The project is currently organized as a single Rust source file: `src/main.rs`.

It uses Bevy's ECS structure:

- **Resources** hold shared world data, including the building collision bounds, input bindings, and day/night cycle state.
- **Components** store per-entity data for the player, camera, clouds, lights, HUD, and character rig.
- **Startup systems** create the city, clouds, player, UI, and cursor setup.
- **Update systems** handle input/camera look, lighting and clouds, player movement, character animation, camera follow, web rendering, and HUD updates.

Movement and collision are handled directly in the player movement logic. Buildings are represented by axis-aligned bounding boxes (AABBs), which are used for collision checks, wall contact, swing-anchor searches, and web-rope obstruction/wrapping.

## Controls

| Action | Keyboard | Gamepad |
|---|---|---|
| Move | WASD | Left stick |
| Look | Mouse | Right stick |
| Jump / charge jump | Space | A / South button |
| Attach or reattach web | E | RT |
| Climb / wall-run | Q | B / East button |
| Sprint / swing boost | Left or Right Shift | LT |
| Drop from wall | C | — |
| Release cursor | Esc | Start |

Hold the jump button to charge a jump, then release to launch. On a gamepad, LT is used for sprinting and swing boost; RT is used for web actions. The exact feel and behavior of movement are still being tuned.

## Requirements

- A working Rust toolchain (including Cargo).
- A graphics-capable system supported by Bevy 0.15.

## Run

From the project root, where `Cargo.toml` is located:

```bash
cargo run
```

Cargo will download and build the required dependencies the first time. If you are setting up the project from the source file alone, make sure the manifest includes Bevy 0.15 and `rand` before running. Hope you've got a few gigabytes!

## Planned improvements

- **Movement polish:** further reduce jitter, improve acceleration and braking, and make transitions between ground, air, walls, and swinging feel seamless.
- **More convincing web traversal:** improve anchor selection, rope behavior, release momentum, and the horizontal web-tug mechanic.
- **Better city collision and geometry:** support more varied building shapes, rooftops, ledges, and reliable edge detection.
- **More complete character animation:** add smoother locomotion, climbing, swinging, landing, and jump animations.
- **World detail and performance:** add streets, landmarks, materials, environmental effects, and optimize larger city layouts.
- **Gameplay structure:** add objectives or traversal challenges, checkpoints, and basic progression.

## Project status

This is an in-progress movement sandbox. Mechanics, controls, and presentation may change as the prototype develops.
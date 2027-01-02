# loom, a 3D engine

A generic 3D engine in Rust: perspective cameras, meshes, streamed terrain, lighting, ambient occlusion and bloom.

> **Experimental.** loom has no release yet, and comes with no promise of support. Issues are welcome; pull
> requests are by invitation. See [Contributing](#contributing).

## Goals

- A generic, public 3D engine in its own repo, usable by any game.
- Perspective cameras, meshes, streamed terrain, lighting, ambient occlusion and bloom.
- Deterministic and headless-first: a game runs its whole world without a window, gets the same state hash
  from the same seed and input log on one platform and binary, and is tested by running it.

## Non-goals

- It knows nothing about any character format: none appears in its code, history or names.
- No game or app content.
- No simulation of its own: no world loop, clock, rules or recipes. loom-physics's world, and loom-core's navigation,
  steering, transport and production primitives, are pieces a game calls from its own systems, with its own data.
- The adapter from a character format to loom lives in a separate repo, not here.

## Crates

| Crate | What |
|---|---|
| [`loom-core`](docs/architecture/crates/loom-core.md) | ticks, ids, the canonical state hash, the state registry, the input log and save header, the single-threaded schedule runner; caller-driven navigation, steering, transport and production primitives |
| [`loom-streams`](docs/architecture/crates/loom-streams.md) | the run's seed and its random streams, one a name; `loom-core` re-exports them |
| [`loom-procgen`](docs/architecture/crates/loom-procgen.md) | terrain, chunk meshes, soft-part meshes, meshes baked from a signed distance field, a fibre texture and a sky, as plain data from a seed and a recipe |
| [`loom-physics`](docs/architecture/crates/loom-physics.md) | rigid pieces that fall, stack, roll and are pushed, stuffed things that give and spring back, bendy things that swing, cloth that hangs and folds, drops that burst, run and drip, and a cup or a pan of water, stepped by the caller, saved and replayed bit for bit |
| [`loom-solid`](docs/architecture/crates/loom-solid.md) | solids in millimetres with an exact skin: blocks, bars, and outlines pulled along or spun round an axis, as triangles and as a file for a 3D printer |
| [`loom-audio`](docs/architecture/crates/loom-audio.md) | a pull-based stereo mixer: clips and procedural sounds, placed in space, on buses with fades; a sound for any touch, from its two materials |
| [`loom-render`](docs/architecture/crates/loom-render.md) | the GPU through `wgpu`: meshes, materials, a scene of draws, fixed passes, to a window, a web page's canvas or an image |
| [`loom-film`](docs/architecture/crates/loom-film.md) | a list of shots to a video with sound: the frames, the mixed sound, a storyboard, a lossless master with the record to make it again, and the arguments for `ffmpeg` |
| [`loom-trace`](docs/architecture/crates/loom-trace.md) | the GPU's ray hardware, for the final frames of a film; no game, app or page builds it |
| [`loom-rays`](docs/architecture/crates/loom-rays.md) | traced light in a game's live frame, where the player's GPU has ray hardware: the sun's shadow, of fibres too; no web page or iOS app builds it |
| [`loom-brush`](docs/architecture/crates/loom-brush.md) | stock shapes and surfaces made by code, gathered and drawn in batches: blocks, stones, plants, wood, cloth |
| [`loom-play`](docs/architecture/crates/loom-play.md) | for a game's tests and tools: an agent or a CI plays it without a window, replays a log, looks for faults by chance and takes pictures |
| [`loom-app`](docs/architecture/crates/loom-app.md) | the window, or a web page's canvas, and its event loop through `winit`, the tick pacer, input actions |

## Docs

- [How the crates fit together, and their rules](docs/architecture/crate-rules.md)
- [The determinism promise, rule by rule](docs/architecture/determinism.md)
- [Each crate's doc, one file a crate](docs/architecture/crates/)
- [Decisions](docs/DECISIONS.md), starting with [001, the foundation](docs/decisions/001-foundation.md)
- [Working in this repo](.agents/instructions.md)

## Build and check

```console
$ cargo test --workspace --locked
$ cargo xtask check          # every gate CI runs, the same command
```

`mise.toml` pins the toolchain: Rust 1.100.

## Contributing

Issues are welcome: bug reports, questions and ideas. Pull requests are by invitation; open an issue
first.

## Licence

loom is dual-licensed under the [MIT licence](LICENSE-MIT) or the [Apache licence, version 2.0](LICENSE-APACHE),
at your option. You may use, copy and change it under either one; the Apache licence adds an explicit patent
grant. Unless you say otherwise, any contribution you submit for inclusion is licensed under both, as above,
with no further terms.

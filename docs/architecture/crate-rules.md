# Crates

## Who may depend on whom

```mermaid
flowchart TD
    app[loom-app] --> render[loom-render]
    ui[loom-ui] --> render
    film[loom-film] --> render
    film --> audio[loom-audio]
    brush[loom-brush] --> render
    brush --> procgen
    brush --> core
    render --> core[loom-core]
    procgen[loom-procgen] --> streams[loom-streams]
    audio --> streams
    core --> streams
    game[a game] -.-> app
    game -.-> render
    game -.-> procgen
    game -.-> audio
    game -.-> physics[loom-physics]
    game -.-> solid[loom-solid]
    game -.-> ui
    game -.-> film
    game -.-> brush
    game -.-> core
    filmproject[a film project] -.-> trace[loom-trace]
    trace --> render
    game -.-> rays[loom-rays]
    rays --> render
    tools[a game's tests and tools] -.-> play[loom-play]
    play --> render
    play --> core
```

An arrow is "may depend on"; no arrow, no dependency. `loom-render` knows no terrain and `loom-procgen` knows
no GPU: `loom-brush` names both, to turn made shapes and textures into draws, and so may a game or a test
(`.drover/arch.toml` bans `loom_procgen` in the other crates' source). No loom crate depends on `loom-brush`, so a game
that does not name it does not build it. No arrow points from loom to a game: `deny.toml` allows no git source.
`loom-core` re-exports all of `loom-streams`, so a game need not name it. `loom-procgen` and `loom-audio` name
`loom-streams` and not `loom-core`, so cargo checks them beside `loom-core` and not after it.
`xtask` links no workspace crate; it starts `cargo` and gatekeeper as processes.

`loom-audio` mixes sound and plays it through the default output device on macOS, Windows and iOS, and on Linux when
asked (`../decisions/006-audio-output-dependency.md`, `../decisions/007-ios-and-linux-devices.md`); the mixer itself knows no device.
`loom-physics` depends on no loom crate and none depends on it, so a game that does not name it does not build it
(`../decisions/009-physics.md`).
`loom-solid` makes exact solids for a 3D printer (`../decisions/028-solid-shapes.md`). It too depends on no loom crate and none depends on it.
`loom-film` turns shots into a video with sound and starts no process itself (`../decisions/010-film.md`). Its example
names `loom-procgen` for its shapes, as a game does.
`loom-trace` traces a film's light on the GPU's ray hardware (`../decisions/011-ray-tracing.md`). The crate names `loom-render`,
for the scene, the materials and the camera a shot is written in, and no other loom crate; no loom crate may ever name it (R11).
Its examples name `loom-film`, as a film project does, and `loom-streams` for their chances. The proof scene in
`examples/wool/proof` also names `loom-physics`, `loom-audio`, `loom-procgen` and `loom-app`, as a film project that uses the whole toolbox does.
`loom-play` lets an agent or a CI play a game without a window, look at it and get its faults reported
(`../decisions/026-play-testing.md`). Only a game's tests and tools name it, so its playable build does not build it, and no loom crate may
depend on it, not even in its tests (R12).
`loom-rays` traces light in a game's live frame (`../decisions/027-live-rays.md`). It names `loom-render` and no other loom crate, and no loom crate
may ever name it (R13), so a game that does not name it does not build it. Its example also names `loom-core` and `loom-procgen`, for its shapes,
and `loom-app`, for its window.
`loom-ui`, the in-game UI, came with its decision (`../decisions/005-ui-dependencies.md`). A crate in the graph is created by the first change
that needs it, and its doc file with it, never before. Its rules below hold from the day it exists.

## The rules and their enforcers

Rule numbers are given once and never reused; a gap is a rule that does not apply to this repo.

| # | Rule | Enforcer |
|---|---|---|
| R4 | `loom-streams` depends on no other workspace crate, and `loom-core` on `loom-streams` alone | the graph test; fixtures `streams-uses-core`, `core-uses-procgen`, `core-may-use-procgen` |
| R5 | `#![forbid(unsafe_code)]` in every crate root | the graph test reads each `loom-*` crate root for the attribute, fixture `forbid-missing`; `unsafe_code = "forbid"` workspace-wide (`Cargo.toml`, gatekeeper's `rust/bans`). `loom-render` lifts it, to `#![deny(unsafe_code)]`: the graph test's `R5_LIFTED` table and gatekeeper's `[rust] unsafe_crates` name it alike, and `rust/bans` fails each of its `unsafe` blocks without a `// SAFETY:` line. `loom-trace`, the film-only path tracer, is the second crate that lifts this rule, to `#![deny(unsafe_code)]`. It holds exactly one `unsafe` block: the call to `wgpu::ExperimentalFeatures::enabled()`. Its `// SAFETY:` line says that experimental features may hold bugs that cause undefined behaviour, and that we report any we find. The graph test counts it in every file of the crate's folder, whatever its name; fixtures `trace-unsafe-twice`, `trace-unsafe-other`, `trace-unsafe-in-target`. It refuses what brings in code from outside that folder: the word `include`, a `path` attribute however it is spelled, and a target whose source lies elsewhere; fixtures `trace-includes-outside`, `trace-path-outside`, `trace-root-outside`. A macro could build that attribute out of pieces, so with a `macro_rules` in the crate the bare word `path` is refused too (`xtask/tests/xtask/path_attribute.rs`). `loom-rays`, traced light for live frames, is the third crate that lifts this rule, to `#![deny(unsafe_code)]`. It holds exactly one `unsafe` block: the call to `wgpu::ExperimentalFeatures::enabled()`. Its `// SAFETY:` line says that experimental features may hold bugs that cause undefined behaviour, that a game accepts this for its players by asking for rays, and that we report any we find. The graph test holds it to all that it holds `loom-trace` to; the same fixtures, as `rays-*`. `loom-app` is the fourth crate that lifts this rule, to `#![deny(unsafe_code)]`. It holds exactly one `unsafe` block, for iOS alone: it reads the view from winit's window handle, to give the window its scene. The graph test counts it in every file of the crate's folder, checks that it lies in `src/scene.rs` behind `#[cfg(target_os = "ios")]`, and refuses `include`, a `path` attribute in `src/`, a target outside its folder, or a non-library target without `#![forbid(unsafe_code)]`; fixtures `app-unsafe-twice`, `app-unsafe-other`, `app-unsafe-in-target`, `app-unsafe-not-ios`, `app-includes-outside`, `app-path-outside`, `app-root-outside` |
| R6 | No crate depends on `bevy_ecs`; `glam` with `libm` | the graph test: `bevy_ecs` is in no manifest of a crate here, optional or not, and nowhere in the resolved graph; fixtures `core-uses-ecs`, `core-may-use-ecs`, `ecs-through-another`, `ecs-may-come-through-another`. `glam` on its resolved features; fixtures `glam-without-libm`, `glam-may-come-without-libm`, `glam-with-libm-by-a-feature` |
| R7 | A source file is at most 600 lines | `.drover/arch.toml` `[[size]]` on `crates/*/src/**/*.rs` and `xtask/src/**/*.rs` |
| R10 | Only binaries touch files: no `std::fs` in a library | `.drover/arch.toml` `[[ban]]` of `std::fs` in `crates/*/src/**` |
| R11 | No other crate in this repo depends on `loom-trace`, and it does not compile for the web or for iOS. Only a film project names it. | the graph test, on every dependency a manifest declares, optional ones too; fixtures `film-uses-trace`, `film-may-use-trace`. `ci/films-only` builds the crate for the web and for iOS and sees each refused; fixtures `trace-everywhere`, `trace-on-ios` |
| R12 | No crate in this repo depends on `loom-play`. Only the tests and tools of a game name it. | the graph test, on every dependency a manifest declares, those of tests and optional ones too; fixtures `app-uses-play`, `app-may-use-play`, `app-tests-with-play` |
| R13 | No other crate in this repo depends on `loom-rays`, and it does not compile for the web or for iOS. Only a game names it. It turns ray queries on only when the game asks for them, and only on a GPU that shows a sign of ray hardware; on any other it opens the same device as `loom-render` does, without them. | the graph test, on every dependency a manifest declares, optional ones too; fixtures `film-uses-rays`, `film-may-use-rays`. `ci/films-only` builds the crate for the web and for iOS and sees each refused; fixtures `rays-everywhere`, `rays-on-ios`. The tests in `crates/loom-rays/src/open/tests.rs` ask for a device on made-up GPUs: one without the sign, or a game that does not ask, gets no experimental feature |

**The graph test** is `xtask/tests/xtask/crate_rules.rs`. It reads `cargo metadata --locked` twice, with the default
features and with every feature on, so that an optional dependency is seen with all it brings. It walks each resolved
graph, and for R6, R11, R12, R13 and D10 the declared dependencies, and checks R4, R5, R6, R11, R12 and R13, and D10 of `determinism.md`. Each rule is proven by a tiny workspace under
`xtask/tests/fixtures/crate-rules/` that must fail it and nothing else, and `clean` must pass. It runs in
`local/test` on every pull request. A text search cannot see a dependency or a feature that arrives through
another crate; the resolved graph can.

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
    game -.-> ui
    game -.-> film
    game -.-> brush
    game -.-> core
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
`loom-film` turns shots into a video with sound and starts no process itself (`../decisions/010-film.md`). Its example
names `loom-procgen` for its shapes, as a game does.
`loom-ui`, the in-game UI, came with its decision (`../decisions/005-ui-dependencies.md`). A crate in the graph is created by the first change
that needs it, and its doc file with it, never before. Its rules below hold from the day it exists.

## The rules and their enforcers

Rule numbers are given once and never reused; a gap is a rule that does not apply to this repo.

| # | Rule | Enforcer |
|---|---|---|
| R4 | `loom-streams` depends on no other workspace crate, and `loom-core` on `loom-streams` alone | the graph test; fixtures `streams-uses-core`, `core-uses-procgen` |
| R5 | `#![forbid(unsafe_code)]` in every crate root | the graph test reads each `loom-*` crate root for the attribute, fixture `forbid-missing`; `unsafe_code = "forbid"` workspace-wide (`Cargo.toml`, gatekeeper's `rust/bans`). `loom-render` is the one crate that lifts it, to `#![deny(unsafe_code)]`: the graph test's `R5_LIFTED` table and gatekeeper's `[rust] unsafe_crates` name it alike, and `rust/bans` fails each of its `unsafe` blocks without a `// SAFETY:` line |
| R6 | `bevy_ecs` is built without its `multi_threaded` feature; `glam` with `libm` | the graph test, on resolved features; fixtures `ecs-multi-threaded`, `glam-without-libm` |
| R7 | A source file is at most 600 lines | `.drover/arch.toml` `[[size]]` on `crates/*/src/**/*.rs` and `xtask/src/**/*.rs` |
| R10 | Only binaries touch files: no `std::fs` in a library | `.drover/arch.toml` `[[ban]]` of `std::fs` in `crates/*/src/**` |

**The graph test** is `xtask/tests/xtask/crate_rules.rs`. It reads `cargo metadata --locked`, walks the resolved
graph and checks R4, R5 and R6. Each rule is proven by a tiny workspace under
`xtask/tests/fixtures/crate-rules/` that must fail it and nothing else, and `clean` must pass. It runs in
`local/test` on every pull request. A text search cannot see a dependency or a feature that arrives through
another crate; the resolved graph can.

# Shapes and boundaries

## A crate's file

`docs/architecture/crates/<name>.md`, where `crates/<name>/` exists. The head is fixed; the rest is the crate's doc as
it is today.

```markdown
# loom-render

The GPU through `wgpu`, game-blind, offscreen or on a window: shadow cascades, a prepass, ambient occlusion, the
lit pass, the sky, tone mapping with FXAA. It knows meshes, materials, a sun, an eye and a list of draws; it knows
no terrain, no simulation and no window library. It is the one crate that may hold `unsafe` (R5,
`../crate-rules.md`), and is expected to need none.

May use: `wgpu`, `glam`, `bytemuck`. Never: `winit`, `loom-procgen`, any type of a game.

## Shapes
```

- Line 1: the crate's name, as in its manifest.
- Paragraph 1: what the crate is and what it holds today. The map row is folded in here; this is the paragraph a
  feature PR extends.
- The `May use` and `Never` line: the crate's row of the old table, word for word. `loom-core` had no row and
  gets none; its paragraph already says R4.
- No state word, no path to the crate's own folder, no list of other crates.

## The frozen pointer

```markdown
# Crates

A crate's doc is its file in `docs/architecture/crates/`, one a crate. The rules that span crates are in
`crate-rules.md`. Add a file there; never edit this one.
```

## Where each part of `crates.md` goes

| Today | After |
|---|---|
| map row `loom-core` | `loom-core.md`, moved from the crate README of `loom-core`, which says it already; its link becomes `../determinism.md` |
| map row and may-use row `loom-procgen` | `loom-procgen.md`, moved from `procgen.md` |
| map row and may-use row `loom-render` | `loom-render.md`, moved from `render.md` |
| map row and may-use row `loom-app` | `loom-app.md`, moved from `app.md` |
| map rows `loom-ui`, `loom-audio` | one sentence under the graph in `crate-rules.md`: drawn, not built, and what each waits for |
| map rows `xtask/`, `ci/sim-lints/` | dropped; `crate-rules.md` (the graph test, "`xtask` links no workspace crate") and `determinism.md` (its sim-lints section) already hold them |
| "A planned crate is created by the first change that needs it" | `crate-rules.md`, under the graph, with "and its doc file with it" |
| the graph and its paragraph | `crate-rules.md` |
| the rules table and the graph test paragraph | `crate-rules.md` |
| the heading "Inside the planned crates" | dropped |

Every other sentence and table cell moves word for word. The PR's diff of `crate-rules.md` against the old
`crates.md` shows removals only, but for the two sentences above.

## Other files the PR edits

| File | Edit |
|---|---|
| `README.md` | drop the State column and "One crate exists, `loom-core`; the others arrive when a game first needs them"; link each crate name to its file; the Docs list links `crate-rules.md` and the folder |
| `AGENTS.md` | R5's pointer names `crate-rules.md` |
| `docs/decisions/003-app-dependencies.md` | the `app.md` path |
| `docs/architecture/determinism.md` | "`loom-procgen` once it exists" loses "once it exists" |
| `.drover/arch.toml` | the lines at the end of `adr.md` |

`docs/decisions/001-foundation.md` names `crates.md` and stays as it is: the pointer leads on.

## Which doc may say what

| Doc | Says | Never says |
|---|---|---|
| a crate's file | that crate: what it holds, what it may use, its shapes, usage and tests | another crate's contents; a rule's enforcer (it cites the rule's number) |
| `crate-rules.md` | the graph, R4 to R10 and their enforcers, the graph test; a crate's name where a rule or an edge needs it | what a crate holds; whether it is built |
| `determinism.md` | D1 to D9, sim-lints, the parts in `loom-core` | as today |
| `crates.md` | where the two above are | anything else, ever |
| top `README.md` | each crate's name, one line of purpose, a link | a state; what is built so far |

A crate's file links up to `crate-rules.md` and `determinism.md`. Those two never link down to a crate's file, so
a new crate edits neither.

## What holds it

| Rule | Enforcer |
|---|---|
| no line is added to `crates.md` | `drover arch-check`: `frozen`, from the PR after the one that adds it |
| every path a doc names exists | `drover arch-check`: `[docs]` in `.drover/arch.toml` |
| every markdown link resolves | `ci/docs`, the `docs` pipeline |

Nothing checks that each folder under `crates/` has its file, and this ADR sets no such rule.

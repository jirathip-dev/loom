# hotspots: loom week of 2026-11-30 (#105)

## Summary

Decision: `crates.md` is hot because its map says, crate by crate, what is built so far, so every feature PR edits
it. Each crate gets one doc file in a new folder; the rules that span crates get one file; the old file becomes a
three-line pointer and is frozen.
Slices: one docs-only PR: move the three crate docs and `loom-core`'s README into the folder, move the rules,
shrink and freeze the old file, fix the links, drop the stale State column from the top README.
Open questions: none.

Read this file, then `adr.md`, then `shapes.md`.

## Where it stands (staging 082ebc6, 14 days to 2026-12-05)

Five of seven merged PRs touched `docs/architecture/crates.md`. Every one edited the map at its top; one also
edited a rule.

| PR | lines it changed in `crates.md` |
|---|---|
| #10 terrain | the `loom-procgen` map row: `planned` to `built`, what is built so far |
| #11 soft parts | the `loom-procgen` map row |
| #12 the renderer | the `loom-render` map row; R5's enforcer cell |
| #14 light | the `loom-procgen` and `loom-render` map rows |
| #13 the window | the `loom-app` map row |

Each of them also edited its own crate's doc (`procgen.md`, `render.md`, `app.md`), which says the same thing at
more length. The map is a second copy, the top README's crate table is a third, and `loom-core`'s README a
fourth. Nobody updated the third: it still says one crate exists.

## How a PR reads, after

```
docs/architecture/
  crates.md             3 lines, frozen: "a crate's doc is its file in crates/"
  crate-rules.md        the dependency graph, R4 to R10, the graph test
  determinism.md        as today
  crates/
    loom-core.md        was crates/loom-core/README.md
    loom-procgen.md     was procgen.md
    loom-render.md      was render.md
    loom-app.md         was app.md
```

- **A PR that adds to a crate** edits that crate's file and no other doc: the first paragraph when what the crate
  holds changed, the shapes below it as today.
- **A PR that creates a crate** adds the crate's folder and its doc file, same name, in one PR. It edits no list:
  the graph already draws `loom-ui` and `loom-audio`.
- **A PR that changes a rule** edits `crate-rules.md` with the rule's enforcer, as `AGENTS.md` asks. One of the
  last five did.
- **A PR that adds a line to `crates.md`** fails `drover arch-check`, which names the folder to use instead.

The last five PRs, replayed on the new layout:

| PR | docs it edited | docs it would edit |
|---|---|---|
| #10 | `crates.md`, `procgen.md` | `loom-procgen.md` |
| #11 | `crates.md`, `procgen.md` | `loom-procgen.md` |
| #12 | `crates.md`, `render.md` | `loom-render.md`, `crate-rules.md` |
| #14 | `crates.md`, `procgen.md`, `render.md` | `loom-procgen.md`, `loom-render.md` |
| #13 | `crates.md`, `app.md`, `render.md` | `loom-app.md`, `loom-render.md` |

No file is shared by more than three, and only by PRs that change that crate's code.

## A crate's states

The map's `planned`, `built` and `later` column was state kept by hand. After, the tree is the state:

```mermaid
stateDiagram-v2
    [*] --> drawn: a decision names the crate
    drawn --> built: the first change that needs it adds crates/NAME/ and docs/architecture/crates/NAME.md
    built --> built: a feature PR edits that one file
```

`drawn` is a node in the graph of `crate-rules.md`, with no folder and no file. `built` is a folder under
`crates/` and the file of the same name. No doc carries a word for either.

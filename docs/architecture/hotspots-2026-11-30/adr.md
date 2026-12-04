# ADR: one doc file per crate

## Summary

Decision: `crates.md` is hot because its map says, crate by crate, what is built so far, so every feature PR edits
it. Each crate gets one doc file in a new folder; the rules that span crates get one file; the old file becomes a
three-line pointer and is frozen.
Slices: one docs-only PR: move the three crate docs and `loom-core`'s README into the folder, move the rules,
shrink and freeze the old file, fix the links, drop the stale State column from the top README.
Open questions: none.

## The question

`docs/architecture/crates.md` holds four things: a map of the crates with a state and a what-is-built column, the
dependency graph, the rules R4 to R10 with their enforcers, and a may-use table per crate. Which of them makes
PRs collide, and where does each go so they stop?

The map does: all five PRs edited it, each its own crate's row. The rules took one edit in five, the graph and the
may-use table none. So the map and the may-use table are per-crate facts kept in a central list; the graph and the
rules are the only content that spans crates.

## Options

1. **One file per crate, the crate's existing doc moved in.** `procgen.md`, `render.md` and `app.md` already are
   one file per crate; each takes its map row and its may-use row and moves into a collected folder. The graph and
   the rules move to `crate-rules.md`. Chosen.
2. **A small card per crate beside the existing docs.** No rename, but a feature PR still edits two docs for one
   crate, and the card repeats the doc's first paragraph. Rejected: it keeps the copy that went stale.
3. **Each crate's README under `crates/`.** Closest to the code. Rejected: a doc-only edit in `loom-core` or
   `loom-procgen` would start the sim-lints gate, which selects on the crate's whole folder; the architecture docs
   would live in two trees; the `[docs]` check would need a second path.
4. **Generate the map from each manifest's description.** Rejected: `arch.toml` has one `generate` command and
   `ci/lock` holds it; `arch-check` would run a generator for four rows; the text is still written by hand.
5. **List `crates.md` as `shared`.** Rejected: `shared` is for code many PRs touch by nature. This is a list; it
   would leave the list and the collisions in place.
6. **Drop only the state column.** Rejected: the what-is-built text beside it grows with every feature too.

## The decision

- The collected folder is `docs/architecture/crates/*.md`, one file a crate under `crates/`, same name. The old
  list is `docs/architecture/crates.md`, frozen.
- `git mv` the three crate docs into it, and the crate README of `loom-core` too, which already is `loom-core`'s
  entry. Each file takes its map row into its first paragraph and its may-use row under it (`shapes.md`).
- `git mv crates.md crate-rules.md`, then cut it to the graph, the rules and the graph test. A new three-line
  `crates.md` points at the folder and at the rules.
- No doc says `planned` or `built`. A crate is built when its folder exists. `loom-ui` and `loom-audio` keep
  their nodes in the graph and one sentence under it; they get a file when they get a folder.
- The map rows for `xtask/` and `ci/sim-lints/` are dropped: `crate-rules.md` and `determinism.md` already say
  all of both.
- The top README's crate table loses its State column and the "one crate exists" sentence, and links each crate to
  its file.
- No new gate. `drover arch-check` holds the freeze, its `[docs]` check holds every path the docs name, and
  `ci/docs` holds every link.

## Consequences

- A feature PR edits one doc, its crate's. Two PRs collide in a doc only when they change the same crate.
- A crate's file may itself turn hot when five PRs in two weeks change one crate. That is a real overlap in one
  area; the answer then is to split that crate's shapes by module, not to bring a list back.
- Four paths change. Links from outside the repo to the three old crate docs break; `crates.md` stays as a
  pointer. `docs/decisions/003-app-dependencies.md` names the old `app.md` path and takes a one-line edit, or
  `arch-check` fails it.
- An open PR that edits a moved doc gets an update round; git follows the rename. No PR is open today.
- `loom-core` loses its crate README; no manifest or source file names it.
- Adding a rule stays an ordinary edit, in `crate-rules.md`. It would not be in a frozen file.
- The PR adds no line under `src/`.

## The `.drover/arch.toml` lines

The impl lane changes the `frozen` line and adds one `[[collect]]` after the `docs/decisions` one, in the PR that
converts the file:

```toml
frozen = [".github/workflows/ci.yml", "docs/DECISIONS.md", "docs/architecture/crates.md"]

[[collect]]
dir = "docs/architecture/crates"
glob = "*.md"
```

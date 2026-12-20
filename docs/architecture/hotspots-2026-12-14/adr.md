# ADR: render modules listed by a generator; arch.toml shared under a cap

## Summary

Decision: `loom-render`'s `lib.rs` is hot because it lists every render module twice, by hand. A script now writes
that list from the `modules/` folder, so a new module is one new file. The other export lists become one line per
source file. `.drover/arch.toml` changes only when the repo's structure changes, so it is marked `shared` with a
120-line cap. No new folder is made for it.
Slices: one PR: the generator `ci/gen` and its file `modules.rs`, the shorter `lib.rs`, the `arch.toml` lines, one
paragraph in `loom-render.md`.
Open questions: none.

## The question

Two files were each changed by five or more merged PRs in 14 days. How should each be laid out so that PRs stop
editing the same lines?

- `crates/loom-render/src/lib.rs` has three lists: the `mod modules { pub mod .. }` block, the
  `pub use modules::{..}` line, and the `pub use device::{..}` line. Four of its six edits only touched one of
  these lists (README table).
- `.drover/arch.toml` holds the repo's structure rules. Its five edits were all structure changes, each from an
  ADR or a gate move.

## Options for `lib.rs`

1. **`ci/gen` writes `src/modules.rs` from `modules/*.rs`, and `arch.toml` lists it under `generated`. Chosen.**
   `modules.rs` is a real file, so rustfmt, clippy, rust-analyzer and `arch-check` read it like any other source
   file. A conflict in it is fixed by running the script again. Another fleet uses the same approach for its
   `lib.rs` (`sh scripts/gen.sh`).
2. **A `build.rs` that writes the list into `OUT_DIR`, read with `include!`.** No list is checked in at all, so
   nothing conflicts. Rejected: `cargo fmt` does not follow `include!`, so `rust/fmt` would stop checking all
   nine module files and would need a gate of its own. rust-analyzer also loses the modules.
3. **Move the list by hand into `modules.rs` or `modules/mod.rs`.** Rejected: the hot spot only moves to a new
   file.
4. **A registry macro or `inventory`-style collection.** Rejected: it needs a new dependency or a proc-macro
   crate, and the module list is a compile-time fact, not something to look up at runtime.
5. **Freeze `lib.rs`.** Rejected: a new top-level file still needs one `mod` line.

For the other `pub use` lists, `pub use x::*;` was chosen over a hand-kept `pub use x::{A, B, ..}`. The source
file's own `pub` items then decide what the crate exports, so a new type only touches its own file.

## Options for `.drover/arch.toml`

1. **List it under `shared` with a `[[size]]` cap. Chosen.** Feature PRs do not append to it; only structure PRs
   edit it, one ADR at a time. Another fleet decided the same for the same file.
2. **Split it into fragments joined by a generator, and list the result as `generated`.** Rejected for now: the
   check would read a file that its own `generate` command writes, and the file is 90 lines with no conflicts yet.
   An ADR may revisit this when the file reaches its cap.
3. **Freeze it.** Rejected: the next conversion, including this one, must add lines to it.
4. **Leave it.** Rejected: every hotspots round adds lines to it, so it would be listed again with each one.

## The decision

- `ci/gen` is the repo's one `generate` command. It runs `ci/lock` first, then writes
  `crates/loom-render/src/modules.rs` (shape in `shapes.md`). It writes the file only when the bytes change, and
  running it twice gives the same result. `ci/lock` stays as it is, and so does CLAUDE.md's line about it.
- Each file `modules/<stem>.rs` must define `pub struct <Stem>`, where `<Stem>` is the stem in UpperCamelCase.
  The generated `pub use <stem>::<Stem>;` turns a mismatch into a compile error. The nine current modules already
  follow this rule.
- `lib.rs` keeps its top-level `mod` lines and the shared types. It replaces the inline `mod modules { .. }` block
  with `mod modules;`, and replaces every `pub use x::{..}` from a crate file with `pub use x::*;`. It keeps
  `pub use glam::{Mat4, Vec3};` and `pub use wgpu;`, because those choose items from a dependency.
- `device/mod.rs` keeps its explicit `pub use` lines, so the device controls its own public API (`surface`'s
  helpers stay private).
- `DefaultModules` in `gpu.rs` stays hand-written. Its order is a design decision, not a collection (render-modules
  ADR).
- `.drover/arch.toml` becomes `shared` with a 120-line cap. Today it is 90 lines, and about 96 after this PR.

## Consequences

- A new render module needs one new file and a run of `ci/gen`. Its PR does not touch `lib.rs`.
- Two module PRs conflict only in `modules.rs`. drover's update round runs `ci/gen` and does not merge the file by
  hand. `core/arch` fails any `modules.rs` that does not match the folder.
- The public API stays the same: `loom_render::Bloom` etc. are still at the crate root, and no `modules` path
  becomes public.
- A `pub` item added to `scene.rs`, `material.rs`, `gpu.rs` or `sdf.rs` is exported without a separate line.
  `rust/dead-code`'s pub scan still flags one that nothing uses.
- If clippy's `wildcard_imports` flags a `pub use x::*;` (it is meant to skip re-exports), the impl lane makes
  `ci/gen` also write the crate-root `pub use` lines into `lib.rs`. It does not add an `allow`.
- An ADR that needs more than 120 lines in `arch.toml` either raises the cap or chooses option 2.
- `src/` changes by about −15 lines. `ci/gen` is about 30 lines.

## The `.drover/arch.toml` lines

In the PR that converts `lib.rs`, the top of the file becomes:

```toml
frozen = ["docs/DECISIONS.md", "docs/architecture/crates.md"]
generated = ["Cargo.lock", "crates/loom-render/src/modules.rs"]
generate = "ci/gen"
shared = [".drover/arch.toml"]
```

and one block is added after the existing `[[size]]` block:

```toml
[[size]]
paths = [".drover/arch.toml"]
max_file_lines = 120
```

The existing `[[collect]]` for `crates/loom-render/src/modules` stays as it is.

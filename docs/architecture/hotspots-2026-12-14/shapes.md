# Shapes

## The callers' usage, first

Game code does not change:

```rust
use loom_render::{Bloom, Gpu, Module, Scene, Target};
```

Adding a module, `outline`:

```sh
$EDITOR crates/loom-render/src/modules/outline.rs   # pub struct Outline { .. } impl Module for Outline
ci/gen                                              # rewrites modules.rs; Cargo.lock untouched
git add crates/loom-render/src/modules/outline.rs crates/loom-render/src/modules.rs
```

## `lib.rs`, after

```rust
#![deny(unsafe_code)]
#![allow(clippy::missing_errors_doc, reason = "..")]

mod device;
mod gpu;
#[cfg(kani)]
mod kani_proofs;
mod material;
mod modules;
pub mod recipe;
mod scene;
mod sdf;

pub use device::*;
pub use glam::{Mat4, Vec3};
pub use gpu::*;
pub use material::*;
pub use modules::*;
pub use scene::*;
pub use sdf::*;
pub use wgpu;

// Vertex, MeshId, TextureId, MaterialId, FrameStats, GpuError: as today
```

## `modules.rs`, generated

The file is plain Rust that `ci/gen` writes and pipes through `rustfmt --edition 2024`. It has no comment and no
header line (`[comments] policy = "strict"`). It lists one `mod` line and one `pub use` line for each file in
`modules/`, sorted by stem in byte order:

```rust
mod ao;
mod bloom;
mod exposure;
mod grade;
mod lit;
mod prepass;
mod shadow;
mod sky;
mod tone;

pub use ao::Ao;
pub use bloom::Bloom;
pub use exposure::Exposure;
pub use grade::Grade;
pub use lit::Lit;
pub use prepass::Prepass;
pub use shadow::Shadow;
pub use sky::Sky;
pub use tone::Tone;
```

The `mod` lines are private, so the crate root exports the types and no `modules::bloom` path.

## The generator's contract

```
ci/gen                      sh, set -eu, LC_ALL=C, cd to the repo root
  1. ci/lock                as today
  2. for f in crates/loom-render/src/modules/*.rs:
       stem = basename f .rs           must match [a-z][a-z0-9_]*, else exit 1 naming f
       Type = UpperCamel(stem)         light_probe -> LightProbe
  3. write the file above to a temp file, rustfmt it, cmp with modules.rs, replace only on difference
exit 0 written or unchanged · 1 a bad stem or a failed step
```

Running it twice gives the same result. It does not read `modules.rs`, so a copy of the file with conflict markers
is simply overwritten.

## Who may write and name what

| file | written by | may name |
|---|---|---|
| `modules/<stem>.rs` | a PR, by hand | `crate::` items and `crate::recipe` (unchanged: the bans on `modules::` and `super::`, layer `render-modules` may use `render-device`) |
| `modules.rs` | `ci/gen` only (`generated`) | its own child modules |
| `lib.rs` | a PR adding a top-level file | each top-level file, by `mod` and `pub use x::*` |
| `device/mod.rs` | a device PR | its own files, through an explicit `pub use` list |
| `gpu.rs` `DefaultModules` | a PR that changes the default order | the module types at the crate root |
| `.drover/arch.toml` | an ADR's PR (`shared`, 120 lines) | |

## A module's life

```mermaid
stateDiagram-v2
    [*] --> written: a PR adds modules/<stem>.rs
    written --> listed: ci/gen rewrites modules.rs
    written --> written: core/arch fails, modules.rs does not match the folder
    listed --> conflicted: another module PR merged first
    conflicted --> listed: the update round runs ci/gen
    listed --> default: a PR adds it to DefaultModules in gpu.rs
    listed --> [*]: a PR deletes the file and runs ci/gen
```

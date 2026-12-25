# 008: loom in a web browser

Status: proposed (#230); each dependency below needs the owner's yes.

A page draws a loom scene live on a canvas, through the browser's WebGPU, on `wasm32-unknown-unknown`.

| Crate | Used by | What is new | Pinned |
|---|---|---|---|
| `wgpu` | loom-render, in a browser only | its `webgpu` feature | 30.0.2 |
| `web-time` | loom-render and loom-app, in a browser only | a direct dependency: `std` has no clock there | 1.1.0 |

- `Cargo.lock` gains no package: `winit` already brings `web-time`, `web-sys` and `wasm-bindgen`. Both lines stand under
  `cfg(target_family = "wasm")`, so a desktop build links what it did.
- `loom-app` and its example name `web-sys` types through `wgpu`'s re-export, so neither is a dependency of its own.
- **WebGPU alone, no WebGL**: the figures are bent by a compute pass, which WebGL lacks. A browser without WebGPU gets an
  error the page can act on.
- **Async forms beside the plain ones**, not in their place: a desktop caller changes nothing. Each plain form runs its
  async one and waits, so there is one body of each.
- **No threads on a page**: they need shared memory, which a static host must allow by its headers. `Streamer` builds on
  the caller's thread wherever none can be started.
- `ci/web` builds the wasm target on each change. No gate opens a browser yet: the example was drawn by hand.

# 004: the recording device on wgpu's noop backend

Status: accepted, 2026-12-05. Amends `002-render-dependencies.md`.

`loom-render` turns on `wgpu`'s `noop` cargo feature, so a test can run the render modules with no GPU
(`docs/architecture/render-modules/`, issue #16).

- `Device::recording` (and `Gpu::recording`) asks `wgpu` for its `noop` backend and nothing else. Every
  pipeline, bind group and pass is still validated by `wgpu`; nothing is drawn, so its `pixels` is an error.
- The feature adds no package: `Cargo.lock` is unchanged.
- The backend is compiled into every build. `Gpu::offscreen` and `Gpu::on_window` never reach it: `wgpu` uses it
  only when the instance enables it, which only `recording` does.
- `wgpu` is built with default features off and `std`, `dx12`, `metal`, `vulkan`, `wgsl`, `naga-ir` and `noop` on.

The owner approved the feature on #16 (2026-12-04).

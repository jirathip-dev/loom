# Render modules

## Summary

Decision: each pass becomes a module, made once on the caller's device, that records into a frame the caller
opens and submits. Modules hand textures on as targets the device owns. The test device is wgpu's own `noop`
backend: a real device with no GPU behind it, which also records each pass and its draw count.
Slices: 1 the device, the frame and the targets, split out of `gpu.rs`; 2 the six passes as modules and the
default list; 3 the recording device and its tests; 4 the crate's doc, `loom-render.md`.
Open questions: may `loom-render` turn on wgpu's `noop` cargo feature (no new package; amends decision 002)?

## The files

- [adr.md](adr.md): the question, the options, the decision, what follows, the `arch.toml` lines.
- [shapes.md](shapes.md): the types, who owns what, which file may call which, the frame's states.

## How the callers read

A game that wants the default list changes nothing:

```rust
gpu.render(&scene)?;
```

A game with a pass of its own makes it once, on the same device, from the targets the default modules made:

```rust
let outline = Outline::new(&mut gpu.device, gpu.modules.prepass.depth, gpu.modules.lit.hdr);
```

and each frame it opens the frame, records the modules it wants in its order, and submits once:

```rust
fn draw(&mut self, gpu: &mut Gpu, scene: &Scene) -> Result<FrameStats, GpuError> {
    let Some(mut frame) = gpu.device.frame(scene)? else {
        return Ok(FrameStats::default());
    };
    let list = &mut gpu.modules;
    list.shadow.record(&mut frame);
    list.prepass.record(&mut frame);
    list.ao.record(&mut frame);
    list.lit.record(&mut frame);
    list.sky.record(&mut frame);
    self.outline.record(&mut frame);
    list.tone.record(&mut frame);
    frame.submit()
}
```

`frame` is `None` while a window has no picture to draw into, and `render` skips that frame; what was written is sent all the same.
`gpu.render(&scene)` is those lines with `gpu.modules.record(&mut frame)` in the middle.

A module is a struct and one method. This is ambient occlusion, whole; a game's module reads the same:

```rust
pub struct Ao {
    pub occlusion: Target,
    depth: Target,
    normal: Target,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl Ao {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let occlusion = device.target(TargetSpec {
            label: "occlusion",
            format: wgpu::TextureFormat::R8Unorm,
            extent: Extent::Screen,
        });
        let layout = recipe::layout(device.wgpu(), "ao", &[/* a depth and a float texture */]);
        let pipeline = recipe::pipeline(
            device.wgpu(),
            Recipe {
                label: "ao",
                shader: wgpu::include_wgsl!("../shaders/ao.wgsl"),
                layouts: &[device.scene_layout(), &layout],
                mesh: false,
                cull: None,
                target: Some(device.format(occlusion)),
                depth: None,
            },
        );
        Self { occlusion, depth, normal, layout, pipeline }
    }
}

impl Module for Ao {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let read = recipe::group(
            frame.wgpu(),
            &self.layout,
            &[
                wgpu::BindingResource::TextureView(frame.view(self.depth)),
                wgpu::BindingResource::TextureView(frame.view(self.normal)),
            ],
        );
        let mut pass = frame.pass("ao", Some(Attach::clear(self.occlusion)), None);
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.set_bind_group(1, &read, &[]);
        pass.fullscreen();
    }
}
```

A test needs no GPU. `Gpu::recording` is the same `Gpu` on wgpu's `noop` backend, so the test runs the code a
real frame runs, and wgpu still checks every pipeline, bind group and pass:

```rust
#[test]
fn the_default_list_records_its_passes_in_order() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    gpu.render(&scene).unwrap();
    let ran: Vec<_> = gpu.device.recorded().iter().map(|p| (p.pass, p.colour, p.depth, p.draws)).collect();
    assert_eq!(
        ran,
        [
            ("shadow", None, Some("shadow"), 2),
            ("shadow", None, Some("shadow"), 2),
            ("shadow", None, Some("shadow"), 2),
            ("prepass", Some("normal"), Some("depth"), 2),
            ("ao", Some("occlusion"), None, 1),
            ("lit", Some("hdr"), Some("depth"), 2),
            ("sky", Some("hdr"), Some("depth"), 1),
            ("tone", Some("output"), None, 1),
        ]
    );
}
```

## The slices

One pull request, four commits, the current render tests green after each.

1. **The device.** `gpu.rs` (589 of R7's 600 lines) splits into `device/`: the device with the meshes,
   textures and materials, the target table, the frame, the scene uniform. The pipeline helpers leave
   `passes/lit.rs` for `recipe.rs`. `Gpu` becomes the device and the default list.
2. **The modules.** `passes/` becomes `modules/`: shadow, prepass, ao, lit, sky and tone each implement
   `Module` and take their targets in `new`. The sky gets a pass of its own. `DefaultModules` builds the six
   and records them in order.
3. **The recording device.** wgpu's `noop` feature, `Device::recording`, the pass log, and
   `tests/gpu/modules.rs`: the default list's order, targets and draw counts; a test's own module between sky and
   tone; a resize then a second frame; `pixels` on a recording device is an error. A decision record,
   number 004 in `docs/decisions/`, for the feature, and its reason on the `wgpu` line of
   `.gatekeeper/deps.toml`.
4. **The docs.** `docs/architecture/crates/loom-render.md` (the issue's `render.md`, moved by #109)
   describes the device, the frame and the module trait, lists the six built modules and the three planned
   ones (bloom, auto exposure, colour grading). The `arch.toml` lines at the end of the ADR.

## What was run

On a scratch copy of 082ebc6 with `noop` added to the wgpu features and `Gpu::offscreen` pointed at the noop
backend, on a Mac with every other backend masked out:

- `cargo update --workspace --offline` left `Cargo.lock` byte-identical: the feature adds no package.
- `cargo test -p loom-render --test noop`, exit 0: today's six passes, two draws, a resize and a second frame
  all ran on adapter `Noop` in 0.01 s. `pixels` gave an all-zero image, which is why the recording device
  refuses it.
- With the ambient occlusion pass's depth and normal bindings swapped, the same test failed, exit 101:
  `Texture binding 0 expects sample type Depth, but was given a view with format Rgba16Float`. A miswired
  module fails on the recording device, with no GPU.
- The `arch.toml` lines of the ADR, on the planned layout: `drover arch-check`, 0 violations. With a
  `pub(crate)` in `device/`, a `crate::modules` use in `device/` and a module naming another: a violation
  each.

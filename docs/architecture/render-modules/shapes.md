# Render modules: the shapes

Everything here is in `loom-render`. `Scene`, `Vertex`, `Material`, `Instance`, `Eye`, `Light`, the ids,
`FrameStats` and `GpuError` stay as they are.

## The types

```rust
pub use wgpu;

pub trait Module {
    fn record(&mut self, frame: &mut Frame<'_>);
}

pub struct Gpu {
    pub device: Device,
    pub modules: DefaultModules,
}

impl Gpu {
    pub fn on_window(window: impl Into<wgpu::SurfaceTarget<'static>>, size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn render(&mut self, scene: &Scene) -> Result<FrameStats, GpuError>;
    pub fn render_ahead(&mut self, scene: &Scene) -> Result<FrameStats, GpuError>;
}

pub struct DefaultModules {
    pub shadow: Shadow,
    pub prepass: Prepass,
    pub ao: Ao,
    pub lit: Lit,
    pub sky: Sky,
    pub tone: Tone,
}

impl DefaultModules {
    pub fn new(device: &mut Device) -> Self;
}
impl Module for DefaultModules { /* records its fields in the order above */ }
```

`Gpu` keeps `resize`, `mesh`, `free`, `texture`, `material` and `pixels`, each one line onto `device`, so
the current tests and `loom-app` compile unchanged.

```rust
impl Device {
    pub fn on_window(window: impl Into<wgpu::SurfaceTarget<'static>>, size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError>;

    pub fn wgpu(&self) -> &wgpu::Device;
    pub fn queue(&self) -> &wgpu::Queue;
    pub fn scene_layout(&self) -> &wgpu::BindGroupLayout;
    pub fn material_layout(&self) -> &wgpu::BindGroupLayout;

    pub fn target(&mut self, spec: TargetSpec) -> Target;
    pub fn output(&self) -> Target;
    pub fn format(&self, target: Target) -> wgpu::TextureFormat;
    pub fn resize(&mut self, size: (u32, u32));

    pub fn mesh(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId;
    pub fn free(&mut self, mesh: MeshId);
    pub fn texture(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId;
    pub fn material(&mut self, material: &Material) -> MaterialId;

    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError>;
    pub fn recorded(&self) -> &[Recorded];
    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(usize);

pub struct TargetSpec {
    pub label: &'static str,
    pub format: wgpu::TextureFormat,
    pub extent: Extent,
}

pub enum Extent {
    Screen,
    Fixed { width: u32, height: u32, layers: u32 },
}
```

- `recording` asks wgpu for its `noop` backend and nothing else. It needs no adapter and no driver, and
  every wgpu call is still validated. Its `pixels` is `GpuError::Readback`: a recording device draws nothing.
- A `Target` is a texture in the device's table, rendered to and sampled. A `Screen` target is made again by
  `resize`; a `Fixed` one never. `output` is the frame's last image: the window's surface, or the offscreen
  image `pixels` reads. A `Target`, like a `MeshId`, belongs to the device that made it.
- `scene_layout` is bind group 0 of every pass that reads the eye and the light; `material_layout` is the
  one material model's. Both move here from the lit pass, because `material` and every module need them.

```rust
#[must_use]
pub struct Frame<'d> { /* the device, one encoder, the scene's draws and instances, the pass log */ }

impl Frame<'_> {
    pub fn wgpu(&self) -> &wgpu::Device;
    pub fn queue(&self) -> &wgpu::Queue;
    pub fn scene(&self) -> &SceneUniform;
    pub fn view(&self, target: Target) -> &wgpu::TextureView;
    pub fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView;
    pub fn pass(&mut self, label: &'static str, colour: Option<Attach>, depth: Option<Attach>) -> Pass<'_>;
    pub fn submit(self) -> Result<FrameStats, GpuError>;
    pub fn submit_ahead(self) -> Result<FrameStats, GpuError>;
}

#[derive(Clone, Copy)]
pub struct Attach {
    pub target: Target,
    pub layer: Option<u32>,
    pub load: Load,
}

#[derive(Clone, Copy)]
pub enum Load {
    Clear,
    Keep,
}

impl Attach {
    pub fn clear(target: Target) -> Self;
    pub fn keep(target: Target) -> Self;
    pub fn layer(self, layer: u32) -> Self;
}

pub struct Pass<'f> { /* the wgpu render pass, the frame's draws, this pass's line in the log */ }

impl Pass<'_> {
    pub fn bind_scene(&mut self, slot: u32);
    pub fn draw_scene(&mut self, material_slot: Option<u32>);
    pub fn fullscreen(&mut self);
    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>);
    pub fn draw_indexed(&mut self, indices: Range<u32>, base_vertex: i32, instances: Range<u32>);
}
impl<'f> DerefMut for Pass<'f> { /* to wgpu::RenderPass<'f> */ }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub pass: &'static str,
    pub colour: Option<&'static str>,
    pub depth: Option<&'static str>,
    pub draws: u32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SceneUniform {
    pub view_proj: Mat4,
    pub eye: [f32; 4],
    pub towards: [f32; 4],
    pub light: [f32; 4],
    pub ambient: [f32; 4],
    pub sky: [f32; 4],
    pub inverse: Mat4,
    pub cascades: [Mat4; CASCADES],
}
```

- `Device::frame` checks every draw's mesh and material (`FreedMesh`, `UnknownMaterial`), uploads the
  instances and the scene uniform, takes the window's next image and opens one encoder. `submit` is the one
  queue submit, the present on a window, the wait, and the frame's `FrameStats`, whose `draws` and
  `triangles` stay the scene's, as today. `submit_ahead` is the same with a shorter wait: until at most
  `FRAMES_IN_FLIGHT` frames are unfinished.
- `Pass` is a wgpu render pass that counts. `draw_scene` draws every draw of the scene, binding each one's
  material at the slot given; `fullscreen` is the one triangle over the target; both, and `draw` and
  `draw_indexed`, add to the log. Every other call (`set_pipeline`, `set_bind_group`, a buffer of the
  caller's own) goes straight to wgpu. An indirect draw is not counted.
- `Load::Clear` is transparent black on a colour target and 1.0 on a depth target, as `begin` clears today.
- `Recorded` names a pass, the labels of the targets it drew into, and its draw calls. `Device::recorded`
  is the last submitted frame's passes in order, on a real device as on a recording one.
- `SceneUniform` is today's `FrameUniform`, byte for byte, so no shader changes. The cascade matrices stay
  in it: the shadow module draws with them and the lit module samples with them.

## Who owns what

| Thing | Owner | Lives |
|---|---|---|
| the wgpu device and queue, the window's surface | `Device` | as long as the device |
| meshes, textures, materials, the scene and material layouts, the scene uniform | `Device` | as long as the device; a mesh until `free` |
| every target: depth, normal, occlusion, hdr, the shadow map, the output | `Device`, in one table | as long as the device; a `Screen` one is made again by `resize` |
| a pipeline, a module's own layouts, samplers and uniform buffers | the module | as long as the module |
| a bind group over targets | nobody: `record` builds it | one frame |
| the encoder, the instances, the checked draws, the window's image, the pass log | `Frame` | one frame; `submit` leaves the log on the device |

The module that writes a target first makes it, in `new`, and shows it as a `pub` field. A module that reads
or draws into another's target takes the `Target` in `new`. That is the only way a texture goes from one
module to the next: no slot on the frame, no name looked up at run time. Because a module keeps a `Target`
and asks the frame for its view while recording, a resize cannot leave it bound to a dead texture.

The default list, as `DefaultModules::new` builds it:

| Module | `new` takes | Makes | Records |
|---|---|---|---|
| `Shadow` | | `map`: depth, fixed 2048 x 2048, 3 layers | `shadow` three times, one a layer, the scene's draws |
| `Prepass` | | `depth`, `normal`: screen | `prepass`, the scene's draws |
| `Ao` | `prepass.depth`, `prepass.normal` | `occlusion`: screen | `ao`, one draw |
| `Lit` | `prepass.depth`, `shadow.map`, `ao.occlusion` | `hdr`: screen | `lit`: clears hdr, keeps depth, the scene's draws |
| `Sky` | `lit.hdr`, `prepass.depth` | | `sky`: keeps both, one draw |
| `Tone` | `lit.hdr`, `device.output()` | | `tone`, one draw: tone mapping with FXAA |

The shadow comparison sampler moves from the shadow pass to `Lit`, its one user.

## Which file may call which

```
crates/loom-render/src/
  lib.rs               the public types and re-exports
  scene.rs             unchanged
  recipe.rs            Recipe, pipeline, layout, group, depth: out of passes/lit.rs, now pub
  gpu.rs               Gpu, DefaultModules
  device/mod.rs        Device: the adapter (window, offscreen, recording), meshes, textures, materials, pixels
  device/targets.rs    Target, TargetSpec, Extent, the table
  device/frame.rs      Frame, Pass, Attach, Load, Recorded, Module
  device/uniform.rs    SceneUniform and the cascade fit
  device/surface.rs    moved from surface.rs
  modules/*.rs         shadow, prepass, ao, lit, sky, tone: one module a file
  shaders/*.wgsl       unchanged
crates/loom-render/tests/
  render.rs, shaders.rs   unchanged
  modules.rs              new: the recording device
```

```mermaid
flowchart TD
    gpu[gpu.rs] --> modules[modules/*]
    gpu --> device[device/*]
    modules --> device
    modules --> recipe[recipe.rs]
    device --> recipe
    device --> scene[scene.rs]
```

| Rule | Enforcer |
|---|---|
| `device/` names no module | `arch.toml` layer `render-device`, `may_use = []` |
| nothing in `device/` is `pub(crate)`: a module of this crate has the API a game's module has, no more | `arch.toml` ban of `pub(crate)` in `device/**` |
| a module names no other module; they meet through targets | `arch.toml` bans of `modules::` and `super::` in `modules/**` |
| a caller's module can sit anywhere in the list | `tests/gpu/modules.rs` records a module written in the test between sky and tone |

Only `gpu.rs` names all six, to build the default list.

## The frame's states

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Idle: frame(scene) is an error [a freed mesh or an unknown material; nothing uploaded]
    Idle --> Idle: frame(scene) is None [the window is covered or its surface lost; configured again]
    Idle --> Open: frame(scene) [draws checked, instances and scene uniform uploaded, one encoder]
    Open --> Open: module.record(frame) [its passes go onto the encoder and the log]
    Open --> Idle: frame.submit() [one queue submit, present, wait; the log becomes device.recorded()]
    Open --> Idle: frame.submit_ahead() [the same, waiting only past FRAMES_IN_FLIGHT unfinished frames]
    Open --> Idle: frame dropped [nothing submitted; recorded() still shows the frame before]
```

While a frame is open it holds the device by `&mut`: no resize, no upload and no second frame can happen
until it is submitted or dropped. The compiler enforces that, not a check at run time.

# loom-render

The GPU through `wgpu`, game-blind, offscreen or on a window: shadow cascades, point light shadows, a prepass,
contact shadows, decals, ambient occlusion, the lit pass, light bounce, the sky, sun shafts, transparent effects,
skinned figures with a coat of fibres, smoothed edges, depth of field, tone mapping with FXAA, each a module a caller can reorder or add to. It knows meshes,
materials, a sun, an eye and a list of draws; it knows no terrain, no simulation and no window library. It is one of the two crates that may hold `unsafe` (R5,
`../crate-rules.md`), and is expected to need none.

May use: `wgpu`, `glam`, `bytemuck`, and `web-time` in a browser. Never: `winit`, `loom-procgen`, any type of a game. Its tests may name
`loom-procgen`, as a game does, to bake and draw a field (`../crate-rules.md`).

## Shapes

```rust
pub struct Gpu { pub device: Device, pub modules: DefaultModules }
impl Gpu {
    pub fn on_window(window: impl Into<SurfaceTarget<'static>>, size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn offscreen_linear(size: (u32, u32)) -> Result<Self, GpuError>;
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError>;
    pub async fn on_window_async(..) / offscreen_async(size) -> Result<Self, GpuError>;
    pub fn render(&mut self, scene: &Scene) -> Result<FrameStats, GpuError>;
    pub fn render_ahead(&mut self, scene: &Scene) -> Result<FrameStats, GpuError>;
    pub fn stops(&self) -> Result<f32, GpuError>;
    pub fn settings(&self) -> Settings;                  // the exposure's limits, the bloom and the grade as they are set now
    pub fn set(&mut self, to: &Settings);
    pub fn develop(&mut self, picture: Exposed<'_>, stops: f32, by: &Settings) -> Result<Vec<u8>, GpuError>;
    pub fn develop_linear(&mut self, picture: Exposed<'_>, stops: f32, by: &Settings) -> Result<Vec<[f32; 3]>, GpuError>;
}
impl Deref and DerefMut for Gpu { type Target = Device; }  // gpu.mesh, gpu.resize, gpu.pixels and the rest are the device's

pub trait Module { fn record(&mut self, frame: &mut Frame<'_>); }

impl Device {
    pub fn on_window(..) / offscreen(size) / recording(size) -> Result<Self, GpuError>;
    pub fn on_window_with(.., asks) / offscreen_with(size, asks) / recording_with(size, asks) -> Result<Self, GpuError>;
    pub async fn on_window_async(..) / offscreen_async(size) -> Result<Self, GpuError>;
    pub fn wgpu(&self) -> &wgpu::Device;
    pub fn queue(&self) -> &wgpu::Queue;
    pub fn identity(&self) -> &Identity;                 // equal for one device alone; the ids of two devices collide
    pub fn scene_layout(&self) -> &wgpu::BindGroupLayout;
    pub fn material_layout(&self) -> &wgpu::BindGroupLayout;
    pub fn target(&mut self, spec: TargetSpec) -> Target;
    pub fn output(&self) -> Target;
    pub fn blank(&self) -> Target;
    pub fn format(&self, target: Target) -> wgpu::TextureFormat;
    pub fn holds(&self, mesh: MeshId) -> bool;           // uploaded and not freed
    pub fn resize(&mut self, size: (u32, u32));
    pub fn cut(&mut self);                               // the next frame is drawn as a new device's first
    pub fn render_scale(&mut self, share: f32);          // 0.5 to 1 of each side; the output keeps its size
    pub fn keep_pace(&mut self, pace: Option<Pace>);     // holds 30 or 60 by that share; off until asked for
    pub fn pace(&self) -> Option<&Pace>;                 // the share now, why it changed, what holds frames up
    pub fn cost(&self) -> Option<Cost>;                  // what the last frame that is known cost
    pub fn refresh_rate(&mut self, millihertz: Option<u32>);      // of the window's screen; loom-app tells it
    pub fn turn_begins(&mut self) / turn_ends(&mut self);         // around a game's own work; loom-app calls them
    pub fn shadows_in_turn(&mut self, on: bool);         // the far cascades every other frame, by turns
    pub fn follow_moves(&mut self, on: bool);            // `Motion` draws without smooth edges too
    pub fn drawn(&self) -> (u32, u32);                   // what the scene is drawn at
    pub fn shown(&self) -> (u32, u32);                   // the output's size
    pub fn time_passes(&mut self) -> bool;               // false: this GPU cannot, or this is a page
    pub fn pass_times(&self) -> &[PassTime];
    pub fn mesh(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId;
    pub fn skinned_mesh(&mut self, vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> MeshId;
    pub fn bounds(&self, mesh: MeshId, palette: &[Mat4]) -> Option<Bounds>;
    pub fn coat(&mut self, coat: &Coat, roots: &[Root]) -> CoatId;
    pub fn free_coat(&mut self, coat: CoatId);
    pub fn free(&mut self, mesh: MeshId);
    pub fn texture(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId;
    pub fn texture_with_levels(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId;  // even from afar
    pub fn material(&mut self, material: &Material) -> MaterialId;
    pub fn surface(&mut self, surface: &PbrSurface) -> MaterialId;
    pub fn water(&mut self, water: &Water) -> MaterialId;
    pub fn flesh(&mut self, flesh: &Flesh) -> MaterialId;
    pub fn hair(&mut self, hair: &Hair) -> MaterialId;
    pub fn translucent(&mut self, surface: &Translucent) -> MaterialId;
    pub fn effects_layout(&self) -> &wgpu::BindGroupLayout;
    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError>;
    pub fn recorded(&self) -> &[Recorded];
    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError>;
    pub fn linear(&mut self) -> Result<Vec<[f32; 3]>, GpuError>;  // of an offscreen_linear device
    pub fn hand_out(&mut self, scene: &Scene) -> Result<Handout, GpuError>;
    pub fn sky_around(&self, scene: &SceneUniform, size: (u32, u32)) -> Result<Vec<[f32; 3]>, GpuError>;
    pub fn mesh_back(&self, mesh: MeshId) -> Result<(Vec<Vertex>, Vec<u32>), GpuError>;
    pub fn texture_back(&self, id: TextureId) -> Result<Option<HandedTexture>, GpuError>;
    pub fn target_back(&self, target: Target) -> Result<Option<Vec<u8>>, GpuError>;
    pub fn finish(&self, material: MaterialId) -> Result<Finish, GpuError>;
}

impl Deref for Frame<'_> { type Target = Device; }  // wgpu, queue, format and the layouts, while recording
impl Frame<'_> {
    pub fn scene(&self) -> &SceneUniform;
    pub fn features(&self) -> Features;
    pub fn wrote(&self, target: Target) -> bool;
    pub fn last_wrote(&self, target: Target) -> bool;
    pub fn written(&self, target: Target) -> u64;        // the last submitted frame that wrote it, from 1; 0 for none
    pub fn effects(&self) -> &EffectsUniform;
    pub fn decals(&self) -> &[Decal];
    pub fn particles(&self) -> &[Particle];
    pub fn texture(&self, texture: Option<TextureId>) -> &wgpu::TextureView;
    pub fn view(&self, target: Target) -> &wgpu::TextureView;
    pub fn read(&self, target: Target) -> wgpu::BindingResource<'_>;
    pub fn write(&self, target: Target, texels: &[u8]);
    pub fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView;
    pub fn pass(&mut self, label: &'static str, colour: Option<Attach>, depth: Option<Attach>) -> Pass<'_>;
    pub fn pass_into(&mut self, label: &'static str, colours: &[Attach], depth: Option<Attach>) -> Pass<'_>;
    pub fn copy(&mut self, label: &'static str, from: Target, to: Target);
    pub fn swap(&mut self, from: Target, to: Target);    // no copy: each holds what the other did
    pub fn keep(&mut self, image: Target, history: Target); // the next frame finds it there; copied only if drawn over
    pub fn stamp_next(&mut self, set: &wgpu::QuerySet, at: [Option<u32>; 2]); // where the next pass stamps its two ends
    pub fn sunlit(&mut self) -> impl Iterator<Item = usize>; // the shadow map's layers this frame draws
    pub fn casters(&self) -> Vec<Caster>;                // each mesh of the shadow map, its buffers and its places
    pub fn caster_coats(&self) -> Vec<CasterCoat>;       // for each coat what a shell over its skin needs; only on a device with rays
    pub fn submit(self) -> Result<FrameStats, GpuError>;
    pub fn submit_ahead(self) -> Result<FrameStats, GpuError>;
}
pub const FRAMES_IN_FLIGHT: usize = 2;

pub struct TargetSpec { pub label: &'static str, pub format: wgpu::TextureFormat, pub extent: Extent }
pub enum Extent { Screen, Halved(u32), Shown, Fixed { width: u32, height: u32, layers: u32 } }
impl TargetSpec { pub fn screen(label, format); pub fn halved(label, format, times: u32); pub fn fixed(label, format, size: (u32, u32), layers: u32); pub fn blank(); }
pub struct Attach { pub target: Target, pub layer: Option<u32>, pub load: Load }
pub struct Recorded { pub pass: &'static str, pub colour: Option<&'static str>, pub depth: Option<&'static str>, pub draws: u32, pub triangles: u32 }
pub struct PassTime { pub pass: &'static str, pub ms: f32 }

pub struct Vertex { pub at: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2], pub colour: [u8; 4] }
pub struct Material { pub colour: [f32; 3], pub sheen: [f32; 3], pub roughness: f32, pub fuzz: f32, pub fibre: TextureId, pub stylised: Stylised }
pub struct Stylised { pub wrap: Option<f32>, pub hemisphere: Option<Hemisphere>, pub rim: Option<Rim>, pub triplanar: Option<Triplanar> }
pub struct Hemisphere { pub warm: [f32; 3], pub cool: [f32; 3] }
pub struct Rim { pub colour: [f32; 3], pub strength: f32 }
pub struct Triplanar { pub tiles: f32 }
pub struct PbrSurface { pub colour: [f32; 3], pub roughness: f32, pub metallic: f32, pub emissive: [f32; 3], pub texture: TextureId, pub world_tiles: f32, pub bump: f32, pub hemisphere: Option<Hemisphere> }
pub struct Flesh { pub colour: [f32; 3], pub scatter: [f32; 3], pub roughness: f32, pub oil: f32, pub pores: TextureId, pub tiles: f32, pub depth: f32 }
pub struct Hair { pub colour: [f32; 3], pub roughness: f32, pub shine: f32 }
pub struct Water { pub shallow: [f32; 3], pub deep: [f32; 3], pub foam: [f32; 3], pub wave_scale: f32, pub wave_speed: f32, pub clarity: f32 }
pub struct Instance { pub place: Mat4, pub tint: [f32; 4], pub wobble: f32, pub sway: f32, pub blink: f32, pub pad: f32 }
impl Instance { pub fn new(place: Mat4, tint: [f32; 4]) -> Self; }
pub struct Wind { pub along: Vec2, pub speed: f32, pub gusts: f32 } // Scene::wind(Wind)
impl Wind { pub fn pushes(self, one: &Instance) -> f32; } // the furthest it may push one, for a caller that leaves out what is not seen
pub struct Weather { pub rain: f32, pub snow: f32, pub wet: f32, pub lying: f32 } // Scene::weather(Weather)

pub const SDF_SIGNATURE: &str = "fn sdf(p: vec3<f32>) -> f32";
pub struct SdfModule { /* the caller's WGSL, checked */ }
pub enum SdfError { Parse(String), Invalid(String), Signature(String) }
impl SdfModule {
    pub fn new(source: &str) -> Result<Self, SdfError>;
    pub fn sample(&self, device: &Device, origin: Vec3, cell: f32, size: [u32; 3]) -> Result<Vec<f32>, GpuError>;
    pub async fn sample_async(..) -> Result<Vec<f32>, GpuError>;
}
pub struct Eye { pub view: Mat4, pub proj: Mat4 }
impl Eye { pub fn sees(&self, centre: Vec3, radius: f32) -> bool; }   // false: a ball surely out of view

pub struct Ray { pub from: Vec3, pub along: Vec3 }
impl Ray {
    pub fn from_screen(eye: &Eye, point: Vec2, size: Vec2) -> Option<Self>;
    pub fn at(self, t: f32) -> Vec3;
}
pub struct Bounds { pub min: Vec3, pub max: Vec3 }
pub struct Pickable { pub id: u64, pub place: Mat4, pub bounds: Bounds, pub pickable: bool }
pub enum Hit { Ground(Vec3), Instance { id: u64, at: Vec3 } }
pub fn pick(ray: Ray, reach: f32, height: impl Fn(Vec2) -> Option<f32>, things: &[Pickable]) -> Option<Hit>;

pub struct Spot { pub triangle: u32, pub share: [f64; 2], pub out: Vec3 }
pub struct SpotAt { pub at: Vec3, pub faces: Vec3, pub moves: Vec3 }
impl Touchable {
    pub fn mesh(vertices: &[Vertex], indices: &[u32]) -> Self;
    pub fn skinned(vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> Self;
    pub fn ground(vertices: &[Vertex], indices: &[u32]) -> Self;
    pub fn heights(height: impl Fn(Vec2) -> Option<f32>, low: Vec2, high: Vec2, step: f32) -> Self;
    pub fn hull(points: &[Vec3], triangles: &[[u32; 3]], round: f32) -> Self;
    pub fn with_coat(self, coat: &Coat, mask: &[f32]) -> Self;
    pub fn with_names(self, names: impl IntoIterator<Item = (impl Into<String>, Spot)>) -> Self;
    pub fn named(&self, name: &str) -> Option<Spot>;
    pub fn pose(&self, place: Mat4, palette: &[Mat4]) -> Option<Posed>;
    pub fn drawn(&self, scene: &Scene, one: Instance, palette: &[Mat4]) -> Option<Posed>;
    pub fn bent(&self, place: Mat4, vertices: &[Vertex]) -> Option<Posed>;
}
impl Posed {
    pub fn after(self, before: &Posed, seconds: f32) -> Self;
    pub fn at(&self, spot: Spot) -> Option<SpotAt>;
    pub fn nearest(&self, point: Vec3) -> Option<Spot>;
}
pub enum Level { Exact, Within(f32) }                    // Level::LIVE is Within(0.005)
pub struct Gap { pub spots: [Spot; 2], pub at: [Vec3; 2], pub gap: f32, pub way: Vec3 }
pub struct Touch { pub skin: Gap, pub tips: Option<Gap> }
pub fn touch(one: &Posed, other: &Posed, reach: f32, level: Level) -> Option<Touch>;

pub const TIME_WRAP_SECS: f32 = 4096.0; // after which Scene::with_time begins again
pub struct Scene { /* eye, light, sky, ambient, atmosphere, shadow_range, time, point lights, draws */ }
impl Scene {
    pub fn new(eye: Eye, light: Light, sky: [f32; 3], ambient: [f32; 3]) -> Self;
    pub fn with_atmosphere(self, atmosphere: Atmosphere) -> Self;
    pub fn with_night(self, night: f32) -> Self;
    pub fn with_moon(self, moon: bool) -> Self;   // the light is the moon, not the sun
    pub fn with_time(self, time: f32) -> Self;
    pub fn with_shadow_range(self, reach: f32) -> Self;
    pub fn point_light(&mut self, light: PointLight);
    pub fn draw(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]);
    pub fn draw_shadowless(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]);   // in no shadow map
    pub fn figure(&mut self, figure: impl Into<Dressed>);      // a Figure, or one with places worn
    pub fn draw_whole(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]);   // whole in a cutaway
    pub fn figure_whole(&mut self, figure: impl Into<Dressed>);
    // and the effects below: emitter, translucent, decal, cutaway, visibility, lamp_shadows, look
}
pub struct Light { pub towards: Vec3, pub colour: [f32; 3] }
pub struct PointLight { pub position: Vec3, pub colour: [f32; 3], pub radius: f32 }
pub struct Atmosphere { pub horizon: [f32; 3], pub fog_density: f32, pub fog_start: f32, pub fog_height_falloff: f32, pub sun_glow: f32, pub cloud_cover: f32 }
pub struct Cost { pub lasted_ms: f32, pub cpu_ms: f32, pub gpu_ms: Option<f32>, pub in_turn: bool, pub share: f32 }
pub enum Rate { Thirty, Sixty }
pub enum Change { None, Long, Room }
pub enum Verdict { Unknown, InTime, Pixels, Processor }
impl Pace {                                              // no clock and no GPU: the same costs give the same shares
    pub fn new(rate: Rate, lowest: f32) -> Self;
    pub fn after(&mut self, cost: Cost) -> f32;          // the share for the next frame
    pub fn share(&self) -> f32;
    pub fn last_change(&self) -> Change;
    pub fn verdict(&self) -> Verdict;
    pub fn start_over(&mut self);
}
pub struct FrameStats { pub cpu_ms: f32, pub gpu_ms: f32, pub draws: u32, pub triangles: u32 }
```

One vertex layout and one material model for everything. The ADR is `../render-modules/`.

## In a browser

The crate draws through WebGPU on `wasm32-unknown-unknown`; the shaders, passes and pictures are the same. `loom-app.md`
has the loop and a page. A host with a loop of its own opens
`Gpu::on_window_async(wgpu::SurfaceTarget::Canvas(canvas), size)`.

- **A page cannot wait** for the GPU: its browser does the work between two calls. So what waits has an async form:
  `on_window_async`, `offscreen_async`, `pixels_async`, `SdfModule::sample_async`, and `recipe`'s `readback_async` and
  `read_texture_async`. On a page the plain form is an error that says so, never a hang. The async ones work on a
  desktop too.
- **`submit` and `render` do not wait** there, and `gpu_ms` is about 0. The browser holds the next frame back.
- **No WebGPU**, or no adapter, is `GpuError::NoAdapter`, told before the canvas is touched: the page may still draw on it.
- **No threads**: `Streamer` builds on the caller's, one tile an `update` and all of them in `settle`. Each `update`
  forgets the tiles now out of reach and builds the nearest one missing, the coarsest level first. The tiles are the
  same; keep one cheap enough for a frame.
- A canvas has no sRGB format, so the device draws through an sRGB view of it.

## Stylised terms, sway and blink

PBR is the base. A material turns on any of four stylised terms, each on its own; all off is the plain PBR
pass. Their functions are `recipe::STYLE` (`src/shaders/shared/style.wgsl`):

| Term | Function | In the lit pass |
|---|---|---|
| wrap diffuse | `clamp((n·l + wrap) / (1 + wrap), 0, 1)` | the diffuse lobe; the shadow fades in only where the light really faces |
| hemisphere ambient | `0.5 + 0.5 n.y` | the ambient tinted from `cool` (facing down) to `warm` (facing up) |
| rim | `(1 - clamp(n·v, 0, 1))^2.5` | a soft Fresnel edge of `strength`, half the base and half `colour`, lit by the ambient |
| triplanar fuzz | `0.93 + 0.12 fuzz` | the fibre read on the mesh's three planes, `tiles` a metre, its shade brightened by itself |

Cloth sheen and the fibre normal map stay in both. `tests/gpu/vectors.rs` holds loom's own vectors for the four
functions, met to 1e-5.

An instance's `wobble` is a phase and `sway` an amplitude: on its own it swings along its x by `sway sin(wobble) y²`,
y above the mesh's origin. Once a frame the device adds the wind to that swing and hands the shaders one lean: `life.x`
is its direction, an angle from the mesh's z towards its x, and `life.y` its length, never below 0. `posed` moves each
vertex by `life.y y²` along `(sin(life.x), 0, cos(life.x))`, so along x and z. A pass of a caller's own gets the same
`life`, not the `wobble` and `sway` the caller set. An instance's `blink`, 0 to 1, moves each vertex in against its normal by `(1 - alpha) blink`
times 25 cm, alpha the vertex colour's. Every pass that draws the scene calls the same `posed`
(`recipe::PLACE`), so shadows and depth follow. A hop or a squash is the caller's, in `place`.

## Drawn surfaces

`Cel` is a material of the lit pass for things that should look drawn by hand: one flat colour where the light falls, another in the shade, and
a clean edge between them that is one pixel wide at any distance, or `soft` wide. It works on a mesh and on a figure. Its function is
`recipe::CEL` (`src/shaders/shared/cel.wgsl`).

- **Colours are shown as they are painted.** The exposure and the tone curve leave a cel surface alone, as they do the sky. Where the sun's colour
  divided by pi and the ambient light add up to 1, a lit place has exactly the mesh's colour times `Cel::colour`. What glows or smokes before it is exposed, as before the sky.
- **Shade** is where the surface turns from the sun, by `wrap`, and where a shadow falls. It multiplies the colour by `Cel::shade`, which may have a hue of its own.
  Below a twentieth of all the light the sun's own share fades: the edge goes round to the far side and shadows clear, so under a sun that is out everything is lit,
  whichever way it points.
- **Lamps** add a hard-edged patch of their light, and with `rim` a line of it along the far edge.
- **The vertices steer it.** `uv[0]` moves the edge of the shade: 1 keeps a place in the light, as an eye or a painted sky, and -1 in the
  shade, whatever `wrap` and `soft` are. `uv[1]` is the share of the ink line that is left out there. Normals that are smoother than the mesh give a smoother shade, as on a face.
- **Ink** is a mesh of its own: `outline` gives the same shape `width` metres larger and inside out, drawn with `Cel::ink`. It takes the same
  skins as the mesh it was made from and blinks with it. It throws no shadow (`Cel::casts`), which would fall on the shape inside it. A shape with hard corners needs one normal a corner, or its line has gaps there.
- Rain, snow and the environment light do not show on a cel surface. A traced film draws it as a plain matte one and says so (`Missing::DrawnShade`).

## Skin and hair

`Flesh` and `Hair` are materials of the lit pass for a body seen close by. Both work on a mesh and on a figure, and
take the sun, the lamps, the shadows, the occlusion, the environment light and the atmosphere as any other surface does.
Their functions are `recipe::LIVING` (`src/shaders/shared/living.wgsl`).

What changes from place to place is given by the mesh's vertices:

| Vertex | `Flesh` | `Hair` |
|---|---|---|
| `colour` rgb | the skin's colour in linear light | the strand's colour |
| `colour` alpha | the blink, as on any mesh: 0 an eyelid, 1 what stays in place | the same |
| `uv[0]` | how thin: 1 lets light from behind shine through, as an ear does. Such a part is taken to be at most 4 cm thick | nothing |
| `uv[1]` | above 0 how deep the pores are; below 0 how wet: -1 is a lip or the corner of an eye, where water fills the pores | 0 at the root, 1 at the tip |
| `normal` | the skin's | that of the head or the lock that the strand lies on |

- **Light in skin:** `scatter` says for red, green and blue how far light goes past the edge of a shadow or of the lit side. It is
  worked out at each point from the angle of the light, with no pass of its own, so a hard shadow that falls across
  skin is softened in colour and not in width. What stands before the sun or a lamp with a shadow blocks the light that goes round a body
  and the light that shines through a thin part, and the body's own far side blocks neither, for a round body up to 1 m in radius.
  How round a body is comes from how its normals turn over each triangle, so skin needs smooth normals. Light does not go round flat or hollow skin.
  A sheet that lies less than about 6 cm behind a thin part is taken for the part itself.
- **Shine:** a dull lobe and, by `oil`, a tighter one. It fades where the occlusion is deep, as in a nostril. A wet place is as
  smooth as water, or as the skin where that is smoother.
- **Pores** are read on three planes of the mesh at rest, so that they stay put when the body bends.
- **Hair** has a white highlight and a coloured one beside it, across the strand's direction. That comes from how `uv[1]` climbs
  over the strip's own plane, so strips need no tangents and shine alike from both sides. Strips show one side: give each triangle both ways round.
- **Weather** shows on both as on any surface: rain darkens them and sharpens their shine, and snow that lies on them is plain snow.
- A traced film draws both as plain surfaces and says so (`Missing::LightInSkin`, `Missing::ShineAlongHair`).

## Figures and coats

A figure is one placed body: a mesh, the palette that bends it and, when it has one, a coat of short curved fibres.
Many figures share one mesh and one coat, each with its own palette, place and tint. A scene without a figure makes
no buffer, pass or pipeline for them.

```rust
pub struct Skin { pub joints: [u8; 4], pub weights: [f32; 4] }
pub struct Figure { pub mesh: MeshId, pub material: MaterialId, pub at: Instance, pub palette: Vec<Mat4>, pub coat: Option<CoatId> }
pub struct Coat { pub length: f32, pub width: f32, pub curl: f32, pub lean: f32, pub wool: f32, pub density: f32, pub seed: u32 }
impl Coat { pub fn roots(&self, vertices: &[Vertex], indices: &[u32], mask: &[f32]) -> Vec<Root>; }
pub struct Root { pub corners: [u32; 3], pub share: [f32; 2], pub colour: [u8; 4], pub length: f32, pub widest: f32 }
```

```rust
// once a species
let body = gpu.skinned_mesh(&vertices, &skins, &indices);
let plush = Coat { length: 0.022, ..Coat::default() };
let coat = gpu.coat(&plush, &plush.roots(&vertices, &indices, &fur_mask));
// each frame, each figure
scene.figure(Figure { mesh: body, material: cloth, at: Instance::new(place, tint), palette, coat: Some(coat) });
```

- **Skinning** is one compute pass, `figures`, that `Device::frame` records before any module's. It writes each
  figure's bent vertices, in the layout every mesh has, into a buffer the device keeps. So every pass, a caller's own
  too, draws a figure as it draws any mesh, and bends it once a frame, not once a pass. Only the lit pass has a
  pipeline of its own for it (`recipe::skinned`), which also reads the unbent place, or a triplanar texture would
  slide over a moving limb. Vertex colour is paint, and its alpha the blink, as on any mesh.
- **A palette** holds one matrix a joint, from the rest pose to the bent one in the mesh's space. A joint without one,
  or with one that is not finite, stays at rest; matrices past the mesh's joints, and any on a rigid mesh, do
  nothing. `Device::bounds` gives the box of a bent mesh for a `Pickable`; it is the union of each bone's box, so it
  may be a little large. `Scene::draw` draws a skinned mesh at rest.
- **Roots** are scattered on the CPU, by area, the same for the same input, and in an order whose every first part is
  spread evenly too. A root sits on a triangle, so a fibre needs no weights and goes where the skin goes, sway and
  blink included. `mask` is a length a vertex, 0 bare. A caller may change a root's `colour` or `length`
  before the upload. A rigid mesh may wear a coat as well.
- **Wool** is `Coat::wool`, metres across one lock at rest; 0, the default, is fur without locks (approved 2026-12-28).
  Space is cut into jittered cells of that size, and the fibres rooted in one lean one way and coil together. A cell
  has a pole, a direction of its own; skin that faces it is one lock, and skin that faces away is another. Each lock's
  lean is a direction square to its pole, carried from there to each fibre's normal, so neighbours in a lock agree
  whichever way the skin faces. One lock for all of a cell's skin could not: no lean runs all round a ball without a
  break. The lean goes where the skin goes, and is turned from its triangle's face to the shaded normal, so smooth
  shading does not bend it. Only then do the pull to a lock's middle and a fibre's own stray turn it, by at most 0.6
  radians: two fibres of a lock on skin that faces one way are at most 69 degrees apart. Where the skin curves inside
  a lock, its fibres follow the curve as well. A close woolly fibre has 9 segments, not 4, so its triangles are 2.25
  times as many.
- **A pulled skin keeps its fur short.** A fibre is at most 1.2 times, and its width 1.6 times, what the scale of the
  figure's `place` gives it, or what the skin's less stretched direction does if that is more. So fur grows with its
  figure or its own bone, and not with another bone or where a bent joint pulls the skin one way. Where the figure
  stands, or how far a bone carries the skin, does not change it: the pull is worked out from how much more each bone
  pulls one corner than another, not from the bent places, so what pulls both alike drops out. On a triangle
  too narrow to measure that direction, only the place counts.
- **Fibres are opaque ribbons**, drawn in the prepass and again in the lit pass where the depth is equal. Blended
  ones would need sorting among themselves, and would miss the depth that contact shadows, occlusion, decals, focus and
  smooth edges read. Opaque ones cost one shaded layer a pixel, and each stays about a pixel wide or more, so the edges
  hold without smoothing and grow soft with `look.edges`. They run the lit shader's own fragment entry with their body's material.
  They take shadows but cast none: the body under them does. With `loom-rays` a shell in their place casts them, on hardware that traces.
- **Levels** follow a fibre's length on the screen: all of them from 14 pixels, fewer and wider below, none under
  1.5 or off the screen. That length is a middling fibre's. Whether a coat is off the screen goes by the furthest that any fibre
  of it may reach: the longest stray, arched, on skin pulled as far as its place and bones stretch it. Only where three bones
  pull one triangle apart at once can a fibre grow past that.

Bounds: 256 joints a mesh, 1024 figures and 2,000,000 bent vertices a frame, later figures left out; 262,144 roots a
coat; 524,288 fibres a frame, past which every coat is thinned alike. Weights are cleaned and shared out to 1, a
missing `Skin` follows joint 0, a triangle with an index past the vertices is left out, and a figure whose place is not
finite is not drawn. A coat whose roots lie past its figure's mesh draws nothing, nor does one on a mesh whose vertices
pass the device's `max_storage_buffer_binding_size`: 128 MiB, or 3,728,270 vertices, on loom's own devices. The body
still draws.

GPU time on an Apple M4 at 1440x900, the median of 300 frames from submit to idle in `tests/gpu/perf.rs`, over an empty
scene at 3.3 ms, for a two-bone body of 4,160 vertices:

| Figures | Bent bodies | Coats | Fibre triangles |
|---|---|---|---|
| one close, about 680 pixels tall | +0.3 ms | +1.9 ms | 548,000 |
| 12 at mid distance, about 160 pixels tall | +0.7 ms | +1.2 ms | 249,000 |

## Fibres

One description grows fur, felt, yarn, hair, carpet, moss and grass, on a figure, a mesh or the ground, for a live frame and
for a film (loom#293). `Fibres` is a `Coat` and what a coat alone does not say. All of that is off by default, so
`Fibres::from(coat)` draws as `Device::coat` does, and that as before but for rounding.

```rust
pub struct Fibres {
    pub coat: Coat,
    pub tuft: f32, pub clump: f32, pub mottle: f32,                    // tufts: how wide, how gathered, how unlike in shade
    pub strays: f32, pub loose: f32, pub under: f32, pub short: f32, pub pale: [f32; 3], // shares that grow otherwise
    pub tip: [f32; 3], pub stiff: f32, pub droop: f32, pub thread: Option<f32>, pub rises: f32,
    pub thick: f32, pub finer: f32, pub bundle: f32, pub turn: f32, pub waves: f32, pub open: f32, // a film's alone
}
impl Fibres {
    pub fn wool() -> Self;
    pub fn risen(&self, pressed: f32, seconds: f32) -> f32;
    pub fn keep_clear(&self, vertices: &[Vertex], roots: &mut [Root], hard: &[Posed], clear: f32);
    pub fn film_roots(&self, vertices: &[Vertex], indices: &[u32], mask: &[f32]) -> Vec<Root>;
    pub fn curves(&self, vertices: &[Vertex], roots: &[Root], around: &Around) -> Curves;
}
impl Device { pub fn fibres(&mut self, fibres: &Fibres, roots: &[Root]) -> CoatId; }
pub struct Worn { pub at: Vec3, pub radius: f32, pub pressed: f32, pub wet: f32 }
impl Figure { pub fn worn(self, places: impl IntoIterator<Item = Worn>) -> Dressed; }
pub struct Around<'a> { pub worn: &'a [Worn], pub wind: Wind, pub time: f32, pub place: Mat4, pub hard: &'a [Posed], pub clear: f32 }
pub struct Curves { pub points: Vec<[f32; 4]>, pub colours: Vec<[f32; 3]> }
```

```rust
// once
let coat = gpu.fibres(&moss, &moss.coat.roots(&vertices, &indices, &[]));
// each frame: the caller keeps the places and lets them rise
for step in &mut steps { step.pressed = moss.risen(step.pressed, seconds); }
scene.figure(ground.worn(steps.iter().copied()));
// for a film
let curves = moss.curves(&vertices, &moss.film_roots(&vertices, &indices, &[]), &Around::default());
```

- **One seed, two levels.** `film_roots` begins with the very roots of the live coat, as `finer` is 1 at least, and a fibre's chances come from
  `Root::number`, its place in the list as it was scattered, so the first curves are the live ribbons: as long, of the same shade, in the same tuft, leaning the same way.
  `src/fibres/` works out on the CPU what `comb.wgsl` and `dress.wgsl` do on the GPU, and
  `src/device/figures/tests/dressed.rs` holds the two together, fibre by fibre; `locks.rs` does so for `nearest_lock`,
  whose sum in the shader is the one wool had before there were `Fibres`, at any distance from the mesh's middle, so no
  coat changes its tufts. The film adds in the order that Metal gives that sum, and finds the same lock for the same place
  however many locks off. A compiler that adds in another order may choose the other of two locks that are equally near to a
  rounding, and that rounding grows with the distance: over a quarter of a million locks off it is some hundredths of a lock.
  A lock's own curves differ from the live coil: only which fibres share it, where it lies and how it leans are the same.
- **Normals** need not be one long. Each corner's is made so before the three are mixed, and one too short or too long to tell its
  way stands for straight up: in a film, on a rigid mesh and on a skinned one alike.
- **Curves** are plain data, 15 points a fibre from root to tip, the first right at the root, each a place and half the thickness, and one linear colour a
  fibre, in the mesh's own space at rest. `loom-trace` draws them and names no other crate (R11). The colour leaves out the
  material's and the instance's tint, and the darker root that a live ribbon has, as a film finds that shade itself. One call
  takes the first 4,194,304 roots that have a length (`MAX_CURVES`), and leaves out a fibre whose place or colour is no number.
- **Wool** (`Fibres::wool`) is the approved recipe for a body about 1.5 m tall: locks 30 mm long in tufts of 9.4 mm, each a
  bundle about 1 mm in radius that turns 4.6 radians on average and opens at its tip, a third of them waves; 28 % of the
  fibres are a short paler coat that hides the skin between the locks, 4 % stray alone and 2 % stand loose. That is 380,000
  fibres a square metre in a film and one for fifteen live, which is not for an extreme close-up.
- **Pressed and wet** are balls in the mesh's space at rest, 256 a figure at most, which the caller hands in with each frame or
  film. Pressed fibres lie down, away from the middle; wet ones darken and draw together in tufts, on fur without tufts too. A
  film's lock then closes on its own middle line, and locks of one wider tuft lean together.
  `risen` tells how much of a press is left after a time, by the description's own `rises`.
- **Wind** is the scene's (`Scene::wind`), read at each root, so gusts cross a lawn. `stiff` is 1 by default, which no wind
  bends, and a film's `place` without an inverse stands in none. `Motion` does not know of it: fibres that only the wind
  moves count as still.
- **Clear of hard parts.** `keep_clear` shortens live roots, and `Around::clear` a film's curves, about the root, until a fibre
  reaches at most the larger of its root's distance less `clear` and a quarter of that distance. So long fibres stay off and
  a short nap goes up to the edge. The live reach is the furthest that wind or weight could take it. Nothing grows inside, and
  at a `clear` of 0 fibres still stop at the part. `Touchable::ground` is solid straight down from its triangles, without end: nothing
  grows in it at any depth, and beside it a fibre stops at the side that goes down from its open edge. A coat seen from afar draws fewer and wider ribbons: `Root::widest` ends that
  widening for the roots beside a part, so their edges keep clear from any distance. A root keeps its number when others are
  taken out, so it stays the same fibre: call `keep_clear` again for another part, and the first one is still kept clear.
- **Yarn** has its fibres along its thread: `thread` lays them the way the mesh's `u` runs, turned by an angle.
- **Ground** is thinned whole, by the distance to its middle, as any coat is: cut it into tiles.
- `Touchable::with_coat` takes `Fibres::coat`, and knows nothing of what is pressed.

```console
$ cargo run --release -p loom-render --example fibres          # target/fibres: fur, wool, felt, yarn; moss and grass; curves
$ cargo run --release -p loom-trace --example wool from=target/fibres/wool out=target/fibres/film-wool
$ cargo run --release -p loom-trace --example wool from=target/fibres/wild out=target/fibres/film-wild
```

## SDF modules

A caller may hand loom a WGSL module that exports `SDF_SIGNATURE`. `SdfModule::new` parses and validates it
with naga and refuses a module without that exact function, naming the signature. `sample` evaluates it on the
GPU at each point of a lattice, for `loom-procgen`'s baker (`Samples`). loom ships no such module beyond its
test shape's.

## Modules

Each pass is a module: one Rust file in `src/modules/` and one WGSL file. A module is made once by its own
`new(&mut Device, …)` on the caller's device; it makes the targets it writes, shows them as `pub` fields, and
takes the `Target`s it reads. A frame is opened by `device.frame(&scene)`, holds one encoder, and is submitted
once by the caller; each module's `record` adds its passes to it. The device owns every target, makes it on its
first use, and makes the screen-sized ones again after a `resize`; a module asks the frame for a target's view while it records, so it never
holds a dead texture. `recipe` holds what a module builds with (below), and `wgpu` is
re-exported so a game's own module builds against our version. A module names no other module: they meet only
through the targets handed to `new` (`.drover/arch.toml`).

`src/modules/<stem>.rs` defines `pub struct <Stem>` (the stem in UpperCamelCase). `src/modules.rs` lists the
modules and is written by `ci/gen` from that folder, never by hand: a new module is its file plus a run of
`ci/gen`, and `lib.rs` is not touched. A conflict in `modules.rs` is fixed by running `ci/gen` again
(`../hotspots-2026-12-14/`).

`recipe` describes a pass as data. A `Binding` is what a shader reads at one binding, a list of them a bind group's
layout. A `Recipe` is a pipeline: `Recipe::fullscreen` and `Recipe::mesh` fill in all that a pass does not change.
`FullscreenPass` is a whole post pass: its own reads at group 0, the scene at group 1 and the effects at group 2
when it asks for them (`Shared`), and one `record` with the targets to read; a `Uniform` binding is its settings, a
`Sampler` binding a linear sampler and a `Compare` binding a shadow map's, all its own. `record_into` draws into
several targets of one format at once. `FullscreenPass::on_use` makes the pass of an effect a scene may leave off, with
no pipeline before its first record, and `Recipe::screen` its recipe from a fragment shader over `EFFECTS` and
`SCREEN`, the triangle and the helpers such shaders share. `Casters` is the depth-only passes of a shadow map.
A `Step` is one step of a fullscreen effect as data: its pass, the `Features` it is `on` for, and its `draws`, each
what it reads and what it writes. A `Read` of a target nothing wrote (`Read::wrote`, `Read::last_wrote`) is
`Device::blank`, one texel of zeros. A `Write` may be copied over other targets after the draw, so a step can replace
what it reads, and may be left out of a frame that has not written a target. A module of such effects holds its steps
and its `record` runs them.
A `Surface` is a pass over the scene's surfaces as data, and a `SurfacePass` its pipelines for meshes, bent meshes and
fibres, each made on its first use. `Lit` and `Prepass` each hold two, for a scene without their effects and with them.
`shaped` is the one builder under every render pipeline, the HUD's in `loom-ui` too: a `Shape` names the vertex entry
point, the topology and the vertex buffers, each made by `rows`. `compute` is the one builder of a compute pipeline.

A group of settings a caller gives (`Look`'s effects, `Coat`, `LampShadows`) is a `settings!` table in the source, one
row a field: its doc, its type, its default, and after `=>` what a scene keeps of a given value. `defaults!` is the same
table without what a scene keeps (`Emitter`, `Cutaway`). The default modules are one `default_modules!` list in
`gpu.rs`, in the order they record.
`uniform`, `filled`, `sampler`, `upload_2d` and `read_texture` make and read the buffers and textures.

```rust
let shader = wgpu::include_wgsl!("vignette.wgsl");
let recipe = Recipe::fullscreen("vignette", shader, device.format(output));
let pass = FullscreenPass::new(&device, &[Binding::Texels, Binding::Uniform], Shared::Nothing, recipe);
// and each frame
pass.record_with(frame, Attach::clear(output), &[self.image], [self.strength, 0.0, 0.0, 0.0], 1.0);
```

Built, in the default list's order (`DefaultModules`, the list `render` records):

| Module | Reads | Makes | Records |
|---|---|---|---|
| `Shadow` | | `map`: depth, 2048 x 2048, 3 layers | `shadow` three times, one a cascade, the casters whose shadow the eye may see there |
| `Lamps` | | `map`: depth, 512 x 512, 6 layers a light | `lamps` six times a shadowed point light, the casters that face of its cube may see; nothing without `lamp_shadows` |
| `Cover` | | `map`: depth, 1024 x 1024 | `cover`, the casters from straight above, 64 metres a side, every eighth frame and when the eye has moved on by a few metres; nothing without weather |
| `Prepass` | | `depth`, `normal` | `prepass`, the scene's draws, then its fibres; with a cutaway and `with_effects`, the instances it may open (`Pass::draw_cut`) and every fibre go through a shader that dithers, the rest (`Pass::draw_uncut`) do not |
| `Contact` | depth, normal | `shade` | `contact`, one draw; nothing without `look.contact` |
| `Decals` | depth, normal | `paint` | `decals`, one draw a run of decals that share a texture; nothing without a decal |
| `Ao` | depth, normal | `occlusion` | `ao`, one draw; with `look.soft_occlusion`, one at half the size and one that blurs it back up |
| `Lit` | depth, the shadow map, occlusion | `hdr` | `lit`, the scene's draws, then its fibres: the material model with sheen, fibre and normal map |
| `Bounce` | hdr, depth, normal | its own two targets, one the screen quartered | `bounce` three times: gather, spread, add into hdr; nothing without `look.bounce` |
| `Sky` | hdr, depth | `share`: the sky's part of the hdr, written only by a pass that blends pixels; `open`: which pixels are shown as they are painted, the sky's and a `Cel`'s | `sky`, one draw where the depth is clear; with a `Cel` and something translucent or shafts also `open sky`, from the hdr's alpha into `open` |
| `Shafts` | hdr, depth, the shadow map, the `light` before the sky and the sky's `open` when given | its own, the screen halved | `shafts` twice: march, add into hdr and, before the sky, into `light`; nothing without `look.shafts` |
| `Transparent` | hdr, depth, the shadow map, the sky's `open` when given | `light`: what stands before the sky or a `Cel`, without what is behind it | `transparent`, into hdr and `light` at once, one draw a translucent instance and a run of particles; nothing without either |
| `Reflections` | hdr | `seen`: the image as the frame leaves it here, for the water of the next frame's `Lit` (`Lit::with_reflections`) | no pass: `Frame::keep`; nothing without `look.reflections` |
| `Motion` | depth | `moved`: how far each pixel went since the last frame beyond what the eye's movement explains, as a part of the image's sides | `motion`, the instances the eye sees that moved, then their fibres, where the depth is equal; nothing without `look.edges` or `Device::follow_moves`, or in a frame in which nothing moved |
| `Settle` | hdr, depth, the sky's `share`, `light` and `moved` when given | a settled image and the history of each | `settle`, one draw into all of them at once, each swapped with its image and kept as the next frame's history, `light` only when the frame has any; nothing without `look.edges` |
| `Focus` | hdr, depth, the sky's `share`, `light` when given | four images of half the size, a blurred image of each | `focus` twice: the blur gathered at half the size, then joined to the sharp image along the depth, all drawn at once and each swapped with its image, `light` only when the frame has any; nothing without `look.focus` |
| `Falling` | hdr, depth, the cover map, `light`, the sky's `share` | `open`: how much of each pixel is sky | `falling` twice, after the hdr is settled: `open` from the hdr's alpha, then one draw for drops and one for flakes, into hdr, `light` and, when a pass wrote it, `share` at once; nothing unless it rains or snows |
| `Bloom` | hdr, the sky's `share` when given | its own five targets, the screen halved 1 to 5 times, and a glowing image of each | `bloom` ten times: the threshold, four downsamples, four upsamples, then hdr with the glow added by `intensity`, and `share` when a pass wrote it, swapped with their images |
| `Exposure` | hdr, depth with a mask | `ev`: 1 x 1, the exposure in stops | `exposure` twice: 32 x 32 lit pixels are read, then their log mean luminance sets `key / mean`, clamped to `min` and `max`, moving `adapt` of the way each frame (the first frame at once); with `min` equal to `max` it stops once submitted frames have brought it there |
| `Grade` | | `lut`: the table's offset from identity | no pass: writes the caller's lookup table (`Grade::new`, `mood`) by `strength` into `lut` when either changed |
| `Tone` | hdr, the output, `ev`, `lut`, `light` and the sky's `share` when given | | `tone` twice: exposure, tone mapping and the grade in sRGB, then FXAA; under a render scale also `enlarge`, into the output |

A list may leave bloom, exposure or grade out: bloom leaves its image in hdr, and a `Tone` given no `ev` or no
`lut` reads a zero target, which is no exposure change and no grade. The pixels of the sky and of a `Cel` (hdr alpha 0) are not
measured, exposed or tone mapped; bloom and the grade reach them. What the transparent pass, the shafts and the
weather put before them is exposed and tone mapped as it is before a surface, and what is behind it is not. A list of the caller's own hands `Sky::open` to
`Shafts::with_open` and `Transparent::with_open`, without which they know only the sky. Exposure
adapts per frame, not per second.

## Effects

Every effect is off until the scene of the frame asks for it. A scene that asks for none records the default list
above without `Lamps`, `Cover`, `Contact`, `Decals`, `Bounce`, `Shafts`, `Transparent`, `Reflections`, `Motion`, `Settle`, `Focus` and `Falling`, through the plain prepass and lit pipelines (`recipe::LIT_PLAIN`):
no pass, no target and no pipeline is made for an effect before its first use, and its first frame pays for them.
`Prepass::with_effects` lets a cutaway cut the depth; a list that leaves it out draws the scene whole.
`Lit::with_effects` hands the lit pass the targets it then reads; a list that leaves it out draws no decal,
lamp shadow, contact shadow, environment light or mask. The effects uniform is written every frame, so a module of
the caller's that binds it (`Pass::bind_effects`) reads zero counts when the scene asks for nothing.
`Lit::with_traced` takes the sun's shadow from a target of the caller's in each frame that wrote it before the lit pass, and from the map in every other
frame. Nothing in `Look` turns it on or off. It replaces the contact shadows, and the shadow map as well where the frame also cleared the small map it is given for that; otherwise
a surface has the shadows of both. `Lit::trace` is the same for a pass that is in a list already. `DefaultModules::record_around` runs such a pass just before `Lit`, and `Motion` before it, so that the pass can look for its own last image. Shafts and translucent things go on reading the map,
and so does skin for the sunlight that goes round it or through a thin part.
`Exposure::with_effects` takes the depth, so the exposure measures only what a mask shows in sight;
`Tone::with_effects` takes `Transparent::light` and `Sky::share`, without which effects before the sky are neither
exposed nor tone mapped.

A pixel is all sky or all surface until `Settle` or `Focus` blends it. From there three images go through the same
blend with the same weights: the hdr, `share` (the sky's part, its alpha how much of the pixel is sky) and `light`
(what stands before the sky, black over a surface). What is left of the hdr is the surfaces' part. `Tone` exposes and
tone maps that part and `light`, each at the brightness it had before it was thinned by the blend, and adds the sky's
as it is, so no silhouette is brighter or darker than both its sides. A pass of the caller's between `Settle` and
`Tone` that blends the hdr must blend the other two alike, and one that adds to the hdr adds the same into `share`
times its alpha, as `Bloom` does. `Falling` blends its drops into all three: in `light` their colour times how much
of the pixel is sky, in `share` no colour, so they only thin it. A target holds this frame's image only when `Frame::wrote` says so, and
a history is a frame old only when `Frame::last_wrote` does; after a frame with no light before the sky, `Settle` blends
with black.

```rust
impl Scene {
    pub fn emitter(&mut self, emitter: Emitter);
    pub fn translucent(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]);
    pub fn decal(&mut self, decal: Decal);
    pub fn cutaway(&mut self, cutaway: Cutaway);
    pub fn visibility(&mut self, visibility: Visibility);
    pub fn lamp_shadows(&mut self, shadows: LampShadows);
}
pub struct Emitter { /* seed, at, time, stop, burst, count, life, scatter, velocity, spread, gravity, drag, colour, size, blend, lit, soft */ }
impl Emitter { pub fn fire(seed: u64, at: Vec3, time: f32) -> Self; /* and smoke, magic, particles */ }
pub struct Translucent { pub colour: [f32; 4], pub glow: [f32; 3], pub edge: f32 }
pub struct Decal { pub place: Mat4, pub colour: [f32; 4], pub soft: f32, pub texture: Option<TextureId> }
pub struct Cutaway { pub points: Vec<Vec3>, pub radius: f32, pub soft: f32, pub clearance: f32, pub strength: f32 }
impl Visibility { pub fn new(texels: Vec<u8>, size: (u32, u32), origin: Vec2, extent: Vec2) -> Option<Self>; }
pub struct LampShadows { pub count: u32, pub near: f32 }
```

- **Particles** are a pure function of an emitter's `seed` and `time`, worked out on the CPU each frame, so a
  simulation never sees them and a rewind shows the same fire. They face the eye, fade where they meet a surface,
  and are sorted with the translucent instances, farthest first. Alpha and additive share one premultiplied blend.
  At most 1024 an emitter, 8192 a frame in the order the emitters were added.
- **Translucent meshes** are lit by the ambient and the shadowed sun, are sorted by each instance's origin, cast no
  shadow and write no depth.
- **Decals** tint the albedo of what lies in their box before it is lit, so shadows and lamps fall on them. A face
  turned from the box's y axis is not painted. At most 128 a frame.
- **A cutaway** discards by a screen dither in the prepass; the lit pass then draws only what matches the prepass's
  depth, so the two always agree. The shadow passes never see it. From above, geometry below a point's height stays,
  so the floor does too. What `Scene::draw_whole` and `Scene::figure_whole` draw is never cut, a coat included: a
  wall opens and the body beside it keeps its head. At most 16 points.
- **The visibility mask** is `UNSEEN`, `REMEMBERED` or `SEEN` a texel, blended between texels: unseen surfaces are
  black, remembered ones grey, and particles show only where it is seen. The sky is not masked. The exposure
  measures only what is seen, and holds while nothing is. At most 2048 a side.
- **Lamp shadows** go to the point lights nearest the eye, at most `MAX_LAMP_SHADOWS` (4). Each costs six passes,
  one a cube face, over the instances that face may see.

A number that is not finite counts as zero, an emitter's `stop` too: only `None` never stops. An effect left with
nothing to show is dropped.

## Look

`Scene::look` sets how the frame is finished. Each field is off by default and cleaned as the effects are.

```rust
pub struct Look { pub environment: Option<EnvironmentLight>, pub contact: Option<ContactShadows>, pub bounce: Option<LightBounce>, pub shafts: Option<SunShafts>, pub soft_occlusion: bool, pub edges: Option<SmoothEdges>, pub focus: Option<DepthOfField>, pub reflections: Option<WaterReflections> }
pub struct EnvironmentLight { pub ground: [f32; 3], pub diffuse: f32, pub specular: f32 }
pub struct ContactShadows { pub length: f32 }
pub struct LightBounce { pub strength: f32, pub radius: f32 }
pub struct SunShafts { pub density: f32, pub reach: f32 }
pub struct SmoothEdges { pub history: f32 }
pub struct DepthOfField { pub distance: f32, pub range: f32, pub blur: f32 }
pub struct WaterReflections { pub strength: f32, pub reach: f32 }
```

- **Environment light** adds the scene's sky and horizon above and its lit `ground` below to the flat ambient: by
  the normal, and by the mirrored direction, sharper the smoother the surface. Water keeps its own sky reflection.
- **Water reflections** follow the mirrored ray from each pixel of `Water` through this frame's depth for `reach` metres,
  and show the last frame's colour where it lands, particles and fires too. Only water pays for it. A second, mirrored
  draw of the scene would cost about a second lit pass and know one height of water. A ray that leaves the image, or meets
  what no eye ray sees or what was out of the last frame's view, shows the sky's colour as without it. Nothing level with
  the water or under it is met, so open water looks as without it at any height. `strength` is the share seen looking straight down, where
  real water shows almost nothing: a view from above needs it.
- **Contact shadows** march the depth towards the sun for `length` metres. They darken the sun only.
- **Light bounce** gathers the lit colour around each pixel within `radius` metres. It sees only what is on the
  screen, and takes the receiver's colour from its lit colour, as no target holds the albedo.
- **Sun shafts** march each eye ray through the shadow cascades for `reach` metres.
- **Soft occlusion** gathers the ambient occlusion at half the size and blurs it back up, among pixels at a like depth.
- **Smooth edges** is temporal: the camera moves by a part of a pixel, 16 places in turn, and each frame is blended
  into the last ones at the place the depth says a pixel was, held within its neighbours' colours. The last image is read
  with a Catmull-Rom filter, as a plain read would blur it again each frame the camera moves. The hdr, `share` and
  `light` are sharpened by one factor, the largest that leaves no part of the light below 0. Multisampling
  would make every target and pipeline multisampled, a game's own modules too; a filter as SMAA needs lookup
  images and sees one frame only. This also averages the noise of the dithered passes. It takes some frames to
  settle. Only a submitted frame takes its place in turn: one without a picture, or dropped, leaves it to the next.
  FXAA still runs after it. A pixel
  that is not a finite number is left out, in the frame and in the history, so a shader's mistake lasts one frame.
- **A cut** to another view starts with `Device::cut`: the last frames are forgotten, so nothing of them shows in the
  next, the exposure is there at once, and the frames after it are those a new device would draw.
- **What moves is smoothed too**, with nothing asked of the caller: the device keeps the last frame's instances, bent
  vertices and fibres, and `Motion` draws how far each pixel went, for `Settle` to look there for its history. It
  draws only what may have gone more than 1/32 of a pixel, by its place, its bones, its blink or its lean in the
  wind. An instance is known by its mesh, its material and its place among those of both: the same place in the list,
  or whichever stood exactly where it stands, or the nearest within its own width among the 17 listed about there. One
  that none of these finds, as in its first frame, smooths by the camera's motion alone. So keep the order of a list
  from frame to frame. Shadows and translucent meshes that move are not followed.
- **Depth of field** keeps `range` metres either side of `distance` sharp and blurs fully at twice that. A blurred
  far surface does not bleed over a sharp near one.

What each adds to a frame on an Apple M4 at 1920x1080, over 200 baked shapes at 8 ms, as the median of
`tests/gpu/perf.rs` on a quiet machine:

| Effect | ms | Effect | ms |
|---|---|---|---|
| environment light | under 0.2 | 64 decals | 0.1 |
| contact shadows | 1.4 | cutaway | 0.2 |
| light bounce | 2.8 | visibility mask | 0.7 |
| sun shafts | 2.7 | 4 lamps with shadows | 4 to 5 |
| soft occlusion | 1.8 | 20 fires and smokes | 1.9 |
| smooth edges | 1.2 | the whole `Look` at once | about 17 |
| depth of field | 2.4 | water reflections, a quarter of the image water | about 1 |

`Motion` adds 0.2 to 0.3 ms on an Apple M6 while 200 shapes or 12 coated figures move, and nothing while all is still.
Smooth edges and depth of field each blend one image more in a frame with shafts, particles or translucent meshes.
The whole `Look` at once takes that frame to about 26 ms, past the 60 frames a second target: a game picks from it.

## Usage

```rust
let mesh: MeshId = gpu.mesh(&vertices, &indices);
let cloth: MaterialId = gpu.material(&Material { colour, sheen, roughness, fuzz, fibre, stylised: Stylised::default() });

let mut scene = Scene::new(eye, Light { towards, colour: light }, sky, ambient);
scene.draw(mesh, cloth, &[Instance::new(place, tint)]);
gpu.render(&scene)?;
```

A game with a pass of its own makes it once on `gpu.device`, from the targets of `gpu.modules`, and each frame
records the modules it wants in its order:

```rust
let Some(mut frame) = gpu.device.frame(&scene)? else { return Ok(FrameStats::default()) };
gpu.modules.lit.record(&mut frame);
gpu.modules.sky.record(&mut frame);
outline.record(&mut frame);
gpu.modules.tone.record(&mut frame);
frame.submit()?;
```

`render` and `submit` wait until the GPU has finished the frame, so the CPU and the GPU take turns, and `gpu_ms` is
that whole wait. `render_ahead` and `submit_ahead` draw the same images and wait only while more than
`FRAMES_IN_FLIGHT` frames are unfinished, the new one among them: the CPU can prepare a frame while the GPU draws the
one before. There `gpu_ms` is only what was left to wait, not a frame's GPU time, and a failed wait may be an earlier
frame's. A frame `wgpu` refuses (it used a destroyed buffer, say) goes to the device's error handler, and both calls
still return its stats. `pixels` waits for the last frame whichever call drew it. A caller may mix the two.

A module that begins its own passes, an overlay drawn last into the output after `tone`, takes
`frame.output()`: the frame's encoder, the output's view (the window's image on a window) and its format. Its
passes are not in `recorded()`.

`Gpu::offscreen` and `pixels` render to an image with no window, for tests and for a caller's screenshots.
`Gpu::recording` is the same code on `wgpu`'s noop backend (decision 004): no GPU, every pipeline, bind group
and pass still validated, and `device.recorded()` the last frame's passes, their targets and draw counts in
order; its `pixels` is an error.
`Device::offscreen_with`, `on_window_with` and `recording_with` open a device with what a function makes of the GPU and of what this crate would ask. On one with ray queries a
mesh's buffers can also build a shape. `Gpu::from` puts the default list on any such device. This crate never turns them on: only `loom-trace` and `loom-rays` can (R5). What both need to know lies here, as one list for both: `has_ray_hardware` and
`radv_emulates` (`src/rays.rs`) tell a GPU with ray hardware from one that traces in software, by the sign of each maker (decision 011).
`Gpu::offscreen_linear` tone maps into 16-bit floats and not into eight bits of sRGB, for a film's master: `linear` reads that image, and
`develop_linear` finishes light into it. Each kind of device reads its own image alone; the other call is an error.

A fibre texture's rgb is a tangent-space normal and its alpha the fibre's shade. `Device::surface` registers
a `PbrSurface` (metallic/roughness PBR with optional HDR emissive glow and UV or world-space triplanar normal
detail). `Device::water` registers an animated `Water` material whose shader reads `vertex.colour[3] *
instance.tint[3]` (normalised to `0..=1`) as shallowness: `0` renders `deep` open water, mid values blend
toward `shallow` with bed caustics, and values above `0.79` (including the usual `255` vertex alpha with
`tint[3] = 1.0`) enter the shoreline `foam` band; open-water meshes set vertex alpha (or `tint[3]`) below
that band. The three shadow cascades cover 0 to 8, 8 to 30 and 30 to 120 metres along the eye's frustum at
the default 120-metre reach, and both cascade bounds and their normal-offset bias scale proportionally with
`Scene::with_shadow_range` (clamped to `12..=2000` metres, independent of world altitude). Each cascade moves by whole
texels of its map, so a still shadow's edge does not crawl as the eye moves along. Ambient occlusion
darkens only the ambient light, the shadows only the direct light. Up to `MAX_POINT_LIGHTS` (16) nearest
active `PointLight`s with finite positions illuminate surfaces each frame, `Scene::with_time` wraps the
animation clock modulo 4096 seconds on the CPU with matching periodic water-wave and cloud-drift phases so
wrapping is seamless while preserving `f32` precision, and `Atmosphere` adds horizon scattering, distance
haze, solar glow and time-drifting clouds when enabled (`Atmosphere::none()` leaves flat sky and surfaces
untouched). `Scene::with_night` brings out stars, darkens the clouds and fades the sun's glow; at 0 the sky is as before. `Scene::with_moon` says that the light is the moon: its disc is then a moon, as far as it is night, and never the sun's, so a sun that is still up at dusk keeps its own disc among the first stars. No patch of stars repeats: each cell of the sky has its own draw from an integer hash. What the light's direction does to the clouds and the fog fades with the light once its strongest channel is below 1, so a light of no colour may change its direction unseen. `Scene::wind` sets one wind for the frame, still by default. An instance with a `sway` leans down it, however it is turned and
however its axes are scaled, for its height as far as its `sway` times what the speed gives, on top of its own swing by `wobble`; gusts cross the ground as waves, so a
field moves in bands. They follow `Scene::with_time`. The device works each lean out once a frame at the instance's origin,
before anything is drawn, so the image, the shadows and the culling agree and a mesh of many plants leans as one. Particles
drift with it by their `drag`, and water's waves grow steeper. Water breaks the light's own reflection into sparkles whose brightness levels off, so a low sun never whites it out. Up to 10 metres its waves and ripples repeat; from 30, where many repeats would be in view, they are drawn from a hash and do not. Past 10 metres a wave fades by its own length in pixels, from 14 down to 2, and what fades widens and softens the glint by as much, so its light changes by no more than about a quarter with distance. The waves' and the clouds' own direction does not follow the
wind: turning it would swing the whole pattern round the world's origin.

`Scene::weather` lets it rain and snow and shows what has fallen. `rain` and `snow` are what is in the air: at most
9,000 drops and 6,000 flakes in a box before the eye, carried by the wind, and rings where drops meet water. `wet` and
`lying` are what is on the ground: darker, smoother surfaces with puddles where they are level, and snow on what faces
up. The four are apart so that ground soaks, dries and thaws at the caller's pace. A depth map from above keeps dry what
stands under something, up to 32 metres round a place before the eye and 80 below it; further off everything is open. What the caller
does not draw, such as a roof it lifts off, shelters nothing. A wall is dry right up to a roof of any thickness, and what
faces down is always dry, but what faces up less than 40 cm below something counts as open, so grass and other low things
shelter nothing. Snow hides the polish, metal and sheen of what it lies on. The light and the sky stay the caller's: an overcast day is
a dimmer, greyer `Light`. Bent meshes and fibres take less snow and fewer puddles. Water does not freeze. A frame
without weather takes the same shaders as before; full rain or snow adds about 2 ms on a busy M4 at 1080p.

On a window, `device.frame` is `None` while there is no picture to draw into: the window is covered, its screen is
locked or asleep, or its surface was lost or had to be fitted again. `render` skips that frame; `pixels` reads
offscreen images only. What was written until then, the caller's own meshes and textures too, is sent all the same, or
`wgpu` would keep it until the next submit and grow by gigabytes on a locked screen. So a caller may ask again as often
as it likes. Nothing paces a loop without a picture, though: one of its own should rest when `device.missed()`, the
frames in a row that had none, is more than 1, as `loom-app` does.

The frame is written before the picture is asked for, and not after: that wait, which is long when the display holds the
program back, then stays where it was in `cpu_ms`, a window's image is held no longer than it takes to record, and
uploads outside the frame are sent as well.

### What is drawn, and how large

`Device::frame` gives every instance a ball it stays inside, sway and blink included, and each pass draws only the
instances whose ball it may see; an unseen gap of up to 8 is drawn rather than split into two calls. The eye's passes
test the ball against the frustum. A cascade leaves out a caster that is outside its own map, one whose shadow
falls away from the frustum, and one an earlier cascade holds whole, since no pixel in that shadow looks further.
For the last to be true every cascade is as deep as the deepest. `Pass::draw_through` does the same for a
module's own matrix, and `Pass::draw_casters` for a shadow map of its own.

`Scene::draw_shadowless` draws what `Scene::draw` does and leaves it out of the sun's and the lamps' shadow maps: for
grass or a far wood, whose shadows cost more than they show. It still takes shadows, and contact shadows and
occlusion, which read the depth, still see it.

Asking costs the processor something for every instance, so it is asked once a frame: one sweep over the balls, four at a
time, for the eye and one for the sun's three cascades, and every pass reads its runs from the answers. A ball is made
again only where one of its 16 neighbours in the list has changed since the last submitted frame. `ci/steady` counts the
instructions of one more frame on the noop backend, by callgrind, so that a busy machine does not decide it. The
nightly `steady` gate fails past the limits in that file.

Two costs came in, one after the other. The one of #342 lies between 0008204, a trial merge that already drew only what
is seen, and 21e3f87. Medians of 30 frames in millions of instructions, as Apple silicon counts them, for
the scenes of `examples/steady.rs`; c4d6cba is the commit before 2f7222d (#245), and 118d8e8 is #226:

| Scene | 0008204 | c4d6cba | 2f7222d | 118d8e8 | 21e3f87 | 21e3f87 without `Moves` | now |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `home`: 60 draws of 20 | 2.49 | 2.49 | 2.52 | 2.52 | 2.52 | 2.53 | 1.82 |
| `smooth-home`: the same with smooth edges | 2.54 | 2.54 | 2.57 | 3.44 | 3.44 | 2.58 | 1.88 |
| `room`: 100 draws of 6, three lamps with shadows | 6.69 | 6.75 | 6.74 | 6.80 | 6.78 | 6.81 | 5.59 |
| `farm`: 40 draws of 250, in rows | 7.42 | 7.50 | 7.84 | 7.76 | 7.78 | 7.77 | 4.11 |
| `smooth-farm`: the same with smooth edges | 7.54 | 7.55 | 7.76 | 11.90 | 11.93 | 7.81 | 4.21 |
| `scattered`: the farm's 10,000 in no order | 7.83 | 7.82 | 8.06 | 8.03 | 8.11 | 8.04 | 4.70 |
| `swaying-farm`: the farm with every instance in motion | 7.50 | 7.44 | 8.73 | 8.74 | 8.66 | 8.65 | 4.66 |

With smooth edges it is #226: `Moves::new` looks for every instance that is seen in the last frame, and took 34 % more of
`smooth-home` and 53 % more of `smooth-farm`. The wind of #245 passes over every instance in `Air::bends` and took 17 % more
where all of them sway, about 4 % where none do. 21e3f87 costs no more than #226 did.

The older cost is that of asking at all, which came with fcac215 (#206) and which 0008204 already had; c6e96f2 is the last
commit that drew every instance in every pass. In millions by callgrind on x86-64, counted before every instance of
`home` and `scattered` had a place of its own, which moves a count by less than 1 %:

| Scene | c6e96f2 | fcac215 | now |
| --- | --- | --- | --- |
| `home` | 1.44 | 2.89 | 1.55 |
| `smooth-home` | 1.54 | 2.94 | 1.61 |
| `room` | 6.90 | 6.80 | 5.43 |
| `farm` | 1.72 | 10.90 | 2.85 |
| `smooth-farm` | 1.82 | 10.94 | 2.96 |
| `scattered` | 1.72 | 11.24 | 3.39 |
| `swaying-farm` | 1.72 | 10.90 | 3.96 |

An instance cost about 170 instructions a frame before anything was asked of it, about 1,090 at fcac215 and costs about
280 now. The rest is what drawing only what is seen costs, and it is most of the frame only where 10,000 instances share
40 draws and no driver runs below. The time does not follow the count: on one x86-64 machine a whole `farm` frame took
1.04 ms at c6e96f2 and takes 0.86 ms now, and a whole `home` frame 0.134 and 0.142 ms.

`shadows_in_turn` leaves one of the two far cascades as the last frame drew it, matrix and map, each by turns. A frame in
which the sun or any nearer cascade moved by more than a fiftieth of its size draws all three, since a caster a nearer
cascade held whole is not in the farther map. It is off until a game asks for it: a shadow more than 8 metres off then
lags what casts it by a frame, and a single frame after a change is not the final image. A frame dropped before `submit`
takes no turn.

`render_scale` draws the scene at a share of the output, and `Tone` enlarges it with a Catmull-Rom filter held within the
four pixels around. Whatever a module draws into `Device::output` afterwards, a HUD first of all, stays sharp.

A new share makes the scene's targets again, and the next frame still reads what the last one left: the exposure, the
smoothed edges and what water mirrors go on from there, so the picture does not flash.

### Holding a frame rate

A game turns it on once, and the scene is drawn smaller while frames run long:

```rust
gpu.keep_pace(Some(Pace::new(Rate::Sixty, 0.7)));        // 30 or 60, and the lowest share it allows

if let Some(pace) = gpu.pace() {                         // for a debug line
    println!("{} {:?} {:?}", pace.share(), pace.last_change(), pace.verdict());
}
```

It is off until then, and a game that never asks has the picture and the time it had. While it is on it sets
`render_scale` itself. The shares are `SHARES`: 100, 85 and 70 % of each side.

- **Down** a step once three seconds in a row had a quarter of their frames or more over 95 % of the frame's time. A
  frame counts for a tenth of a second at most, so a hitch or a long load is one frame among many. A quarter of a second in
  which neither the processor nor the GPU worked is a pause, such as a hidden window: what came before it is forgotten.
- **Up** a step after ten seconds in which the next step would have taken under 85 % of the time, reckoned as if all the
  GPU's work grew with the pixels. Each step up that had to be taken back makes the next wait twice as long, up to 160
  seconds, so a laptop that cools at the lower share and warms at the higher one does not swing.
- **Only when it helps**: fewer pixels must bring the frame in time, or the GPU must be the longer part and one step save a
  tenth of the frame. If not, the share stays and `verdict` is `Processor`.
- **Another size or a cut** starts the count over.

`Cost` is what each did, not what it waited. The processor's time leaves out the wait for the window's image, for
presenting and for the GPU; under `loom-app` it holds all of `App::frame`, else a host calls `turn_begins` and
`turn_ends`, or only the time from `Device::frame` to the submit counts. The GPU's time comes from two timestamps, where
the first pass begins and where the last into the output ends, read a few frames later without waiting: compute passes
before and a caller's own passes after are not in it. Once the GPU has told that the frame ended, the next frame copies its
stamps in a small submit of their own; in the frame's own commands Metal copies them before the last pass has written. `time_passes` stamps every pass and waits for each frame, so then
the frames are no longer drawn ahead; a pace uses its times while it is on. Where a GPU has no timestamps, only a frame
that is waited for has a known cost: with `render_ahead` the `verdict` is `Unknown` and the share stays.

On a window each picture stands for as many refreshes as `Rate::refreshes` says: two for 30 on a 60 Hz screen, four on a
120 Hz one. The frame is then drawn into an image of the device's own and copied to the window's that often, so the
screen's own refresh keeps the time and no clock does. Where no whole number of refreshes comes within a twentieth of the
rate (30 on 50 or 75 Hz), where the system tells no refresh rate, and on a page, a picture comes at each refresh as before.

`Pace` is plain arithmetic over costs handed in. A host with a loop or a clock of its own calls `after` and hands the share
to `render_scale`; anything else whose quality has steps can follow the same share.

`time_passes` turns on GPU timestamps for each render pass, and `recorded` counts the triangles of each: together
they say where a frame goes. A tiled GPU overlaps passes, so a time counts from when the pass before ended.

A module that times itself has `Frame::stamp_next` write where its next pass begins and ends into a query set of its own.
A pass stamps for one alone: one that `time_passes` or a pace stamps leaves the module's set as it was.

## Handing a scene out

A renderer with a GPU of its own, for the final frames of a film, takes the scene that this crate draws as plain data. Only
the device knows what a scene comes to: the wind leans its plants, bones bend its figures, and coats grow fibres on them.

`Device::hand_out` gives a `Handout`: the scene's own `Eye`, with its view and its projection apart; the eye, the lights and the air as `SceneUniform`, the `Look` and the `Weather`, every
copy as the wind leans it, each draw with its mesh and its material, a skinned figure's corners where its bones put them, the
fibres of each coat as points in the world with the coat's material, the colour of its tips and the way the skin faces at each root, the particles, the rain and the snow in the air, the decals,
and which lamps cast shadows. It runs the same compute passes that a frame does and
reads back what they wrote, so there is no second account of a pose to drift. A fibre's middle line is worked out here from the
combed strand, as `ribbon.wgsl` does, pressed, wet, drooping and blown ones too; tests lay the points over the drawn coat and hold each kind of
fibre to its ribbon. It draws nothing, and the frame after it is the
one that would have come anyway.

- Coats are thinned for the size of the device's picture, and one that is out of view is left out, as when drawn.
- `sway` and `blink` stay on each `Instance`, for the reader to bend the mesh by (`place.wgsl`).
- `falling` has each drop and flake where `falling.wgsl` puts it, worked out here by the same sums; a test lays them over the drawn
  ones. Those under a roof are there too, as only the GPU has the map of what stands above.
- A cutaway and a visibility mask are only told of, by `cutaway` and `masked`. Whoever cannot draw them can then say so.
- What passes a limit of one frame (`MAX_DECALS`, `MAX_PARTICLES` and the like) is missing here as it is in the picture.

`mesh_back`, `texture_back` and `finish` give what was uploaded and what a material was made from; `sky_around` draws the whole
sky with the shader of `Sky`, and refuses one that is too big for a buffer of this GPU to read back. `finish` gives each number of a
material as the shader gets it, held to what is finite and in range, and not as the caller wrote it. None of them copies anything before it is asked, so a game pays nothing. On a recording device each
is an error, as nothing was drawn there.

`target_back` gives a target as the last frame left it. A history that `Frame::keep` gave an image to is read from that image until the next frame
begins, so it is the same before and after. What a resize or a cut took gives None.

`Gpu::develop` goes the other way: it takes light that another renderer drew and finishes it with this list's own bloom, grade and
tone curve, so both pictures have one look. The exposure is given, as `stops`: `Gpu::stops` says what the last frame had.
So are the bloom and the grade, as `Settings`, since the list may be set for another frame by then; it keeps its own after. `Exposed` has
two parts of the light apart, as this list's own passes do: the `sky`, which is not exposed, and the `front`, which stands before the
sky and covers nothing (a pane, smoke, sparks, sunlight in the air). Light that covers nothing and is not in `front` would come out black.
The light goes into its targets by `Frame::fill`, which stands among the frame's passes and copies in the order it was called, and first saves a history that still waits
for what the target held.

## Picking

Picking runs on the CPU, with no GPU. `Ray::from_screen` turns a pixel, counted from the top left, into a world
ray through the eye's near and far planes. `pick` returns the nearest hit within `reach` metres: the ground,
which the caller gives as a height at a point (`None` off the map; a game passes its terrain's), or the id of
a `Pickable`, its mesh's bounds box placed by `place`. A thing with `pickable` false lets the ray through. Each
thing costs one box test. The ground is sampled every 25 cm along the ray, up to the reach or the nearest box,
then refined 20 times, so a few hundred things stay well under a millisecond a pick.

Kani proves that a ray has a start and a direction with no side over one, for near and far points up to 1e17 metres
off, over a contract for glam's `try_normalize` that a test holds the real one to (`src/pick/direction.rs`). A property
test moves an eye about and checks that a `Streamer` draws exactly the tiles in reach and gives back all it made.

## Touching

`touch` finds where any two things meet, on the CPU and with nothing read back from the GPU
(`../../decisions/012-touch.md`).

```rust
// once a thing
let body = Touchable::skinned(&vertices, &skins, &indices).with_coat(&plush, &fur_mask);
let palm = body.pose(Mat4::IDENTITY, &[])?.nearest(below_the_hand)?;
let body = body.with_names([("palm", palm)]);            // the caller's own words
let post = Touchable::hull(&outline.points, &outline.triangles, outline.round);   // a loom_physics::Outline
// each frame
let now = body.pose(place, &palette)?.after(&before, dt);
let hand = now.at(body.named("palm")?)?;                 // where it is, the way it faces, how it moves
let met = touch(&now, &leaf.drawn(&scene, one, &[])?, 0.5, Level::LIVE);
```

- **A `Spot`** is a triangle, by its number in the list the thing was made from, and the share of its corners, so it stays on the
  thing however that bends. On a ball or a capsule, `out` says which way out of the core it is; it stays square to the core as that leans.
- **A pose** is what is drawn: `pose` skins as the `figures` pass does, `drawn` adds the scene's wind, sway and blink, and `bent`
  takes vertices the caller moved. `after` tells a pose what came before it, and then `SpotAt::moves` is in metres a second.
- **Solid or sheet.** A mesh without an open edge is solid, seams aside, and in a pose that pulls a seam apart it is a sheet. One with an open edge is a sheet and has no inside: a
  thing is deep in it only where the sheet is inside the thing. Under `ground` and `heights` all is inside, straight down, so make the
  patch wider than what stands on it.
- **`gap`** is metres apart, or below 0 how far the deepest place of either lies under the other's surface. `at[1]` is
  `at[0] + way * gap`, and along `way` the second thing leaves the first, square to the faces that meet where two things just touch. Two sheets that cross are at 0. Of several
  places equally near or deep, one is given, the same one each time.
- **Two steps.** With fibres on either thing, `tips` is the gap between the outermost of both and `skin` the one under them; `reach`
  counts from the tips. The tips are a surface `Coat::tall` above the skin, by the mask as `Coat::roots` mixes it and by how the skin stretched,
  no more than the fibres drawn there grow with it ("A pulled skin keeps its fur short"), with a wall where the fibres begin and where the
  mask differs across a seam. That is a middling fibre on flat skin: a single one reaches from 0.4 to 1.6 times as far, one of wool from 0.3 to 1.9 times by
  how its coil is turned, and past a tight bend one that lies down stands out
  further, to about twice its length.
- **Two levels.** `Exact` is for film: a gap as right as an `f32` holds it, a depth within 0.1 mm or a thousandth of itself. `Within(e)` is for a
  live frame and never wrong by more than `e` metres, or than an `f32` can hold there, in the gap or the depth of either
  step. What has a corner just inside is so at both; where only edges cross, `Within(e)` may tell 0 for what is less than a third of `e` deep. The finer `e`, the longer it takes where two flat faces rest on each other: about ten
  times the time for a tenth of the error. Its `at` and `way` are those of the place it found, which may lie elsewhere than the exact one.
- **A ball or capsule** keeps its `round` under a turn and a move; of a scale that differs by axis, or a lean, it takes the longest axis.
  Its place is always on its outside. Where its core runs right through a thing, that is beside the deepest place of the core and as far off.
  Where several overlap in one hull, the gap is the way to the nearest outside of them all, from the place that is deepest under it. Such a crook
  takes longer: a few milliseconds live for a handful of parts, and up to about half a second exact.

An `f32` holds a tenth of a millimetre up to about a kilometre from the world's middle; past that both levels are as rough as the
number. A pose with a corner past 1000 km is `None`.

Cost, on a 4-core cloud machine (`cargo run --release -p loom-render --example touch`): a furred limb of about 12,000
triangles is posed in 1 to 2 ms. Both steps of it against a leaf of 3200 took 1 to 4 ms live, and 1 to 40 ms exact, the most when the
tips only graze. A capsule on mossy ground took under 0.1 ms either way. Give a live game a coarser mesh to touch than
the one it draws.

## Streaming

```rust
pub struct Tile<L> { pub x: i16, pub z: i16, pub lod: L }
pub struct Bands<L> { pub tile: f32, pub tiles: (i16, i16), pub bands: Vec<(f32, L)> }
impl<L, B, T> Streamer<L, B, T> {
    pub fn new(bands: Bands<L>, build: impl Fn(Tile<L>) -> B + Send + Sync + 'static) -> Self;
    pub fn new_with_origin(origin: (i16, i16), bands: Bands<L>, build: impl Fn(Tile<L>) -> B + Send + Sync + 'static) -> Self;
    pub fn update(&mut self, eye: Vec3, made: impl FnMut(B) -> T, gone: impl FnMut(T));
    pub fn settle(&mut self, made: impl FnMut(B) -> T);
    pub fn drawn(&self) -> impl Iterator<Item = (Tile<L>, &T)>;
    pub fn pending(&self) -> usize;
}
```

A game-blind streamer of grid tiles around the eye, render-side only: a game's simulation never sees it. Each
tile within a band's distance of the eye (tile centre, x and z) gets the first band's level; past the last band
it is dropped (`gone`, where a game frees its meshes). `build` runs on worker threads, so it must be a pure
function of the tile: a game passes `Terrain::chunk`, whose bytes are the same on any thread. `update` takes the
tiles built since the last frame (`made`, where a game uploads them) and never waits; every cell's coarsest level
is asked for first, and `drawn` gives a cell's own level once built, else its coarsest. `settle` waits for every
tile asked for, as a loading screen does. `tests/gpu/stream/mod.rs` holds the loading, dropping, byte-identical builds and
the coarsest fallback.

## Tests

`tests/gpu/modules.rs` runs on the recording device everywhere, Linux included: the default list's passes, targets
and draw counts in order, a test's own module between sky and tone, a list without bloom, exposure and grade, a resize then a second frame, and a
miswired module failing with `wgpu`'s message. `tests/gpu/effects/mod.rs` holds each effect's passes,
bounds and pixels, `tests/gpu/effects/look.rs` those of each `Look` field, `tests/gpu/effects/apart.rs` that sky, surfaces and light stay apart through every blend, and that a scene without effects draws the same picture before and after one with them. `tests/gpu/figures/` holds skinning, coats, the picking box, and that a figure is touched where it is drawn, bent and in the wind. The pixel tests assert relations between pixels (the sunward side is brighter; two renders of one scene are
alike, at most 64 bytes one level apart, since a busy GPU rounds the same light differently now and then; `tests/gpu/speed`: what each pass leaves out, the exposure that stops, the render scale and the pass times; `tests/gpu/post.rs`: bloom lights the pixels around a bright light only, exposure brings a dark and a
bright ground to a similar mean and adapts over frames, an identity table leaves the frame and a swapping one
swaps its channels), never a kept image, so they hold on any GPU. With `LOOM_GPU=required` a test fails when no
GPU adapter is found; CI sets it on the hosted macOS leg and the Windows job. Without it, as on the Linux leg,
the GPU tests report themselves skipped, and every shader still validates there.

`tests/gpu/handout.rs` draws what is handed out and holds it to the scene's own picture: a bent figure, a coat, the sky, a material of broken numbers, and light that goes out and is finished again, before an empty sky too. It also holds a fill to its turn among copies and passes, a kept image to its history before the next frame and after it, and every read of a recording device to an error.

The `tests.rs` under each module of `src/` hold it to a second account of itself over seeded cases: a particle to its
closed form, a coat's roots to the area of each triangle, the tiles in reach to a scan of the whole grid, a picking ray
to a march along it, a touch to the distance of a box, to nets of places on both things and, for the rough level, to the exact one, and a frame's figures, draws and passes to the lists written out by hand.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/mutants-render` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test").

Kani proves that what a caller hands in is safe to draw: `Coat`, `Root`, `Skin`, a mesh's triangles, `Cutaway`,
`Visibility`, `LampShadows` and an `Emitter`'s numbers (a `proofs.rs` under each module), and the laws in
`src/invariant_proofs.rs` and `src/kani_proofs.rs`. Their model of `posed` takes any share of a lean along z, so what
they prove holds for a lean in every direction. The nightly `kani-render` gate runs them. Properties hold a `Streamer` to its bands,
what is seen through to its order, and a shadow that is not drawn again to a near and recent one.

`tests/gpu/traced.rs` gives the lit pass a made-up shade, so it runs on every GPU: dark, it is the picture under a wall that hides the sun; light, that of a scene with no shadow; not written, today's. It does so for
the default look, a decal, wet ground and contact shadows, on plain, metal, water, stylised and coated surfaces. Skin and hair behind a wall are dark under it too, and skin keeps the light that goes round and through it. `tests/gpu/casters.rs` holds what a frame lends and what a device is opened with.

`tests/gpu/sdf.rs` bakes the test shape from its WGSL module and from Rust and compares them; `tests/gpu/stylised.rs`
draws each term alone and all off against a copy of the plain lit shader (`tests/gpu/today/lit.wgsl`).
It also draws a wall square to the camera with the sun beside, behind and ahead of it, and finds every pixel finite. GPUs
answer a power of a number below 0 differently, so it draws the wall again with a lit shader that marks each one
(`tests/gpu/today/checked.wgsl`).
`tests/gpu/perf.rs`, run by the nightly `bench` gate or by hand with `--ignored`, draws 200 baked test shapes at 1080p
and fails a frame p99 over 16.6 ms, and prints what each effect adds.

Target: 60 frames a second at 1920x1080 on an Apple Silicon Mac and on a mid-range desktop GPU
(`docs/decisions/001-foundation.md`).

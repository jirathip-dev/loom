# loom-rays

The sun's shadow in a game's live frame, traced on the GPU's ray hardware (`../../decisions/027-live-rays.md`). Fibres cast it too, which the shadow map
of `loom-render` leaves out. The rasteriser still draws all that the eye sees.

May use: `loom-render`, and `wgpu` through it. Nothing here may use it, and it does not compile for the web or for iOS (R13, `../crate-rules.md`): only a game
names it. Never: files, a clock, a wait for the GPU. It holds the one `unsafe` block that turns on `wgpu`'s ray queries, and no other (R5).

**`wgpu` still calls ray queries experimental.** A fault in them may crash a game or draw it wrongly on a player's machine, and who asks for rays accepts that. So they are off unless
asked for; give the player a switch.

```rust
pub enum Rays { Off, Wanted }                            // Off by default
pub fn offscreen(size: (u32, u32), rays: Rays) -> Result<Device, GpuError>;
pub fn on_window(window, size: (u32, u32), rays: Rays) -> Result<Device, GpuError>;

pub struct Live { pub device: Device, pub modules: DefaultModules, pub shadows: Option<Shadows> }
impl Live {                                              // a `Gpu` with traced shadows where they can be
    pub fn new(device: Device) -> Self;
    pub fn offscreen(size, rays) / on_window(window, size, rays) -> Result<Self, GpuError>;
    pub fn render(&mut self, scene: &Scene) / render_ahead(..) -> Result<FrameStats, GpuError>;
}

pub struct Shadows { pub shade: Target, pub instead: Target, pub cast: Cast, .. }
impl Module for Shadows { .. }
impl Shadows {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Option<Self>;
    pub fn lost(&self) -> (&[Lost], u64);
    pub fn searched(&self) -> u64;
}
pub struct Cast { pub soft: f32, pub fibres: bool, pub most: u32 }
```

- **`Live` stands where `Gpu` does.** With `Rays::Off`, or on a GPU without the sign of ray hardware, `shadows` is none and each picture is that of `Gpu` to the last bit. The sign is
  `loom_render::has_ray_hardware`. A window's GPU is the one that can show the picture there, and no other is looked for. The sign does not say that the GPU is fast enough: `loom_render::Pace::verdict` does.
- **A list of one's own** puts `Shadows` after the prepass and before `Lit`, which takes its two targets by `Lit::with_traced`.
- `loom-app` opens a `Gpu` of its own, so a game that runs through it cannot use this crate yet.

## A frame

`Shadows::record` does this, in order:

1. **The scene.** Every caster whose shape the GPU has finished is placed where it stands now.
2. **The search.** One ray goes to each of those shapes, and the answer is read a frame or two later.
3. **The rays.** One for each pixel, to a place on the sun. `Cast::soft` is how wide the sun is; then the mean of the 4x4 pixels about each that are as far away.
4. **Next frame's shapes.** A mesh is built once. What bends is built in every frame.

- **No frame waits, and no frame traces a shape of its own.** On Metal a scene built with its shapes can lose some of them without an error (decision 011). So a shape is used only once the GPU has told
  that it is done (`src/ticket.rs`), and what bends has a set of shapes for each frame under way. A thing that moves whole casts its shadow from where it is. One that bends casts that of a frame or two before, from where
  it is now.
- **No shadow goes missing.** Where a caster has no shape yet, as a mesh new to the scene, the frame does not write `instead`, and `Lit` reads the shadow map beside the rays. The same goes for a body past the budget, for a mesh with an index past
  its corners, and from when a shape is found lost until none is. A coat with no shape is only left out, as the map never had it.
- **What keeps its shape shares one.** An instance with a sway or a blink, or a skinned figure, has its bend worked in on the GPU by the same code that draws it, and so has one that is scaled flat.
- **The budget.** `Cast::most` is how many triangles of what bends one frame builds, 300,000 unless set; an M6 builds about 60,000 in a millisecond. Bodies come first, at most 256. The coats share what is
  left: each loses the same part of its fibres, and the rest grow wider by its root, at most three times.
- **A fibre's shape has half the pieces that are drawn.** Its shadow is a blur, and the whole took 9 ms for a figure close to the eye.
- **Fibres out of sight cast no shadow,** as a figure that the eye does not see grows none.
- **Shafts and translucent things** still read the shadow map, which is still drawn. So does skin (`Flesh`) for the sunlight that goes round it or through a thin part, as the
  ray from there meets the body itself. Fibres do not shadow that light.

## The trial

```console
$ cargo run --release -p loom-rays --example trial
```

times two scenes at 1920x1080 with the rays off and on, and each step. It ends with an error if the last frame has no shadow, if a shape was lost, or if a frame's 99th percentile is over 16.6 ms. It
fits on an Apple M6, by the numbers in decision 027; no other machine was timed.

## Tests

`src/open/tests.rs` asks for devices on made-up GPUs. `src/bends/tests.rs` holds the budget and the room of each shape by properties. `src/scene/tests.rs` holds what is built, kept, freed and traced on `wgpu`'s noop
backend, which also checks every shader. There is no ray scene there, so the rest needs ray hardware and is skipped without it: each shape taken out of a scene in turn is named, a thousand scenes lose none, and
`src/tests/seen.rs` holds the picture. There the shadow of each kind of thing ends within two pixels of the shadow map's, and a coat darkens ground that its body does not.

Kani proves that a shape's ticket is waited for, done or dropped, and never two of them (`src/ticket/proofs.rs`).

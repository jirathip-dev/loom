# loom-rays

Traced light in a game's live frame, on the GPU's ray hardware (`../../decisions/027-live-rays.md`): one scene for the rays, one setting, one cleanup and a time for each stage, which every traced effect
shares. The one effect so far is the sun's shadow, and that of fibres, which the shadow map of `loom-render` leaves out. The rasteriser still draws all that the eye sees.

May use: `loom-render`, and `wgpu` through it. Nothing here may use it, and it does not compile for the web or for iOS (R13, `../crate-rules.md`): only a game
names it. Never: files, a clock, a wait for the GPU. It holds the one `unsafe` block that turns on `wgpu`'s ray queries, and no other (R5).

**`wgpu` still calls ray queries experimental.** A fault in them may crash a game or draw it wrongly on a player's machine, and who asks for rays accepts that. So they are off unless
asked for; give the player a switch.

```rust
pub enum Rays { Off, Wanted }                            // whether the device is opened with rays; Off by default
pub fn offscreen(size: (u32, u32), rays: Rays) -> Result<Device, GpuError>;
pub fn on_window(window, size: (u32, u32), rays: Rays) -> Result<Device, GpuError>;

pub struct Traced { pub effects: Effects, pub cast: Cast, .. }
impl Traced {
    pub fn new(gpu: &mut Gpu) -> Self;                   // Medium where the device has rays, Off anywhere else
    pub fn able(&self) -> bool;                          // whether a menu has anything to offer
    pub fn quality(&self) / set_quality(&mut self, to: Quality) -> Quality;
    pub fn render(&mut self, gpu: &mut Gpu, scene: &Scene) / render_ahead(..) -> Result<FrameStats, GpuError>;
    pub fn times(&mut self) -> Option<Times>;
    pub fn lost(&self) -> (&[Lost], u64);
    pub fn searched(&self) -> u64;
}
pub enum Quality { Off, Low, Medium, High }              // no ray, one for two pixels, one a pixel, four a pixel
pub struct Effects { pub shadows: bool }                 // each is off alone
pub struct Cast { pub soft: f32, pub fibres: bool, pub most: u32 }
pub struct Times { pub scene: f32, pub search: f32, pub rays: f32, pub cleanup: f32, pub shapes: f32 }

pub struct Live { pub gpu: Gpu, pub rays: Traced }       // both in one, for a game with a loop of its own
```

## Using it

A game that runs through `loom-app` hands in the device that this crate opens. `loom-app` names no crate but its own:

```rust
loom_app::run_on(window, binds, |window, size| loom_rays::on_window(window, size, Rays::Wanted), |gpu| {
    Game { rays: Traced::new(gpu), .. }
})
// in App::frame, in place of gpu.render_ahead(&scene)
self.rays.render_ahead(gpu, &scene)
```

- **`Quality` is the one setting.** What a step costs lies with the size of the picture. `set_quality` counts from the next frame on and gives what is in force: `Off`, whatever was asked, where the device has no rays.
- **Off is the frame of a `Gpu` to the last bit,** with the same passes and draws. `Traced` then goes straight to `Gpu::render`, and lets go of every shape and scene it kept. The same goes for a frame with every effect off.
- **The sign of ray hardware** is `loom_render::has_ray_hardware`. A window's GPU is the one that can show the picture there, and no other is looked for. The sign does not say that the GPU is fast enough: `loom_render::Pace::verdict` does.
- **A list of one's own** makes `Traced::reading`, calls `ready` before `Device::frame`, and records `Traced` as a module after the prepass and `Motion` and before `Lit`, which takes `targets` by `Lit::with_traced`.
- **A game's logic never hears of it.** `Traced` reads a `Scene` that it cannot change, and gives back nothing but times and faults. So a simulation or a replay is the same with the rays on and off, as long as the game does not feed it `Times`.

## A frame

`Traced::record` does this, in order, and `Times` has how long the GPU was at each:

1. **`scene`.** Every caster whose shape the GPU has finished is placed where it stands now.
2. **`search`.** One ray goes to each of those shapes, and the answer is read a frame or two later.
3. **`rays`.** Each effect draws its few rays into a picture of its own.
4. **`cleanup`.** Each of those pictures is evened out.
5. **`shapes`.** The next frames' shapes. A mesh is built once. What bends is built in every frame.

`Times::kept` is the ray scene alone: 1, 2 and 5. The aim is 2 ms at most. The stamps are read some frames late, without a wait, and a frame whose stamps were not written has none. `Motion`, which is drawn while the rays are on even without smooth edges, is in none of them: `Device::pass_times` has it.

- **Two ways to stamp** (`src/stages.rs`). Where the GPU stamps between passes, each stage ends with a stamp. Apple's stamp passes alone, and do the rays and the shapes at once. So there the passes of each stage stamp, a stage counts from
  when what it waits for was done, and `Times::all` can be more than the frame took; `kept` has no such overlap. No pass holds the building of shapes: one that has to wait for what they are built from stamps its end. That of a mesh new to the
  scene is left out, as its buffers are also drawn. Such a pass stamps for one alone, so `times` is none there while `Device::time_passes` is on.
- **No frame waits, and no frame traces a shape of its own.** On Metal a scene built with its shapes can lose some of them without an error (decision 011). So a shape is used only once the GPU has told
  that it is done (`src/ticket.rs`), and what bends has a set of shapes for each frame under way. A thing that moves whole casts its shadow from where it is. One that bends casts that of a frame or two before, from where
  it is now.
- **No shadow goes missing.** Where a caster has no shape yet, as a mesh new to the scene, the frame leaves the empty map unwritten, and `Lit` reads the shadow map beside the rays. The same goes for a body past the budget, for a mesh with an index past
  its corners, and from when a shape is found lost until none is. A coat with no shape is only left out, as the map never had it.
- **What keeps its shape shares one.** An instance with a sway or a blink, or a skinned figure, has its bend worked in on the GPU by the same code that draws it, and so has one that is scaled flat.
- **The budget.** `Cast::most` is how many triangles of what bends one frame builds, 300,000 unless set; an M6 builds about 60,000 in a millisecond. Bodies come first, at most 256 of them, and then as many coats at most. A coat past it is left out.
- **Shafts and translucent things** still read the shadow map, which is still drawn. So does skin (`Flesh`) for the sunlight that goes round it or through a thin part, as the
  ray from there meets the body itself. Fibres do not shadow that light.

## Fibres

No ray meets a fibre. What stands in for a coat is a **shell**: the mesh of its body, lifted off the skin as high as the fibres about each corner stand (`src/shaders/shell.wgsl`). `loom-render` lends what it needs by `Frame::caster_coats`, also for a figure out of
the eye's sight.

- The ray adds up how far it goes through a shell, and the light falls off by `exp(-thick * way)`. `thick` is what the coat's fibres would cover, from their number, width and length.
- It costs as many triangles as the body has, and not the quarter of a million that the trial built of a figure close to the eye.
- The shadow is about as large as that of the fibres themselves: on a box with a coat of 8 cm the shell alone darkens 2 in 100 more pixels than the fibres did. Its edge is soft where that of single fibres was ragged. The coat shades itself softly too, without the
  dark gaps between its locks; what the lit pass does for those stays.
- A ray counts the first four coats it meets.

## The cleanup

`src/clean.rs` is one for every effect, whatever its colours and however bright. An effect draws into `Cleanup::rough`; `clean` has the result.

1. **Over space:** the mean of the 4x4 pixels about each that lie in the plane of its surface. So no light leaks past an edge, and ground seen from a low angle is evened out as well as a wall.
2. **Over time:** up to 16 frames. A pixel finds its last place by the eye's own movement and by `Motion`, and takes what was there only if it lay as far away.
3. **No trail:** the past is held to what chance allows about this frame's own mean, two standard errors of it. Where a shadow has gone, the pixels about agree on the light, so the past has no room at all.

**What it shares with the cleanup of a film's last frames (#287):** the rule in 3, that only what chance alone parts may be mixed. The code is not shared. `loom-trace` cleans on the processor, with many samples a pixel and nothing to look back to, and no crate may name both (R11, R13).

**The next effect** is a struct beside `Shadows` with a `Cleanup` of its own, a field of `Effects` and a place in `Traced::record`. It gets the scene as `Stood`, the rays a pixel has as `Steps`, and which pixels cast any from `src/shaders/few.wgsl`. Its rays
and its cleanup count in the same two stages.

## The trial

```console
$ cargo run --release -p loom-rays --example trial
$ cargo run --release -p loom-rays --example trial -- window
```

The first times two scenes at 1920x1080, a coated figure close to the eye and 200 hard shapes, without rays and at each `Quality`, with each stage. It ends with an error if the last frame has no shadow, if a shape was lost, if a frame's 99th percentile is over
16.6 ms or if the ray scene takes a median over 2 ms. The second shows both in a window of `loom-app`: 1 to 4 set the quality, the space bar shows the other scene, and the stage times go to the terminal.

Decision 027 has the numbers of the first trial, on an Apple M6. **Since the shells and the cleanup over time came, it was not timed on ray hardware.**

## Tests

The tests that trace run on any GPU with ray queries, also one that traces in software as lavapipe does, so a pull request runs them on Linux. Elsewhere they are skipped.

- `src/tests/setting.rs`: off is a `Gpu`'s frame to the last bit, before the rays and after them, with smooth edges and without; each step draws the shadow, and a higher one is nearer to the mean of many frames; each stage tells its time, also where the GPU stamps passes alone, and none if its stamps were not written.
- `src/tests/trails.rs`: a block that goes slow or fast, starts, stops, rises or turns, or that the eye passes, leaves no light and no dark behind.
- `src/tests/cleanup.rs`: a made light far over 1, in colours, comes to its mean and does not leak past poles thinner than a pixel, from the sky or from what cast no ray; it needs no rays, so it runs on every GPU.
- `src/tests/seen.rs`: the shadow of each kind of thing ends within two pixels of the shadow map's, and a coat darkens ground that its body does not.
- `src/scene/tests.rs`: what is built, kept, freed and traced. Each shape taken out of a scene in turn is named, and a thousand scenes lose none.
- `src/open/tests.rs` asks for devices on made-up GPUs. `src/bends/tests.rs` holds the budget and the room of each shape by properties.

Kani proves that a shape's ticket is waited for, done or dropped, and never two of them (`src/ticket/proofs.rs`).

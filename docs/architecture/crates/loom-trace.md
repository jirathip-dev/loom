# loom-trace

The GPU's ray hardware, for the final frames of a film (`../../decisions/011-ray-tracing.md`). Today it opens the GPU; the path
tracer comes on top of it, and `examples/wool` is the proof it grows from.

May use: `wgpu`. Nothing here may use it, and it does not compile for the web or for iOS (R11, `../crate-rules.md`): only a
film project names it. Never: files, a window, a clock. It holds the one `unsafe` block that turns on `wgpu`'s ray queries,
and no other (R5).

```rust
pub struct Tracer { pub adapter: wgpu::Adapter, pub device: wgpu::Device, pub queue: wgpu::Queue }
impl Tracer { pub fn open() -> Result<Tracer, TraceError>; }
pub enum TraceError { NoAdapter(String), NoRays(String), NoDevice(String) }
```

- **`Tracer::open`** looks at every GPU on every backend, keeps those with ray hardware, and takes the fastest of them: a
  discrete one before an integrated one, then the first found. It opens no window, asks for all of that GPU's limits, and
  waits for the answer.
- **`TraceError::NoRays`** names the GPUs found when none has ray hardware we know. Ray queries alone are not enough: some
  drivers answer them in software. `src/pick.rs` holds the sign we ask of each maker, and refuses an AMD GPU whose Mesa driver
  is told to emulate its ray hardware (decision 011).
- **Shapes before their scene:** the caller submits the shapes, waits until the GPU has finished them, and only then builds the
  scene. Otherwise a shape can go missing on Metal without an error, also when one call builds both (decision 011).
  Making a shape smaller counts as building it: `Queue::compact_blas` only notes the work down, and a wait does not start it. Submit
  first, if only an empty batch, then wait.
- `wgpu` is exported again, so a caller builds its triangles, boxes and shaders with the version this crate has.

## The wool example

```console
$ cargo run --release -p loom-trace --example wool                          # target/wool/wool-512.png and .pfm, 1920x1080
$ cargo run --release -p loom-trace --example wool samples=320 out=target/b # fewer samples, another folder
```

`from=folder` draws `left.fibres` and `right.fibres` from there instead of its own wool: for each fibre 63 `f32`, low byte first,
which are 15 points of x, y, z and half the thickness, then a linear colour. `loom-render`'s `fibres` example writes such files.
The fibres are counted by the files' lengths, and too many for the GPU are refused before any is read.

One frame of two woolly balls, 800,000 curled fibres in all, traced without a window on whichever backend `Tracer::open` picks. It prints
the time, the rays a second and the grain (from two samples on). Where `wgpu` can tell (Vulkan and DX12, not Metal) it also prints the GPU
memory in use and the memory reserved, once every buffer a sample needs is there; reading a picture back takes more for a moment. The `.png` is
to look at; the `.pfm` is the linear light. A word it does not know makes it list those it does, and so does a camera that can draw nothing: a
zoom of 0 or less, a number that is not finite, or one so large or small that a ray to the picture's corner has no direction left.

A picture or a coat of wool too big for the GPU is refused before a fibre grows, with the most it takes (`room.rs`). On an Apple M6 that is
524,280 pixels a side, 268,435,455 in all, and 3,195,660 fibres a ball. No storage buffer may pass 4 GiB: on Metal a shader reaches no further.
Nor may one ball's triangle indices, as `wgpu` counts their bytes in 32 bits: 4,260,880 fibres a ball, on a GPU that takes more triangles than the M6.

It takes 65,536 samples at most (`MOST_SAMPLES` in `film.rs`), and refuses more before it opens the GPU. Light is summed in an `f32`, and up to
there rounding can take at most 1 part in 256 from a pixel; the rays of a pixel are counted in a `u32`, which holds 170 times as many samples.

A ray here is one search of the tree: `settle`'s second look counts, and a search with no room between its ends is not made and not counted.

On an Apple M6 busy with other builds: 83 s at 320 samples, 155 million rays a second, 19.4 a sample. It has not been run on Vulkan yet.

What a renderer built on it keeps:

- **Triangles.** A fibre is a three-sided tube, shaded as if round, and 1.209 times wider so that it looks as wide on average. Boxes with our own curve test were 4 to 10 times slower.
- **One owner for a tie.** Two fibres can be hit at exactly the same distance, and which one the GPU names changes when the tree is
  built again. `settle` in `film.wgsl` looks once more and takes the lowest.
- **Light goes to memory at each bounce** (`kept` in `film.wgsl`). With a path's sum left in a variable until its neighbours ended too,
  about one sample in 40 million came back at exactly zero on an Apple M6. Why is not known. With
  `kept`, none did in 300 samples of the whole frame, each drawn twice.
- **96 bounces.** Bright wool passes light on for long: 24 took 12 % of the red out of the shaded side of the orange ball.
- **The brightness cap spares the first bounce.** A cap on the whole sample took 13 % off the lit side.

One build on one machine gives the same bytes each time. An edit to the shader, even one that means the same, rounds differently and
gives another pattern of grain; so may another GPU or driver.

## Tests

`src/pick.rs` tests the choice on made-up GPUs: ray queries without the hardware, hardware told to emulate, and a mix where the fastest cannot trace.

`tests/rays` sends six rays at one triangle and at one box that holds a ball of the test's own maths, and checks what each
meets and how far away. It builds each shape in a submission of its own and waits for it. Without a GPU it is skipped, or fails under `LOOM_GPU=required`. On a GPU without ray hardware, such
as a hosted runner's, it is always skipped and says so.

The wool example tests itself: a hundred scenes of shapes just made smaller each draw what a scene that waited draws; the window's light is
right with its edges in order; a ray along a fibre still gets three square axes; each search of the tree is counted once; a path that chance may cut short keeps its light
on average, the window's gleam too; a camera that draws nothing is refused; so are a picture and a number of fibres one past each limit of a GPU; so is one sample past the most, and that many still add up; memory in use is told apart from memory reserved; and grain is told
only where it can be measured. The first five need ray hardware and are skipped or fail as above.

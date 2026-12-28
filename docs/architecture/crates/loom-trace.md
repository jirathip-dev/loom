# loom-trace

The GPU's ray hardware, for the final frames of a film (`../../decisions/011-ray-tracing.md`). Today it opens the GPU; the path
tracer comes on top of it.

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
- `wgpu` is exported again, so a caller builds its triangles, boxes and shaders with the version this crate has.

## Tests

`src/pick.rs` tests the choice on made-up GPUs: ray queries without the hardware, hardware told to emulate, and a mix where the fastest cannot trace.

`tests/rays` sends six rays at one triangle and at one box that holds a ball of the test's own maths, and checks what each
meets and how far away. It builds each shape in a submission of its own and waits for it. Without a GPU it is skipped, or fails under `LOOM_GPU=required`. On a GPU without ray hardware, such
as a hosted runner's, it is always skipped and says so.

# 011: final film frames trace rays in hardware

Status: accepted by the owner, 2026-12-28 (#284). It amends rule R5 and adds R11.

A final film frame should show dense, curled fibres with light passing through them, soft shadows and real blur. The
renderer in `loom-render` is made to draw 60 frames a second, and it carries smoothed edges, exposure and reflections from
frame to frame, so a still differs from the same frame of its film. The owner has chosen a path tracer for final frames.
`loom-render` stays for games, apps and drafts.

## The choice

A new crate, `loom-trace`, traces rays with the GPU's own ray hardware, through the ray queries of `wgpu`. It is a crate of
its own so that nothing else builds it: no game, no app, no page.

| Considered | For | Against |
|---|---|---|
| our own ray search in a compute shader | no experimental feature, any GPU | slower where the hardware does it, and a tree over millions of fibres to build and tune ourselves |
| a tracer on the CPU | exact, simple to test | far too slow for a film in a night |
| the average of many raster frames | uses what there is | its shadows, bounced light and fibres stay the approximations they are |
| **ray queries in hardware** | the search is the GPU's; the light and the shape of a fibre stay ours | `wgpu` calls it experimental, and it takes one `unsafe` call |

The feature is `EXPERIMENTAL_RAY_QUERY`. In 30.0.2 `wgpu` documents it for Vulkan alone, but its Metal backend offers it too,
and an Apple M6 answers it: `tests/rays` meets a triangle, and a ball of our own maths inside a box, at the right distance.

## The one `unsafe` call

A device gets the feature only through `wgpu::ExperimentalFeatures::enabled()`, an `unsafe fn`. What `wgpu` asks of the
caller is to accept that these features may hold bugs that cause undefined behaviour, even from safe code, and to report
those it finds. So a film's render may crash or draw wrongly through no fault of ours. We accept that for films, which are
looked at before anyone gets them, and for nothing else:

- `loom-trace` holds that one `unsafe` block and no other (R5).
- No other crate here depends on it, and it does not compile for the web or for iOS (R11).
- Every other crate forbids or denies `unsafe` as before.

## Shapes that go missing on Metal

`wgpu` 30.0.2 does not order the building of shapes on Metal: its barrier there is empty, and Metal cannot see which shapes a
scene is made of. When each shape was built in a submission of its own, and the scene in the next, 194 of 920 scenes on an
Apple M6 had lost a shape: no error, only rays that pass through. With a wait for the GPU before the scene is built, none of 920
had. So code on top of this crate submits the shapes, waits until the GPU has finished them
(`device.poll(PollType::wait_indefinitely())`), and only then builds the scene.

One `build_acceleration_structures` call for shapes and scene together is not a way round the wait. It lost none of 920 on the
M6, but others lost shapes that way on an M3 (loom#286, loom#303). `wgpu` has the fault open as
[wgpu#9215](https://github.com/gfx-rs/wgpu/issues/9215).

## Telling hardware from software

`EXPERIMENTAL_RAY_QUERY` says that a driver answers ray queries, not that hardware does. Metal offers them on an M1 or M2, which
have no ray hardware. `wgpu` has no flag for the difference, and asking the driver ourselves would take more `unsafe`. So
`loom-trace` also asks for a sign that came with the hardware, one for each maker:

| GPU | The sign | Why |
|---|---|---|
| Apple, on Metal | `TEXTURE_INT64_ATOMIC` | `wgpu` gives it from the Apple9 family on (M3, A17 Pro), the first with ray hardware |
| NVIDIA | the card's PCI number is in a range with ray cores, and is not one of ten refused by number | early drivers are reported to offer ray queries on GTX cards; GTX, Volta and the A100 and H100 have no ray cores |
| AMD | `EXPERIMENTAL_MESH_SHADER` | both came with RDNA 2; Mesa can emulate ray queries on older chips, but gives those no mesh shaders. Mesa told to emulate is refused, see below |
| Intel | the ray query itself | Mesa's driver offers it only where the chip has ray hardware |
| a processor posing as a GPU, any other maker | refused | lavapipe and WARP trace in software; of the others we know no sign |

Mesa's AMD driver, RADV, can be told to trace in software on a chip that has the hardware, and then still offers both features. Nothing
it reports shows this, so `loom-trace` reads the switch where Mesa does: `emulate_rt`, or `all`, in the environment variable
`RADV_EXPERIMENTAL`, or in `RADV_PERFTEST` as older releases had it. With either set, a GPU driven by RADV is refused.

NVIDIA also sells GTX cards, which it says trace without ray cores, under numbers inside those ranges: a GTX 1650 and a GTX 1660
SUPER are listed with the chip of the RTX 2060. `src/pick.rs` refuses these by number. It refuses the CMP mining cards and the
MX570 too: what we found on their ray cores is missing or contradictory, and refusing a card is the safer mistake. The numbers come from
NVIDIA's list for its Linux driver 620.85.02 and from the public list of PCI numbers.

A GPU outside the ranges is refused rather than trusted. So a new NVIDIA generation needs its range added to `src/pick.rs` first. Only the
Apple row has been run on real hardware; the others rest on `wgpu`'s and Mesa's source and on the public list of PCI numbers.

## Upgrading `wgpu`

The version stays exact: `loom-trace` asks for `=30.0.2`, so a project that names it gets no other. The feature may change in any release, so an upgrade runs `tests/rays` on a
GPU with ray hardware, checks that `TEXTURE_INT64_ATOMIC` still means Apple9, and draws the reference pictures again, once there are some, before it lands.

A GPU without ray hardware gets `TraceError::NoRays`. There is no slower way behind it.

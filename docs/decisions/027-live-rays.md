# 027: traced light in a live frame

Status: accepted by the owner, 2027-01-02 (#303, q7336): yes to the R5 and R13 text below, which lands only if the trial fits 60 frames a second. **The trial is built, and it fits** on an Apple M6:
in each of the three runs that counted, the p99 was under 16.6 ms in both scenes, at worst 13.17 ms ("What was measured"). So the crate, its enforcers and the rule text land together. No PC with ray
hardware has been tried.

A game may want a high setting that traces shadows, bounced light and reflections where the hardware allows. The rasteriser would still draw what the camera
sees, and rays would add only what it cannot know. One such thing was plain: live fibres took shadows and cast none (`../architecture/crates/loom-render.md`).

[011](011-ray-tracing.md) turned ray queries on for films and "for nothing else", so its yes does not cover a game. The trial needed the same `unsafe` call, so it waited for the answer too. It
was not run through `loom-trace` instead: that would use a yes given for films.

## What the owner was asked

May a second crate hold the call `wgpu::ExperimentalFeatures::enabled()`, for live frames in games?

What is new is who bears the risk. A film is looked at before anyone gets it. A game runs on a player's machine, and `wgpu` asks its caller to accept that
these features may hold bugs that cause undefined behaviour, even from safe code. So with rays on, a game may crash or draw wrongly there, through no fault of its own.

1. **Yes, to the text below** (recommended). The trial is built on a branch and timed on real hardware. Crate and rule text land only if the numbers fit 60 frames a second.
2. **Yes, for the trial alone.** It is timed and never merged, and the rule text is asked again with the numbers.
3. **No.** Rays stay a film's, and #303 closes with this note as the record.

Asked in Drover as q7336 and answered on 2027-01-02 with the first: the text as it stands here, if the trial fits.

### The exact text

Added at the end of R5, in `../architecture/crate-rules.md`:

> `loom-rays`, traced light for live frames, is the third crate that lifts this rule, to `#![deny(unsafe_code)]`. It holds exactly one `unsafe` block: the call to
> `wgpu::ExperimentalFeatures::enabled()`. Its `// SAFETY:` line says that experimental features may hold bugs that cause undefined behaviour, that a game accepts this for its
> players by asking for rays, and that we report any we find. The graph test holds it to all that it holds `loom-trace` to.

A new rule, R13. The owner was asked for it as R12. `loom-play` (#368) took that number before this landed, so the number changed and not a word of the text:

> No other crate in this repo depends on `loom-rays`, and it does not compile for the web or for iOS. Only a game names it. It turns ray queries on only when the game asks
> for them, and only on a GPU that shows a sign of ray hardware; on any other it opens the same device as `loom-render` does, without them.

R11 stays as it is, word for word. The enforcers land in the same change as the text: the graph test's checks of `loom-trace` run for both crates, with a fixture for each that
must fail; `ci/films-only` builds `loom-rays` for the web and for iOS too and sees each refused; `unsafe_crates` in `.gatekeeper/config.toml` names it; and tests on made-up
GPUs hold that one without the sign, or a game that does not ask, gets no experimental feature.

## Which crate

| Considered | For | Against |
|---|---|---|
| in `loom-render`, always there | nothing to wire | every game and page builds the `unsafe` call, also those that never trace |
| in `loom-render`, behind a cargo feature | one crate | cargo turns a feature on for all who share the build, so a game could get it through another crate |
| in `loom-trace` | the code is there | it is a film's alone (#284): it has all of a path tracer, and R11 keeps games from naming it |
| **a crate of its own, `loom-rays`, above `loom-render`** | who does not name it does not build it, as with `loom-trace` | `loom-render` has to open a few doors, below |

`loom-rays` would hold the one call, the ray scene, and each traced effect as a `Module`, which a game puts in its list as it does a pass of its own.

`loom-render` would need four things, all of them safe code:

- **A device opened with more.** A constructor that takes the extra features, limits and the `ExperimentalFeatures` value. Only `loom-rays` can make that value switched on.
- **Buffers a shape can be built from.** Bent bodies and fibres are made on the GPU each frame, and their buffers need `BLAS_INPUT` on such a device. The corners of a fibre's ribbon are
  worked out in the vertex shader today and stored nowhere, so a compute pass would have to write them down as well.
- **A place for a traced shadow in `Lit`**, with a switch of its own. See the trial, below.
- **The sign of ray hardware**, below.

## What it shares with `loom-trace`

No crate here may depend on `loom-trace`, so what both need lies in `loom-render`, which is below both.

- **Shared: the sign of ray hardware.** `has_ray_hardware` and the check for an emulating driver move from `loom-trace/src/pick.rs` to `loom-render`, with their tests and proofs. Two lists of chips would
  drift apart.
- **Shared already:** the scene, the materials, the coats and the camera.
- **Not shared: the shaders.** A film follows up to 96 bounces through fibres that scatter light within them. A live shadow is one ray that asks whether anything is in the way. What the
  two have in common is a few lines of WGSL.
- **Not shared: the building of shapes.** A film builds, waits and throws away. A live frame may not wait, see below. The rule that shapes are done before their scene is
  the same in both, and each has its own test for a lost shape.

## What a live frame meets in `wgpu` 30.0.2

Read in its source, not measured:

- **A shape is never adjusted, only built anew.** `PreferUpdate` is accepted and does nothing but log that only rebuilding is implemented. The same holds for scenes. So each bent body, and each
  coat on it, is built from nothing in every frame it moves.
- **Not only figures bend.** `posed` in `shaders/shared/place.wgsl` moves each corner of a mesh by its instance's `sway` and `blink`, in the vertex shader, so no buffer holds the result. One
  shape shared by many places fits only what has neither. Anything else needs a shape of its own with that bend worked in, each frame it moves, or its shadow is not that of what is seen. This
  holds for a figure too: its skinned buffer comes before its sway. `loom-trace` parts the two by `is_stiff` in `reel/bend.rs`.
- **Fibres are many.** One close figure has 548,000 triangles of fibre, by the table in `loom-render.md`. The most a frame may draw is 524,288 fibres, which is 4.2 million triangles at 4 segments and
  9.4 million at a woolly coat's 9. How many are drawn, and how wide, follows the camera, so even a coat at rest changes as the camera moves. This is where the trial is most likely to fail.
- **Shapes have to be finished before their scene is built** (011; [wgpu#9215](https://github.com/gfx-rs/wgpu/issues/9215)). On Metal the barrier is an empty function; on Vulkan and DX12 it is there. A
  wait in the middle of a frame would leave the processor idle while the GPU builds. So a live scene would take only shapes whose submission the GPU has reported done, and keep a set of each
  bent shape for every frame in flight. A thing that moves whole is then in the right place, since its place belongs to the scene, and one that bends casts the shadow of a frame or two before.
  `shadows_in_turn` already lets a shadow lag by a frame.
- **The time to build cannot be read from a timestamp on every GPU.** `wgpu` has none for building, and offers one between passes only where the GPU can sample at a copy. The trial therefore times a submission that
  holds the build alone, from submit to idle, less an empty one, on every machine alike.

## Telling hardware from software

011 found the sign for each maker, and the same one serves a live frame. Its Apple row can now be argued from `wgpu`'s source, and not only from one M6:

- `EXPERIMENTAL_RAY_QUERY` is offered from macOS 15 on, where the driver says yes to `supportsRaytracing` and `supportsRaytracingFromRender`. It says nothing of hardware.
- `TEXTURE_INT64_ATOMIC` is offered where the GPU is of the Apple9 family or later and the system is macOS 14 or later. So wherever the first is offered, the second is there
  **exactly** when the GPU is Apple9 or later. Apple9 began with the M3 and the A17 Pro, which are the first with ray hardware. An Intel Mac's GPU is of no such family and is refused.

| Turned down | Why |
|---|---|
| the feature flag alone | an M1 or M2 is believed to answer yes and trace in software |
| the GPU's name | a list to keep up by hand for Apple, where a family is there to ask |
| a short trace by the clock at the start | a busy or hot machine gives another answer each time, and a large GPU without ray hardware can beat a small one with it |
| asking Metal directly | a second `unsafe` call |

The sign says that the hardware is there, not that it is fast enough. For that a game has `Pace::verdict`, which tells when the frame is held up by its pixels.

`loom-trace` picks the fastest GPU of all. A live frame has to keep the one that can show its picture in the window, and asks that one alone.

**Not tried:** an M1, M2 or M3, and any AMD, Intel or NVIDIA GPU. The M6 is still the only one run.

## The trial

This is the plan as it stood before the answer. "What was built" says where the code differs, and "What was measured" has the numbers.

**The effect: the sun's shadow, cast by fibres too.** It is one ray a pixel, needs no light from what it hits, and shows what the rasteriser cannot. Bounced light and reflections need the materials of
what is hit, and come later if at all.

**How it reaches the picture.** The lit pass multiplies the shadow map by the `contact` target, which is as large as the screen, and the traced shadow goes into that target's place. Handing
over another target is not enough, as three things hang on `look.contact`, which is off by default:

- `Lit` draws its plain pipelines, which have no `contact` at all, unless `Features::relit` finds some effect in use.
- `Lit` binds the occlusion in place of `contact` when `look.contact` is off.
- `contact_shade` in `lit_effects.wgsl` answers "fully lit" when the contact shadows' length is 0.

With the map cleared as well, the sun would then cast no shadow at all, and nothing would say so. So the traced shadow gets a switch of its own:

- `Lit` takes the traced target by a `with_` function of its own, beside `with_effects`. It is **on in a frame when `Frame::wrote` says that this frame has drawn that target**, and by nothing in `Look`.
  The tracing pass therefore comes after the prepass and before `Lit`.
- When on, `Lit` draws its relit or weathered pipelines whatever `relit` says, binds the traced target in place of `contact`, and binds a small cleared map of three layers, which shadows nothing, in place
  of the real one. These pipelines are built with a `contact_shade` that always reads its target. Contact shadows are left out even if asked for, since the rays find those too.
- When off, because the game turned rays off or the GPU has none, `Lit` binds what it binds today, the real map included. So no frame is without both.

Shafts and translucent things go on reading the real map, which is still drawn.

**Tests that a shadow is seen**, all with `look.contact` off unless said. They come before any timing, since a frame that lost its shadows would be timed too fast:

- With a made-up target in place of the traced one, so on every GPU: where it is dark the sun is gone from the picture, and where it is light the picture is that of a scene with no shadow. This is held for the
  default `Look`, for one decal (relit for another reason), for rain, and with contact shadows on; and on a plain, a stylised, a water and a coated surface.
- With the target there but not drawn in this frame, the picture is today's to the last bit, shadow map included.
- With rays: a hard shape on a plain darkens the ground behind it and not beside it, in the default `Look`. So does a fibre that stands clear of its body, which today casts nothing.
- With rays, in both scenes of the trial: that darkening is looked for in the last frame of each timed run, read back once the clock has stopped.

**Two scenes**, both with moving things, at 1920x1080, made from what the timings in `tests/gpu/perf.rs` draw:

- **A coated figure close to the camera**, with up to half a million triangles of fibre. It bends by its bones, and its `sway` and `blink` are 0.
- **200 hard shapes on a plain**, without one fibre. They are the mesh, the materials and the places of `crowd`, but **with a `sway` of 0**, and they move whole, by their place. `crowd` itself gives each shape a `sway` of 0.1
  and a `wobble` of its own, so its shapes are not hard: each is bent in another way, and one shared shape would cast shadows that do not fit them. At 0 `posed` changes nothing, so one shape,
  built once, is right for all 200. A test holds that every instance of this scene has no `sway` and no `blink`, and that the edge of a traced shadow lies within a texel or two of where the shadow map has it.

Rays off and rays on are timed on these same two scenes. `crowd` stays as it is for the timings that use it now. **What many swaying things would cost is not in the trial**: each needs a shape of its own in every frame, as above,
and the note will say that this was not measured.

**What is measured**, each with fibres in the ray scene and without, as the median and the 99th percentile (p99) of 300 frames or more, after 30 to warm up:

building the shapes that bend, building the scene, tracing, cleanup, and the whole frame with the rays off and on.

**It fits if the whole frame with rays on has a p99 of at most 16.6 ms in both scenes**, the limit that `perf.rs` holds today. The room is small: the 200 shapes of `crowd`, which sway, take 8 ms on an M4 with every effect off, and the whole `Look` takes that
frame to 26 ms. If the fibres do not fit and the bodies do, the note says so, and the owner chooses whether a shadow without fibres is worth a crate. If neither fits, it says that and the work stops there.

**A lost shape** is looked for in every frame of the trial, by one ray at each shape as `Scene::lost` does in `loom-trace`. A test takes each shape out in turn and sees it named. Another builds
a thousand scenes and wants none lost. A live frame reads that answer some frames later and does not wait for it.

## What was built

`loom-rays` (`../architecture/crates/loom-rays.md`) follows the plan, but for these:

- **The real map stays beside the rays when a caster is not in the scene.** The plan had `Lit` read the cleared map in every traced frame. Then a mesh that is new to the scene, one past the budget or one whose shape was lost would
  cast no shadow for some frames. So a frame writes the cleared map only when every caster is in the scene, and otherwise a surface has the shadows of both.
- **What sways is built too.** The plan left it out of the trial. Each such copy has a shape of its own, built by the code that draws it. What many of them cost was still **not measured**.
- **A frame builds at most 300,000 triangles** of what bends (`Cast::most`). Bodies come first; the coats share the rest, with fewer and wider fibres.
- **Skin goes on reading the real map** for the sunlight that goes round it or through a thin part. Skin (`Flesh`) came with #396, after the plan. A ray from there meets the body itself and tells nothing, and by the cleared
  map alone skin behind a wall would glow. So `Lit` binds the real map beside the cleared one, and only skin reads it.
- **A fibre's shape has half the pieces that are drawn.** With all of them, the figure's shapes took a median of 9.2 ms to build (05:03 below), and with half 4.5 ms (05:06).

## What was measured

**It fits.** The maintainer timed the trial at `4b20bc58` on 2027-01-02, on an Apple M6 (Mac Mini) at 1920x1080, each scene for 300 frames after 30 to warm up. The limit is a p99 of 16.6 ms with the rays on, in both
scenes.

The rule was set before these runs: a run counts if the load stays under 20 and other programs take at most 5% of the GPU's time. Three such runs were wanted. Three counted, and all three fit. Each pair is the median and the
p99 of the whole frame, in milliseconds; the rays have the fibres in their scene.

| Run | Highest load | GPU taken by others | Figure, rays off | Figure, rays on | 200 shapes, rays off | 200 shapes, rays on |
|---|---|---|---|---|---|---|
| 10:48 | 16.1 | 1.9% | 3.41 / 3.93 | 9.70 / **10.87** | 2.67 / 3.10 | 4.83 / **6.10** |
| 11:26:33 | 12.3 | 2.6% | 4.01 / 5.33 | 10.12 / **13.17** | 2.91 / 3.76 | 4.43 / **4.95** |
| 11:26:58 | 10.4 | 1.4% | 3.33 / 3.74 | 9.53 / **10.30** | 2.56 / 2.76 | 4.31 / **8.08** |

Eight more runs did not count, as the machine was busy. Two of them were over the limit:

| Run | Highest load | GPU taken by others | Figure, rays on, p99 | 200 shapes, rays on, p99 | Fits |
|---|---|---|---|---|---|
| 10:23 | 40.8 | 2.1% | 15.91 | 57.30 | no |
| 10:34 | 36.5 | 1.7% | 17.46 | 8.05 | no |
| 10:46 | 39.6 | 4.4% | 14.30 | 5.94 | yes |
| 10:56 | 34.0 | 2.1% | 12.68 | 6.72 | yes |
| 11:01 | 24.7 | 1.8% | 13.07 | 6.40 | yes |
| 11:14 | 37.8 | 3.1% | 13.37 | 5.76 | yes |
| 11:24 | 29.5 | 7.4% | 10.18 | 4.54 | yes |
| 11:25 | 14.5 | 6.1% | 10.48 | 5.34 | yes |

### Earlier runs

These came before that rule, on the same machine and day while other work used it, and decide nothing. The first had another form of the fibres' shapes.

| Run | Load of the machine | Figure, rays off | Figure, rays on | 200 shapes, rays off | 200 shapes, rays on |
|---|---|---|---|---|---|
| 05:03, fibres with all their pieces | 21 to 27 | 4.0 / 5.6 | 15.7 / 26.6 | 3.2 / 4.1 | not reached |
| 05:06 | 16 to 13 | 3.8 / 4.3 | 9.9 / 14.4 | 2.9 / 3.4 | 4.3 / 5.2 |
| 05:33 | about 240 | 8.2 / 41.5 | 11.2 / 23.9 | 9.3 / 49.5 | 8.6 / 66.0 |
| 06:21 | 379 to 251 | 4.8 / 14.3 | 10.5 / 16.9 | 3.6 / 8.4 | 5.1 / 25.6 |
| 06:38 | 14 to 63 | 6.0 / 14.9 | 23.5 / 39.3 | 3.2 / 9.2 | 18.1 / 34.1 |
| 06:42, beside another program's GPU timings | at most 14 | 9.9 / 15.4 | 18.3 / 24.6 | 9.1 / 13.9 | 11.8 / 17.7 |

The steps were kept from the run of 05:06, the calm one of these:

| Step, median / p99 in ms | Figure, without fibres | Figure, with fibres | 200 shapes, without fibres | 200 shapes, with fibres |
|---|---|---|---|---|
| shapes that bend | 0.4 / 0.5 | 4.5 / 8.1 | none | none |
| scene and search | 0.1 / 0.2 | 0.2 / 2.5 | 0.3 / 3.2 | 0.3 / 0.4 |
| tracing | 0.7 / 0.7 | 1.4 / 1.7 | 0.7 / 1.0 | 0.7 / 0.9 |
| cleanup | 0.4 / 0.4 | 0.5 / 0.7 | 0.3 / 0.4 | 0.3 / 0.5 |
| **whole frame** | **5.2 / 6.3** | **9.9 / 14.4** | **4.5 / 5.9** | **4.3 / 5.2** |

What does not hang on the clock is held: in each finished run the shadow was there in the last frame, and no shape was lost in the 328 frames that were searched.

**Not measured:** a PC with ray hardware, for which none was at hand; an M3, M4 or M5; many things that sway at once; a window in place of an image; and the trial since the newest `staging` was merged in, skin among it.

## Since the trial

#304 made the trial's crate into what every traced effect shares (`../architecture/crates/loom-rays.md`). The rules above are as they were. What changed:

- **No fibre is traced.** In the trial, building the ribbons of a figure close to the eye took about half of what the rays cost. Now a shell over the skin stands in for the coat and takes light by the length of the way through it.
- **One setting**, `Quality`, and a switch for each effect. Off is the frame of a `Gpu` to the last bit, also on a device with rays.
- **One cleanup, over time as well as space.** The trial had the mean of 16 pixels alone.
- **A time for each stage**, stamped between passes, or by the passes themselves on a GPU that stamps those alone. On an Apple M6 a pass with nothing in it stamped nothing, and a frame that copied its own stamps got those of an older one. The trial still times the ray scene by the clock too.
- **A game that runs through `loom-app` can use it.** `loom_app::run_on` takes the call that opens the device from the game. It names no other crate, so R13 stands as it is.

**Nothing of this was timed on ray hardware.** No such machine was at hand, so whether the ray scene stays under its 2 ms there is open. What was timed is lavapipe, which traces on the processor, on 4 cores at 640x360: the trial's code and
this one on the same scenes, by turns, three times each. It tells what got cheaper, and not what a GPU takes. The lowest and the highest of the three medians, in ms:

| | The trial's code | Now, `Medium` | Now, `Low` |
|---|---|---|---|
| figure, shapes that bend | 18.6 to 23.1 | 7.9 to 15.5 | 9.3 to 12.5 |
| figure, tracing | 28.8 to 36.8 | 18.6 to 29.6 | 10.7 to 20.7 |
| figure, cleanup | 7.4 to 10.4 | 11.2 to 18.8 | 12.0 to 21.2 |
| figure, whole frame | 136 to 187 | 128 to 233 | 129 to 229 |
| 200 shapes, whole frame | 275 to 294 | 290 to 347 | not compared |

**What got dearer:** the cleanup, which now looks back, and `Motion`, which is drawn in every frame with the rays on, so that what moves finds its past. No stage of `Times` holds it. By `../architecture/crates/loom-render.md` it takes 0.2 to 0.3 ms on an M6 while
200 shapes move; on the processor it eats up what the figure's frame saved.

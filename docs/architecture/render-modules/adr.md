# ADR: render passes as modules, and a recording device

## Summary

Decision: each pass becomes a module, made once on the caller's device, that records into a frame the caller
opens and submits. Modules hand textures on as targets the device owns. The test device is wgpu's own `noop`
backend: a real device with no GPU behind it, which also records each pass and its draw count.
Slices: 1 the device, the frame and the targets, split out of `gpu.rs`; 2 the six passes as modules and the
default list; 3 the recording device and its tests; 4 the crate's doc, `loom-render.md`.
Open questions: may `loom-render` turn on wgpu's `noop` cargo feature (no new package; amends decision 002)?

Status: accepted (owner, 2026-12-05), for issue #16 with its amendment of 2026-11-26. Read on staging 1e259f7.

## The question

`Gpu::render` runs six fixed passes from one private function. A game cannot add a pass or change the
order, and nothing about the passes can be tested without a GPU. Four things need an answer:

1. What stands in for the GPU in a test?
2. How does a texture get from one module to the next?
3. Who owns the targets, and what happens to them on a resize?
4. What is the default list, and how does a caller take part of it?

## The options

### 1. The test device

| | Option | For | Against |
|---|---|---|---|
| A | wgpu's `noop` backend, with a pass log kept by our frame | modules are written once, against plain wgpu; a game's module has all of wgpu; wgpu validates every pipeline, bind group and pass with no GPU | one more cargo feature on wgpu |
| B | our own handles: every wgpu object wrapped, empty on the test device | no feature | about nine wrapper types to write and keep; a game's module can do only what we wrapped; nothing is validated without a GPU |
| C | a backend trait, every module generic over it | the test device is a type | B's wrapping, and a type parameter on `Gpu` that reaches `loom-app` and the game |
| D | lavapipe only, as CI has since #107 | nothing to build | a software GPU is a driver to install, and pixels cannot say which pass ran or how often |

### 2. Textures between modules

| | Option | For | Against |
|---|---|---|---|
| A | a `Target` id from the device's table, handed to the reader's `new` | wiring is named fields, checked when the list is built; a view is looked up while recording, so never stale | bind groups over targets are built each frame |
| B | named slots on the frame, set and read by string | modules need not know each other at build time | a typo is a run-time miss; what a module reads is hidden in its body |
| C | a module keeps the `wgpu::TextureView` it was given | bind groups are built once | a resize leaves it bound to the old texture unless every module is told, in the right order, by hand |

### 3. The list

| | Option | For | Against |
|---|---|---|---|
| A | a struct with one named field a module, itself a `Module` | the caller records fields in its own order; a module's targets are reachable by name | the default order is a hand-written list |
| B | a `Vec<Box<dyn Module>>` with insert before or after a name | insertion is one call | a string lookup; a downcast to reach a module's targets |

## The decision

**1A, 2A, 3A.** The shapes are in [shapes.md](shapes.md); the callers' code is in [README.md](README.md).

- **The module trait** is one method, `record(&mut self, frame: &mut Frame)`. A module is made by its own
  `new(&mut Device, …)`, which takes the targets it reads and makes the targets it writes.
- **The device** is the caller's: the wgpu device and queue, the uploaded meshes, textures and materials,
  and every target. It is today's `Gpu` without the passes. `Gpu` stays, as the device plus the default
  list, with `device` and `modules` as public fields so a caller can open a frame on one and record from
  the other.
- **The frame** is opened by `device.frame(&scene)`, holds the one encoder, and is submitted once by the
  caller. It also keeps the log: each pass's name, the targets it drew into and its draw calls.
- **Targets** are owned by the device and named by a `Target` id. The module that writes one first makes
  it; a reader takes the id in `new`. `resize` makes every screen-sized target again, and no module needs
  telling, because a module asks the frame for a target's view while it records.
- **The default list** is `DefaultModules`: shadow, prepass, ao, lit, sky, tone, built in that order by
  `DefaultModules::new`, each handed the targets of the ones before. `gpu.render(&scene)` opens a frame,
  records the list and submits.
- **The recording device** is `Device::recording(size)` (`Gpu::recording` with the default list): the same
  code on wgpu's `noop` backend. `device.recorded()` is the last frame's log. A test asserts on that slice.

The open question, plainly: decision 002 lists wgpu's features, and this adds `noop` to them. It adds no
package to `Cargo.lock` (run, see the README). The backend is compiled into every build and reachable only
through `recording`. If the answer is no, option 1B is the fallback: the same module trait, frame and
targets, with our own handle types in place of wgpu's, and no validation on Linux.

## What follows

- **No visual change.** The shaders, the scene uniform's bytes and the order of the draws are the same. The
  sky gets a render pass of its own in place of sharing the lit pass's, so that a caller can record between
  them; it keeps hdr and depth, so the pixels are the same. On a tile GPU that is one more load and store of
  two screen-sized targets. If the 60 frames a second target ever shows it, the frame can keep one wgpu pass
  open across two modules that keep the same attachments, with no change to a module.
- **Three bind groups are built each frame** (ao, lit, tone) where they were built on resize. That is the
  price of option 2A; each is a small table, not a GPU allocation of pixels.
- **wgpu is in the public API** (`loom_render::wgpu`, re-exported so a game's module always builds against
  our version). A wgpu major bump can now break a game's own modules, not only ours.
- **A wrong order still compiles.** Tone before lit, or lit with no shadow module recorded, is a list a
  caller can write. The default list's order is pinned by the recording test; a game pins its own list the
  same way.
- **Linux CI checks the wiring with no GPU.** On the recording device a miswired module fails with wgpu's
  own message (run, see the README). The pixel tests still need a GPU, or lavapipe.
- **The post stack fits.** Bloom, auto exposure and colour grading are each one file in `modules/`, one
  WGSL file, one field in `DefaultModules` and one line in its `record`; `Tone::new` gains the targets it
  then reads. Bloom's part-size targets add a variant to `Extent` in its own issue.
- **The crate's doc**, `docs/architecture/crates/loom-render.md` (the issue's `render.md`, moved by #109),
  describes the device, the frame, the trait and the recording device, lists shadow, prepass, ao, lit, sky
  and tone as built modules and bloom, auto exposure and colour grading as planned. The issue's AC names
  shadows, prepass and AO as planned; its amendment builds them here.
- **A decision record**, number 004 in `docs/decisions/`, for the `noop` feature, in the impl PR.

## Hot files

- `crates/loom-render/src/gpu.rs` is 589 of R7's 600 lines and every render change edits it. It splits
  into `device/` and `modules/`; what is left names the default list.
- The crate's `passes/` folder is a collected folder, one pass a file. It becomes `modules/` beside it, one
  module a file, collected the same way. The default list stays a hand-written list in `gpu.rs`, because
  its order is a decision, not a collection.
- `docs/architecture/crates.md` was the one file on `drover hotspots loom`; #109 froze it and gave each
  crate its own doc, so this issue edits `docs/architecture/crates/loom-render.md` only. The list is empty
  today.

## The `.drover/arch.toml` lines

The impl PR replaces the `[[collect]]` entry for the crate's `passes` folder with

```toml
[[collect]]
dir = "crates/loom-render/src/modules"
glob = "*.rs"
```

and adds

```toml
[[layer]]
name = "render-device"
paths = ["crates/loom-render/src/device/**"]
mods = ["crate::device"]
may_use = []

[[layer]]
name = "render-modules"
paths = ["crates/loom-render/src/modules/**"]
mods = ["crate::modules"]
may_use = ["render-device"]

[[ban]]
pattern = "pub(crate)"
paths = ["crates/loom-render/src/device/**"]
reason = "a module of this crate reaches the device and the frame through the pub API a caller's module has"

[[ban]]
pattern = "modules::"
paths = ["crates/loom-render/src/modules/**"]
reason = "a module names no other module; they meet through targets handed to new"

[[ban]]
pattern = "super::"
paths = ["crates/loom-render/src/modules/**"]
reason = "a module names no other module; they meet through targets handed to new"
```

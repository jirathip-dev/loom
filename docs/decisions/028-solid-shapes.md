# 028: solid shapes that can be joined, cut and printed

Status: the owner chose an engine of our own on 2027-01-02 (#413), on condition that a trial passes. **The trial is built, and it passes** ("What was measured").
The crate lands in parts: first making solids and writing them as a print file (#415), then joining and cutting them (#416). The branch `solid-trial` holds all of it as it was tried.

The first user is an app that designs climbing grips and gives them out as files for a 3D printer. It joins blocks and bars and cuts holes, and a printer needs the result to be one closed skin.

## Which engine

| Considered | For | Against |
|---|---|---|
| `manifold-rust` | written already, about a third faster in a browser | young and little used, three times the size in a browser, and the dent in this app's cradle came out with doubled slivers unless a part was moved by 0.01 mm |
| `manifold` in C++ | tried by many | not Rust, and it needs its own build for the web |
| **our own crate, `loom-solid`** | no dependencies, exact, small | we have to prove and keep it |

`manifold-rust` and today's app are only what results are compared with. None of their code is in the crate.

## Its place

`loom-solid` names no other loom crate and no crate from outside, and knows nothing of grips, GPUs or files: it returns the bytes of a print file, and the app saves them.
A game or an app that does not name it does not build it. `#![forbid(unsafe_code)]` holds, as R5 asks.

## How places are rounded

- Places given in millimetres are rounded **once**, to a grid of 1/65536 mm, no farther than 1024 mm from the origin. A place outside is an error, never a wrong shape.
- After that nothing is rounded. A flat face is a plane in whole numbers, and a corner is the point that three planes share, kept as a fraction of whole numbers of 256 bits.
- Which side of a plane a corner lies on is asked in `f64` first. Only if that answer is in doubt is it worked out in whole numbers.
- A mesh is rounded at the very end, to the `f32` that a print file holds, and its triangles are laid on the rounded places. A solid whose parts would touch, cross or vanish there is an error.
  (The trial drew edges under 0.0001 mm together instead. That could close a narrow gap or bridge, and triangles could still turn over far from the origin.)

## How ties are settled

Two faces in one plane, or an edge that lies in a face, are the common case here and not the rare one. They are not moved apart.
Each face asks what the other solid fills **just above** it and **just below** it, as two questions:

- The same on both sides: the face is kept or dropped as a whole.
- Different: the other solid has a face in this very place. The first solid speaks for both, and the second drops its own.
- Several faces that meet in one edge: the one that leans farthest over the piece decides.

## What was measured

The limits were written down before measuring: 128 flat parts a circle, 0.05% of volume, 0.02 mm of bounds.

| Check | Result |
|---|---|
| Parts of 33 set-ups against today's app: both grips, left and right, both axles, small to large hands, platform, foot plate | 269 parts, none outside the limits. Volume at worst 0.0401% off, bounds 0.0000 mm |
| The same with every bar 0.05 mm too thick, which must fail | 60 of 72 grip parts outside the limits |
| Edges that not exactly two triangles share, after rounding to `f32` | none in the 269 parts |
| Random joins and cuts on a coarse grid, where faces and edges keep meeting | 293,832 solids: no hole, and every volume adds up |
| Random joins and cuts at any place | 292,161 solids: the same |
| Six engines broken on purpose, one rule each | each caught within 6 seconds |
| Size for the web, compressed, with the grips' own code | 139 kB, against 430 kB with `manifold-rust`, which can do more |
| A whole grip in WebAssembly, the least of 14 turns | 0.41 s and 0.29 s, against 0.26 s and 0.17 s |
| The platform in WebAssembly | 0.31 s |

The times are from an Apple computer that was busy with other work, under Node and not in a browser. They say how the two compare, not what a phone will do.

What is not shown:

- Solids that touch in an edge alone share that edge among four triangles. That is right for such a shape, and some slicers complain. About 1 in 70 of the solids on the coarse grid had one, and 20 of the others. That
  each of these truly only touches is likely, as no check failed on them, and was not looked at one by one.
- No part was printed.
- Today's app cannot build the largest hand with M3 bolts, so those four set-ups have nothing to be compared with.

## What each part must hold

- The workspace's lints, with no unchecked index or cast outside the few lines that say why they are safe.
- Sines and cosines come from `libm`, so that one shape is the same on every machine (`../architecture/determinism.md`). The workspace had that dependency already.
- The random joins and cuts come with the second part, as properties in its tests, and each rule that settles a tie gets a test that fails without it.

# 014: a shot is written once, for its draft and its final frames

Status: accepted by the owner, 2026-12-28 (#286). It changes no rule: R5 and R11 stay as they are.

`loom-render` draws the drafts of a film and `loom-trace` its final frames. A film project should write a shot once and get both,
with the same framing, timing and colour.

## The choice

`loom-trace` names `loom-render` and turns its scenes into the plain data that its painter draws (`Reel`).

| Considered | For | Against |
|---|---|---|
| a scene format of its own for final frames | no arrow between the two crates | every shot is written twice, and the two drift |
| the join in a new crate | `loom-trace` stays free of any loom crate | one more crate for a thing that has one user |
| the join in each film project | nothing to add here | each project writes it again, and none is told when a scene gains a part |
| `loom-render` or `loom-film` names `loom-trace` | one call does it all | every game would build a path tracer, and R11 forbids it |
| **`loom-trace` names `loom-render`** | one join, tested here against real drafts | the crate builds `loom-render` too, which a film project does anyway |

`loom-film` is named by the examples and tests alone, as a film project names it.

## What follows

- `loom-render` hands a scene out as plain data (`Device::hand_out`) and finishes light that was drawn elsewhere (`Gpu::develop`). It
  does not know by whom.
- What a final frame cannot show is in `Reel::missing`, never left out in silence.
- The plain data can go into a folder, so frames can be drawn on a machine that has neither the film project nor a window.
- How many samples a frame needs, how its grain is cleaned and which machine draws it are not decided here (#287).

# 014: stuffed things

Status: made with #288, 2026-12-28. It adds no crate, no dependency and no arrow, and changes no crate rule.

`loom-physics` held hard pieces and joints. A toy or a pillow has to give where it is pressed, keep its volume and come back.

## The choice

A `Soft` is solved in `loom-physics` itself, in the same sub-steps as the pieces and joints. It is no `Piece`: a piece has one place and
one turn, and all that reads those would have had to learn that a soft one has many.

| Considered | For | Against |
|---|---|---|
| points held by many small constraints, solved one after another | short to write, the usual way in games | a crate weighs hundreds of times more than a point under it, and such a chain of constraints then sinks and shakes |
| the real stiffness of the material, solved whole each step | right at any stiffness | a new large matrix to solve in each part of each step |
| **a fixed stiffness to look ahead with, the real forces to go by** | one matrix, made once; each push knows at once how the whole gives | what springs back is slowed at high stiffness, as if there were more stuffing |

## The method

- **A lattice of cubes** fills the form that the caller's `Part`s make together. Each cube holds its form, however it is turned, and its
  volume. A mesh of the caller's is bound to the cubes, so how it is drawn does not depend on how fine the lattice is.
- **Where it is at rest is exact.** The forces are those of the material; only how it gets there is worked out with the fixed
  matrix, which is never softer than the material. If it were softer by more than a quarter, stiff things would never lie still.
- **A push moves the whole as one hard thing, and bends it on top of that.** The fixed matrix alone would hold it back from turning. So what
  turns and moves the whole is taken out of it and done exactly, and momentum and spin are kept. It goes round in the look ahead too: straight on, a ball that a
  hard hit spins would swell to many times its size in one long part of a step. As with a hard piece, it turns by at most 0.6 rad in a part.
- **A hit harder than its spring can stop** would squash it flat, as the stuffing of a pillow weighs too much for its spring at 60 m/s. So the
  part of a speed that is more than a fifth of how fast a squeeze goes through the material is met by a drag that grows with it. The matrix
  counts that drag in before the hit, from how fast the two come together, so most of the thing stops at once and not just its skin. It only
  takes energy away, and an ordinary landing has none of it.
- **No more than 200 m/s** is held after the pushes and before anything moves. What the whole does counts first, and the wobble gets what is left,
  so a wall that comes faster than that does not tear the form apart.
- **How a cube, or the whole, has turned** is looked for from where it last was. A long thin form says little of a turn about its length, so each
  step takes into account how much the form resists a turn about each way. Just half a turn off, nothing says which way
  to go, so each time it is asked first whether a half turn about some axis brings it nearer. A pose may turn a thing by any amount before it is let go.
- **All the places that are pushed know of each other**, so a contact costs as much as there are other contacts, not as there are cubes.
- **What meets it is a ball just behind its skin**, but the push goes in at the skin itself. With the push at the middle of the ball, a
  thing as thin as two balls could not give at all. A ball is met only from the side its skin faces, since in a flattened thing it
  may come out at the other side. From any other side it is met at the skin alone, as a point: so what is crushed or folded still has all of
  its skin on its own side of a wall, and yet may lie as flat as it is pressed. A point within 0.5 mm of a hull is pushed
  straight out of a face, since the way between the two is then mostly rounding.
- **A place on the skin knows the side it was last pushed out to**, so one that a hard hit takes past the middle of a thin wall is not put out at
  the far side. It forgets that once either of the two is put somewhere else. The pushes are gone over again, at most 32 times, while one still changes a speed by more than 1 m/s. Only hard hits need it.
- **All that a step wakes is awake before anything asks what holds it up.** Else a thing that is hit in its sleep falls for a step.
- **The lattice is measured from the first part**, not from the origin of the caller's space: a million metres out, its corners would all be one.
- **A longer step after a shorter one** keeps how far it wobbles in a step and not how fast. The look ahead weighs more in a longer step,
  so the same speed would be more energy than there was, and steps of changing length would shake a pillow to pieces.
- **A pose has two parts**: a spring that brings each place back to it, and a stop. The spring alone would let a heavy thing in as deep as
  it is heavy. So a piece also meets the pose itself, moved in by as much as may be given, and that is as hard as a wall. Then no
  weight gets deeper, however light the stuffing. A seam to what is led has the same stop. It is asked where the pose is now, and what comes
  next is looked ahead for only before it moves. After the last move of a step the pose may stop, so a push over a gap that is still open would
  be for a way it never goes.

## What joins it next

Nothing in the solver's part (`solve/body.rs`, `ends.rs`, `dab.rs`, `stitch.rs`) knows of cubes. It asks for places with weights, the
matrix `Give`, and what the thing pushes its own places with (`Soft::strained`). A bendy thing (#299) is a row of places with another
`strained` and another way to fill `Give`; contacts, seams, poses, sleep and `Press` are then there for it as they are.

# 012: where two surfaces meet

Status: made with #292, 2026-12-28. It adds no crate, no dependency and no arrow, and changes no crate rule.

`pick` finds what a ray meets, and `loom-physics` knows simple hard shapes. Nothing told where two posed or bent surfaces
meet: a paw on a leaf, a foot on moss.

## The choice

It is the module `touch` of `loom-render`, beside `pick`.

| Considered | For | Against |
|---|---|---|
| **`loom-render`** | it owns `Skin`, a palette, `Coat`, sway and blink, so what is touched is what is drawn, held by one test against the pixels; film, apps and brushes have it already | a simulation that wants it builds `wgpu` too, and the sim-lints do not run on it |
| `loom-core` | the sim-lints hold there, and no GPU comes with it | it knows none of those types (R4), so the skinning, the fibres and the wind would be written twice and drift apart |
| `loom-physics` | it finds where hard shapes meet | it names no loom crate, and its method is for convex shapes in motion |
| a new crate | a caller could leave it out | nothing here needs one: no new dependency, and code that is not called costs a game nothing |

## How physics shapes come in

`loom-render` and `loom-physics` name each other nowhere, tests included. `loom_physics::Outline` is a shape as plain points,
triangles and a radius, and `Touchable::hull` takes just those. The caller, who names both crates, hands one to the other.

## The method

- **One form for all.** Everything is triangles, with a radius around them for balls and capsules. So every pair is one search.
- **A tree a thing, made once.** It is built at rest and keeps its form in every pose; only its boxes are made again.
- **Inside** is how often a surface goes round a point, counted on a line straight up. A sheet with open edges has no inside.
- **Inside ground** is all that is straight under any triangle of it, whichever way that faces. Sides that face up and down are not set
  off against each other, else what is under a slab, or under terrain drawn from both sides, would be out. So the hollow under an overhang
  is inside too. What is under an edge or a corner counts, the same at every side; an upright triangle covers nothing. Depth is still the way
  to the nearest triangle, so a thing below a slab is as deep as it is far from the underside.
- **Ground ends at open edges**, and a thing may come under it past one of them and cross no triangle: a post whose ends are both under holes.
  So what is out of a solid is ruled out by its way to the surface, but over ground only where no triangle of the ground hangs over it. A
  piece whose corners are all out is cut to the sides of each triangle over it, and what is left is looked at. The cut is wider by the last
  bits of an `f64`, and a place it finds is inside with no second look: one along under a slanting edge may round to just beside it,
  and would else be in the ground at one `reach` and out of it at another.
- **Depth** is how far the deepest place of either lies under the other's surface. For things that are not convex a least push
  apart has no quick exact answer, and this has. A thing with a `round` is judged by the outside of all its parts together: every place of the
  other's core may be the deepest, not only the one that is nearest to a core or deepest in one, since there another part may be over it.
- **Two levels, one search.** Both open the parts that may be nearest or deepest first. The rough one stops once nothing left can be
  better by more than the caller allows, so its largest error is a promise and not a measurement.
  What is inside comes first: every triangle that may have a corner inside is looked at, however shallow, so what has a corner inside is
  so at any `reach` and level. A rough distance only rules places out: one that may be the deepest yet is measured exactly before it is
  kept, so a place on the very surface never takes the turn of one that is inside. Only where surfaces cross may the middle of a triangle whose corners are all
  out be missed, no deeper than a third of what is allowed. Surfaces found that near, or so near that their `round`s may meet, are searched
  again for the nearest places of all, so a rough look never turns a touch into a gap.
- **64 bits within, 32 without.** Corners are `f32`, as drawn. All that is worked out from them is `f64` (a feature of `glam` that
  `loom-core` has on too), so lines that nearly run together and triangles hundreds of metres wide cost no accuracy. A `Spot` has its
  share in 64 bits for the same reason. No search is cut short by where in the world it is. `reach` is stretched by half of the last bit
  of an `f32`, counted along the way between the two places: a thing far out along x is no less sure of its z.
- **Where nothing is between two places**, or no more than the last bits of an `f32`, they do not tell the way. It is then the one that parts what
  is there: every triangle of both that meets the place gives the ways it faces, every pair of their edges the way square to both, and
  the first in a fixed order is taken that leaves the most of each thing on its own side. So blocks that rest on each other part square to the
  faces that meet, though the place found is a corner of three faces.
- **On the outside.** Straight out of a core is not always the outside: a post right through a floor goes on that way, and a crook has the other
  arm there. Both places are then moved aside together until they are out; where the other surface does not go on that way, the one
  that is inside goes round the other at the same distance. So the gap stays the depth of the core and the `round`. Where no core is
  in the other thing but the way out is covered, as in a crook or where balls overlap, the gap is the way to the nearest outside there is.
- **The nearest outside** of a thing with a `round` is found from below. Every place of the core has a ball around it that holds no outside. The
  nearest place that a few such balls leave free is where one, two or three of them meet, which has a formula, and it is never further than the
  true one. If it is still inside, its own ball is added. The search ends when it is outside, or when a way out is known that is no more than a
  hundred-thousandth of the `round` longer. So no nearer way out is missed for the first one that is found. After 512 balls, more
  than twice what any test has needed, it takes the best it knows.
- **A place on a round thing** keeps its way out of the core as the thing leans: it goes as a normal does, by the inverse of how the core
  lies in the pose, so what was square to the core stays so. Where the pose is nearly flat it only turns. If another part then covers
  the place, it is the nearest outside.
- **A seam may come apart** as a thing is bent. A pose looks whether the vertices that were in one place still are; if not, it is asked again
  whether the mesh has an open edge, and one that has is a sheet in that pose. The tips are made again too, so none hang between the sides.
  Two vertices are together if they differ along each axis by no more than the last bits of the numbers that axis was worked out from, so
  a mesh far out along x is no less sure of its y.
  Those that are together are then put in the very same place, the first one's, before anything is looked for. Else the line that counts
  the inside could slip up through a crack as wide as a rounding, and what is deep in a solid would be out of it.
- **How deep a part can be** is held by a few bounds. No place is deeper than the part's middle by more than the part's size, and none is
  further from the surface than the part's furthest corner is from any one triangle of it. The second ends the search at once on
  flat things, where every place is as deep as the next. Under a `round` that is the way to one place on the outside, and a piece is also done
  with when all of it is out once it is moved as far as the deepest place found is deep.
- **Tips at an edge.** Fibres stand up from every face, so where faces meet the tips go out as far as takes each face to its full
  height, up to four times that at a spike.
- **Tips where skin is pulled, and of wool.** `Coat::tall` and the pose repeat in Rust what `comb.wgsl` and `ribbon.wgsl` do to a fibre's
  height, the coil of wool and the limit on a pulled skin included, since nothing is read back. A GPU test holds the two together.
- **Tips by the mask.** A place has the height that is mixed from the mask at its triangle's corners, and none where that is too short to grow, as
  for `Coat::roots`. So a triangle is cut along the line where its fibres begin. There, and where the two sides of a seam differ, the
  tips are closed by an upright wall, so a solid stays one. Where many heights meet over one vertex the wall goes from the lowest of them to
  the highest and no lower, so nothing hangs down to a skin whose fibres all stand.
- **The same bits**: no thread, clock, randomness or unordered map, and ties go by a fixed order. Nothing is read from the GPU.

If a simulation comes to need this without a GPU, the searches (`touch/near.rs`, `deep.rs`, `ground.rs`, `tree.rs`, `triangle.rs`) name nothing
of the renderer but a box, and can move to a crate of their own. That is a new crate, and so the owner's call.

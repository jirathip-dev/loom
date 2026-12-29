# 017: cloth

Status: made with #294, 2026-12-29. It adds no crate, no dependency and no arrow, and changes no crate rule.

A cape, a blanket, a flag or a tent is wide both ways and has next to no thickness. The lattice of a stuffed thing (014) would need cubes as small as it is
thick, and a bendy thing (016) bends one way only.

## The choice

A cloth is a `Soft` too, a third kind behind the trait `Body`, so seams, poses, wind, sleep, saving and `Press` are the ones that the others have. Inside, it is a net
of triangles: places with a weight each, ties that resist a stretch and folds that resist a bend.

| Considered | For | Against |
|---|---|---|
| strips of bendy things side by side | nothing new to solve | it would bend one way and not the other, and tear between the strips |
| the whole net in one matrix at each part of a step | right at any stiffness | the matrix changes with every fold and every touch, and takes far longer than all else for a cloth of 400 places |
| ties solved over and over in each part of a step, starting from what they bore before | few parts | what was borne before no longer fits once the cloth has folded: a fine one gained energy until it flew apart |
| **many short strides in each part of a step, each tie and fold solved once in each** | gains nothing, needs no memory, and as many strides as its stiffness asks for | what touches it goes in strides with it |

## The method

- **As many strides as its stiffness asks for**, a power of two up to 64 in each part of a step. A `rough` one takes about a third as many.
- **Always the same order.** Each stride solves the folds, the ties, the seams, what touches it and the ground, and each from its first to its last. What is solved but once ends up
  elsewhere if the order is turned round, and a cloth solved to and fro by turns shook for ever.
- **A panel with a corner bent inward is cut in two there first.** Cut across from side to side as others are, it would lie on itself and weigh too much.
- **A bend is told by three folds at once**, along a triangle, across it and aslant. One by one they made a cloth up to ten times too stiff along some ways of its triangles.
- **A fold it is made with is kept by how far it is bent**, not by where it points, so it cannot turn the cloth by itself.
- **A fold is never stiffer than its strides can bear.** In a piece far narrower than its `grain` it is so stiff that 64 strides do not do, and it drove itself metres away from rest. There, and in one made of
  something so stiff that 64 do not do either, it gives more than what it is made of would. A `rough` cloth takes as many strides for its folds as any other. Whether a flat piece is made bent is told only where that is more than rounding.
- **It is met at its places and along its ties**, a little further out than half its thickness, and by the corners, balls and ends of others between them. A triangle holds right up to its sides, where
  something touches it or where its middle would come through. The end of a tie holds only what no triangle next to it meets first: else it would push aside what lies beside it, and left out it would be a gap.
- **Two cloths also meet where a tie of one crosses a tie of the other.** Narrow strips, tips and brims cross with no place of either over a triangle of the other. Which side each was on is kept from step to step.
  A cloth does not look for that in itself: tried, its own ties held a pile of folds awake, took five times as long and tore at one that was pulled hard. So a strip narrower than its `grain` may go through itself where it crosses itself.
- **A step is gone in parts too when two cloths come together by more than a quarter of their grain in it**: they whip round each other before they are looked at again.
- **A pose holds off what meets the cloth before the cloth itself does**, as a wall that lies as far behind it as it gives. Pushed by the cloth alone, which weighs next to nothing, a ball took it 12 cm past a pose that gave nothing. Then no place is moved past its
  limit in any stride, but where the ground, a hard thing that is not free or a pinned cloth holds it off.
- **What is sewn to it is held to the pose too.** Held by the seam alone it pulled at a place that weighs next to nothing and was put back in each stride, and so fell away from a cloth that never moved. Another cloth is held so in each stride,
  and all else once in each part of a step, as what is sewn to other things that are led is.
- **How hard it meets is told by where its pose makes it go**, also in the step in which that sets off.
- **What a place has gone in a step is kept apart from where it is.** Far out in the world a stride is less than the last bit of where a place is, and would be lost each time. What does not fit at the end of a step is kept for the next.
- **What it meets is looked for where it will go, not where its speed points.** It is so light that a gust takes it from rest through a wall in one step. So the wind, its weight, its pose, its pins and its seams are asked first how far they would take each place.
- **Where it is pinned it is solved as a wall is**, not in strides: it cannot be moved out, and what lies there may be far heavier than a place of it.
- **What lies next to a place along the cloth does not touch it; what is as near only through the air does.** Told by the distance alone, two layers of a close fold would go through each other.
- **What has sunk in is moved out, and given no speed for it.** A push that also gave speed would throw something this light about.
- **The outside of a stuffed thing is taken as even between the places where it is met.** Met as the small balls that others meet, it would let a place of the cloth sink between two of them and push it out sideways.
  That tore at a blanket until it was more than twice as long.
- **A stuffed thing answers after the strides.** In between, a push on it moves only the places it is on, by their own weight. Then all of it is told at once. That keeps what is pushed in balance and costs little for each push.
- **It stays on the side of itself that it is on**, one triangle over each place and one under it. Where a tie already goes through the triangle, neither side is right for all, and pushing would never end. There it is held where it is.
- **A step is gone in parts while a cloth whips together**, by the means that 016 made for poses that turn. What meets is looked for once a step, and a fold that turns by more than 0.2 rad in one would be through its neighbour first.
- **What is led is free but for its pins.** A pose for all of a cape would have to be drawn. So gravity pulls on it and it meets what does not give way, unlike other things that are led.
- **The air sees how broad it is, not which side is out.** Each triangle at a place is counted by itself, so panels told the other way round, or three that meet at one side, catch what they should.
- **What it is sewn to it still meets**, but for the triangles that have a corner in the seam. Other soft things do not meet what they are sewn to, so that bones may lie inside them; a cape has to lie on the back it hangs from.
- **Still air slows it as if it went at least 0.25 m/s**, else the last small sway of a hanging one takes minutes to die.

## The smaller setting

`Soft::rough`, with a wider `grain`. It does not meet itself nor other rough ones. It comes to rest where the fine one does within a few centimetres.

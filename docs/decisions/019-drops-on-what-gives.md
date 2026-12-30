# 019: drops on what gives, what is thin and what moves

Status: made with #323, 2026-12-29. It adds no crate, no dependency and no arrow, and changes no crate rule.

The drops of 018 landed on the ground and on hard things that stand still, and fell through all else.

## The choice

A drop stays what it was. What is new is that a thing has a way through the tick, and a drop is held against the thing as it is by then.

| Considered | For | Against |
|---|---|---|
| soft things met by the balls and lines that `World` meets them with | nothing new | those are made for things as large as a hand: a drop of 1 mm would lie in the air or in the cloth |
| a grid of distances round each soft thing | one question for any form | made anew each tick, and a leaf half a millimetre thick needs a finer grid than there is room for |
| things frozen where they are at the end of the tick | simplest | what swings by a drop's width in a tick goes past it, and a drop on it jumps |
| **the outside as triangles whose corners go straight on through the tick, and hard things as the shapes they are, turning evenly** | a drop lies on what is drawn, nothing slips through, one way for all soft things | costs two to four times as much as things that stand still |

## The method

- **A tick goes from where each thing was to where it is.** `Drops` keep where all was at the end of their last step, with drops or without. What is new or was `put` elsewhere is taken to have come at the speed it has now, so it sweeps no drop away on its jump.
- **Hard things keep their exact shape.** Seen from the drop, the way goes on to where it would meet the plane at the nearest place if that came as fast as any of the thing can, and is asked again from there. So the first touch is never passed. Beside the axis of a wide thing that turns this gets on too slowly, as its far end is so much faster: there it goes on in 4096 parts and halves the one in which they meet.
- **Soft things have an outside of their own**: a closed one for each part of a stuffed thing, a tube with a lid at each end for a bendy one, a sheet with two sides for a cloth. Its corners are bound to the thing as those of a drawn mesh are. It is made once and then only moved, and made anew if anything it was made from is another. A round side has as many corners as keep it within 0.4 mm of the true round, and never fewer than 32.
- **The way out is even across the corners between triangles**, or a drop would run down a row of flat facets. At a sharp edge it is the way from the edge.
- **Which side of a sheet a drop is on is told by where it was**, not by where it is now. On the very middle there is no other way to tell.
- **A drop that lies goes along.** Its speed is kept against what it lies on, so on a thing that goes evenly it sticks, runs and stops as on one that stands. In each part of a step it is taken along first and slides then.
- **What lies is held against what moves as well.** The middle of its height goes the way that its bed takes it, and is held against all but that bed. What it meets it goes over to, and goes on with that for the rest of the part. A drop on what stands asks only for what moves, so where nothing does it costs nothing.
- **What it feels is gravity less what its bed speeds up by.** So a thing that stops short throws its drops on, one that shakes throws them off, and one that falls freely keeps them. Nothing tells these cases apart. What speeds up from one tick to the next is spread over the tick; what turns draws it to the axis as well, by where it is.
- **A landing is told against the surface**: `speed`, `slide` and `impulse` are what a sound and a stain need, on a thing that comes at the drop too.
- **Pushing is a call of its own**, `Drops::push`, after `step`. `step` still changes nothing in the world, so a world without that call is as it was. A drop takes what is light along and does not bounce, so what is felt is less the lighter the thing is. It is felt at the place that was hit, which has gone on by the end of the step.
  All that hit one thing in a tick are weighed against each other, 16 times over, until none is faster than the place it is on: each by itself would give what the others already gave, and twelve light drops would send a leaf off faster than they came. Only then does each drop on that thing, whether it landed now or lay there, take the speed of its own place.
  What would set off at less than 1 cm/s is not pushed and not woken, or rain would keep every crate awake.
- **Where nothing moves nothing is new**: no way is followed and no soft thing looked for, and a step that a tick breaks off is made again as in 018. Where anything moves it goes on from what was shown, since what moves is another in the next tick.

## What was left out

- **The weight of drops that lie** does not bend a leaf, and one that slides along does not drag it. Both are far less than the hits of the rain.
- **The ticks matter where things move.** What moves is known only at the ends of a tick, so other ticks are other ways. The same calls still give the same bits.

## A body of water (for #301)

Proposed, and for the owner to answer before #301 starts.

**The method: the same drops, many and small, held at one density.** Each keeps its place and speed. In each short step they fall, are pushed apart where they are too dense, twice over, and then go no further than the outside of what they meet, by the very means above.

| Considered | For | Against |
|---|---|---|
| a height of water at each place | cheapest by far, good for a puddle | does not pour, splash or fill a cup that is tilted |
| particles in a grid that keeps the water from being squeezed | the most water for the time, best for a tub or more | the wall of a cup or a leaf is thinner than a cell, so water leaks through or stands off, and each thing has to be put into the grid each step |
| **particles held at one density** | does not leak, since a drop passes nothing; pushes what floats by the `push` there is; what splashes off is a drop of #295 | water is a little soft, each step is short, and the cost grows with all of it, not with its surface |

**What it costs.** A trial of the water alone, let go as a column in a box with one thread, took 1.1 µs of the processor for each particle in each step, the same with 2000 and with 60,000, on a busy M6. It was squeezed by 2 to 5 % on the mean while it splashed. Meeting things is not in that: a drop of today takes 0.2 µs a step over what stands still and 0.7 over what moves and gives.

| | Particles | How much water | Steps | With what it meets, about |
|---|---|---|---|---|
| live | 1000, 6 mm apart | a cup, 0.2 l | 4 in 1/60 s | 5 to 7 ms a tick |
| film | 60,000, 3 mm apart | a pan, 1.6 l | 20 in 1/24 s | 1.6 to 2.2 s a frame, once |

So a film of ten seconds with a pan of water takes about 7 minutes to make, and is then drawn from what it saved. Live there is a cup and no more; a live puddle stays drops that lie beside each other. More than about 5 l is out of reach of this method, and #301 asks for no sea and no river.

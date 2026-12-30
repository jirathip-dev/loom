# 021: a small body of water

Status: made with #301, 2026-12-30. It adds no crate, no dependency and no arrow, and changes no crate rule.

The drops of 018 and 019 lie beside each other on a flat floor and on top of each other in a hollow. They fill no cup. #301 asks for water that does, splashes and pours, and pushes what floats or falls in.

## The choice

The method is the one that 019 proposed and the owner agreed to: particles held at one density. What else was thought of is there.

**No caller sees a particle.** `Water` gives its outside as triangles (`Skin`), what it touches (`Touch`) and each splash with its place, speed and size (`Splash`), and takes a form to fill, taps and a fineness. Another method can take the place of this one with no change to a game, to `Wetness`, to sounds or to drawing.

## The method

- **Each step the water falls, is pushed apart where it is too dense, and goes no further than what it meets**, by the way through the tick that 019 gives each thing. How hard each particle was pressed is kept for the next step to begin with, so three rounds are enough. A wall counts as if there were water behind it, or a thin cup would hold less than a wide pan.
- **What moves goes on through the tick with the water in it.** `Water::step` comes after `World::step`. In each of its short steps the water and the things push each other and share what comes of it by how heavy they are, all at once for each thing: a hard one as a whole, something soft by each of its places and what ties them together.
- **The world feels the water in its own next step.** Else it would let a boat fall for a whole tick and the water throw it back. For a hard thing that is only as much of the push as was there in this tick and the last, so what a splash gives once is not given twice.
- **No energy comes from nothing.** This is what keeps it calm. Water that is held at one density by moving it gains speed from each fault, and a light leaf between two such faults is thrown out of the cup. So each step is counted out: the water may have no more than it had, what gravity and the walls gave it, and half of what it lost in the step before. A wall gives no more than there was in how fast the thing went, and something soft gets no more than the water gave.
- **Something soft knows how it was at the start of the tick.** A cloth in which each step holds only what the last one left gets longer and shorter thread by thread, and flings the water out once the world pulls it straight. Each of its ties also draws it back to what it was. A stuffed thing gives all over and is not squeezed flat.
- **Only the outside draws itself together.** Were particles deep in the water to draw each other too, they would lock, and a board half as heavy again as water would hang in it. A puddle is 6 to 7 mm deep by this, as one of real water.
- **What comes fast is met on its way.** How far the fastest thing near the water goes in a step tells whether a particle may be left unchecked, so a paddle does not pass through between two steps. Water that lands is told of once, with its speeds straight on and along what it hit; for water that is the way out of the level it falls into.
- **A wall slows only what is close to it**, by how thick the liquid is.
- **What is thrown off and all by itself becomes a drop** of `Drops`, which bursts, runs and dries as any, and a drop that falls in becomes water. `Water::mix` does that and loses nothing. `Water::step` leaves the water as it is in the `World`, so a drop is stopped where it comes into the water on its way and not where it would have landed. That holds until the next `World::step`, or until `Water::clear` takes it out of the `World`, and copies of the water that are kept change nothing of it. Where there are more waters than one, a drop goes into the one it came to, whichever `mix` is called first. Nothing goes over through a cloth, and nothing where there is no room for it. `Wetness::dip` wets what the water touched, out of the water.

## The limits

| | Set by | How fine | How much | Steps | Took |
|---|---|---|---|---|---|
| live | `Water::live` | 6 mm | a cup, 0.2 l | 4 in 1/60 s | 6 to 10 ms a tick with two hard things in it, 18 to 25 with a cloth and a stuffed ball |
| film | `Water::default` | 3 mm | a pan, 1.6 l | 20 in 1/24 s | 2.6 to 3.4 s a frame, once |

Both on a shared 4-core cloud machine with one thread. Since then a live tick has got about a twentieth dearer by the count of instructions, for what comes fast, for splashes and for drops. On a Mac mini that was busy with other work it took 6 ms with two hard things and 23 with the soft ones, and a film's frame 3.7 s. A film saves `Water::frame` once a frame and is drawn from those.

- **More than about 5 l is out of reach**, and there is no sea and no river.
- **Nothing finer than a particle is seen.** Water that is spread thinner than that lies in dots, and no water gets into a gap that is narrower.
- **What is flat sinks to within two particles of the floor and may stay there**, as the last ones do not leave from under it. Where it leaves a gap of only two particles round it, it sinks slowly. What lies flat on a dry floor is not lifted, since no water gets under it.
- **The level is right to about a twentieth**, and what floats to about a particle.

## What was left out

- **Air.** No bubbles, no foam, and a bottle does not gurgle.
- **What honey does when it coils.** A thick liquid goes slower, but what is much thicker than oil goes faster than it should.
- **Water in cloth.** A wet cloth keeps water off as a dry one does, and weighs as much.

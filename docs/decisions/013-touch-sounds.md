# 013: a sound for any touch

Status: made with #297, 2026-12-28. It adds no crate, no dependency and no arrow, and changes no crate rule.

`loom-physics` tells what knocked, and `loom-audio` makes sounds in code. Between them each caller picked a sound by hand.

## The choice

It is `Touches` in `loom-audio`: numbers in, `Play`s out.

- **Not in `loom-physics`.** It names no loom crate, and much that touches is no piece: cloth, leaves, a posed figure.
- **Not a crate of its own.** It needs nothing but the mixer's own types, and code that is not called costs a game nothing.
- **It names no other crate's types.** A `Touch` is a place as three numbers, a speed and a force. The caller, who names both crates,
  copies them from a `Knock`. Tests and examples keep to this too.
- **It gives `Play`s and starts none.** A film takes a `Play` as a `Cue` already, so live and film share one path and no code
  was added to `loom-film`.
- **`Play` has a `length`.** Volume and pitch were there; how long a sound lasts was fixed in its recipe. Without it each material
  would need a recipe for each size.

## The sound

- **Two voices, not a table of pairs.** Seven materials make 28 pairs in four contacts. Each material has its own four sounds instead, and the
  softer one muffles the harder, so a new material is one table and meets all the others.
- **Loudness from power**, speed times force, as what is heard is a share of the energy lost. It bends towards 1 and never passes it.
- **Weight from force over speed.** It is what a caller has without telling the size of anything. A heavy thing sounds lower and longer.
- **An impulse is spread over a fixed sixtieth of a second** and not over the step, or a game at 120 ticks would sound harder than one at 60.
- **Many are counted over 0.15 s** and not over one tick, or the same beads would rattle at a faster tick. The first of many is never
  delayed; only later ones wait, 0.05 s at most.
- **Kinds and materials stay apart** among many: a step through leaves is still a step.
- **Places stay apart** too. `Touches` does not know where the ears are, so it blends only what lies within a tenth of `far`. A sound in the middle of
  things farther apart would be heard where none of them is, or not where one of them is.
- **A blend is heard no farther than its touches.** Its place is their middle, which may lie nearer the ears than any of them. The mean square
  distance of the touches is that of their middle plus how wide they lie, wherever the ears are, so the blend's `far` is cut by that much:
  touches that are all past `far` stay silent, and a blend with nothing left of it, as when `far` shrank while it waited, is not played. Middle and width are kept in `f64`, and what `f32` rounds off is taken from `far` too, never added.
- **Each place draws its own numbers.** With one stream for all, a knock out of hearing changed the pitch and the noise of the next one here. So
  `Touches` keeps a stream a place, a place being as wide as `far` says, and `Play` has a `seed` that a recipe draws from in place of the mixer's next.
- **Each touch draws as many numbers**, whether one voice sounds, two or another sound instead, so to swap one leaves the next as it was. A swap of
  a touch that cannot sound draws from streams kept for such touches. Each of them draws, swapped or not, so no swap changes a later one.
- **A new `far` is a new start.** Places made for another `far` lie too close or too wide for this one, which costs time or lets in what is now out of
  hearing. So a place is forgotten once `far` is more than a tenth off what it was made for, and one that changes slowly does not start anew each tick.
- **A touch is heard or not at its own length.** A row of a few samples may sound from a heavy touch and be nothing from a light one, so what
  counts among many is asked of each touch and not once of the material.

# 022: thick matter that keeps a dent

Status: accepted by the owner, 2026-12-31 (#296, q7313: "Yes, particles on a grid"). Built in #350, with no crate, dependency or arrow added and no crate rule changed. What it costs with soft things in it, and its outside to draw, which this note had not measured, is in `docs/architecture/crates/loom-physics.md`.

Mud, snow and dough bear a little, give way under more, and stay as they were left. A `Soft` springs back and `Water` levels out, so neither can be made to do it by other numbers.

## The choice

| Considered | For | Against |
|---|---|---|
| a height of the ground at each place, pressed down and heaped up beside | cheapest by far, any size of field | only ground seen from above: no lump to pick up, no print in its side, nothing that sticks to a hand |
| a `Soft` whose form at rest gives | all that a `Soft` has is there at once | it cannot heap up, join or part, and its look ahead is made once for the form it began with |
| grains held apart by place, as `Water` is, that also rub and stick | our own code, and nothing thin is leaked through | how deep a weight sinks goes by how often it is solved, and it never lies still; see the trial |
| **matter that springs a little and flows once it is pressed too hard, carried by particles and worked out on a grid** | how much it bears is a number of the material, it lies still, heaps up and packs | many short steps, and what touches it is seen no finer than a cell of the grid |

**The method: the last one**, known as the material point method. `Thick` would be a value kept beside the `World` and stepped after it, as `Water` is. No caller sees a particle. It gives its outside as triangles, what it touches and how hard, and what to save for a frame.

A material is a few numbers: its weight, how stiff it is, how much it bears before it flows, how much more it bears under pressure, how it packs, and how well it holds together. Snow, mud and dough are then three sets of numbers, and none is named in the code.

## What the trial showed

A program thrown away since, with one thread: a hard foot of 10 by 25 cm let go on a bed of 40 by 50 cm, 15 cm deep, and lifted off after 1.25 s. The particles were 20 mm apart.

| | Load | How deep the foot went |
|---|---|---|
| snow | 5, 20, 70 kg | 0.2, 4.4, 12.5 cm |
| mud | 5, 70 kg | 0.0, 11.5 cm |
| dough | 5, 20 kg | 0.5, 7.2 cm |

- **The print stays.** It came back by up to 1 cm as the foot was lifted, and by no more than 0.1 cm in the 1.7 s after. Matter heaped up beside the foot, and all of it came to rest.
- **What rests can be left out.** Where nothing had moved for a tenth of a second the bed was not worked out. The foot went as deep to within 0.1 cm, and a bed at rest cost next to nothing.
- **Finer is deeper.** At 10 mm the foot went 5.9 cm into snow and not 4.4, 13.5 into mud and not 11.6, and 11.1 into dough and not 7.2. So a live print and that of a film are not equally deep, and 20 mm is too coarse for a foot this narrow.
- **Grains did worse.** In mud the 70 kg sank 11.8 cm with 4 rounds a step and 2.4 cm with 20. A print of 5.2 cm closed to 3.0 cm in under two seconds, and nearly all grains kept moving. Snow that packs was not made to work with them at all.

## What it costs

0.23 µs in each step for each particle that is not left out, on a shared 4-core cloud machine. The stiffer, lighter and finer the matter, the more steps.

| | Particles | How much | Steps | Took |
|---|---|---|---|---|
| live | 500, 16 mm apart | a lump of 2 l | 31 to 64 in 1/60 s | 4 to 11 ms in the worst tick, nothing at rest |
| film | 30,000, 10 mm apart | a bed of 30 l | about 120 to 255 in 1/24 s | 0.8 to 1.8 s a frame if all of it moves, once |

Dough is the cheapest and snow the dearest. The film's frame is reckoned from ticks of 1/60 s. On the same machine today's live cup of water takes 10 to 11 ms a tick with hard things and 26 with soft ones.

**Not in these numbers**: more than one hard thing, anything soft, and the outside to draw. Today's water takes two and a half times as long with soft things in it as with hard ones. The same may be so here, which is a guess and not measured. Live water and live thick matter in one frame would then be too much.

## The limits it would have

- **Live, about 2 l may move at once.** A larger bed is free only while it rests: when the foot landed, all 30 l woke and took 27 to 61 ms. Waking less is to be tried, and is not promised.
- **A field of snow is out of reach.** A bed under the feet is not, and the rest of the field stays drawn ground.
- **Nothing finer than about two particles is seen**: a palm shows live, and fingers need particles of about 5 mm, which a film can have in a lump of dough and not in a bed.
- **A wall thinner than a cell** has to be held against each particle by itself, by the way through the tick of 019. The trial had none.
- **Tearing** (#302) has a place to begin, since how well it holds together is one of the numbers. It is not part of this.

## How it would be built

1. The matter alone on the ground, with laws for what it bears, that it rests, and that the same calls give the same bits.
2. Hard things, both ways: slowed, marked, held up and stuck to.
3. Soft things, by what `Water` has for them.
4. Its outside, what it touches, saving, and the two scenes: a foot in a bed of snow, and a hand in a lump of dough.

The test scene (#298) waits for none of it.

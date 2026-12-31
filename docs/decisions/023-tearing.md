# 023: cloth and soft things that tear

Status: accepted by the owner, 2026-12-31 (#302, q7320: "Yes, this method, built on Mini (recommended)"), for all three kinds: cloth, stuffed things and bendy ones. This note is the proposal alone, and nothing of it is built yet. The building is #355, on the Mini only. It would add no crate, dependency or arrow and change no crate rule.

A `Soft` gives and springs back however hard it is pulled. A caller can take a seam out, but not part a cloth or a cushion that was made as one.

## The choice

| Considered | For | Against |
|---|---|---|
| things made in pieces, with seams that give way past a strength | next to nothing to write | it tears only where the caller cut it beforehand, and each piece costs as a thing of its own from the start |
| a tie that is pulled too hard is left out | short to write | the surface stays whole over the gap, or loses a strip of itself |
| a cut straight through triangles and cubes, wherever it runs | the smoothest edge | it leaves slivers; a tie half as long asks for twice the strides, so one bad cut makes the whole cloth dearer for good |
| matter on a grid, as `Thick` | tears by itself | no cloth is that thick, and all of it would cost as much as snow does |
| **the net opens along the sides of its own triangles, and the lattice between its own cubes** | surface and weight are shared out to the last triangle, nothing gets smaller, and what is whole is not touched | the edge is as fine as the `grain` |

**The method: the last one.** Where two triangles come apart, each place between them becomes two at the same spot with the same speed, each with the weight of its own triangles. Once nothing holds two sides together they are two `Soft`s. A stuffed thing does the same between cubes, a bendy one between two places of its row.

## When it tears

Tearing wherever one side was pulled too hard at one moment was tried first and is no good: a net four times finer tore at 3.5 N and not 11.8, crumbs came off at the pins, and the favoured line was ignored. What cured it:

- **The pull counts as a mean** over a few centimetres that hang together and some hundredths of a second. So the pull at which a strip tears hardly goes by the `grain`: 13.5 to 14.8 N whole and 11.2 to 13.8 slit, in the table below. The edge and the least piece do go by it.
- **A tear that has begun goes on at half the strength**, only from its own tip and only so fast. So it runs, and the rest does not shatter.
- **No crumbs come off.** The least piece is a dozen triangles or eight cubes, or a quarter of what the thing was made with, rounded up, if that is less. A tear that would leave less stops, and the piece hangs on.
- **A favoured line is a share of the strength along it.** Where it lies on a side that two panels share, the tear is as straight as the line. Elsewhere it goes along the nearest sides.

### The least piece

A dozen alone would be wrong for small things. A cloth of 10 × 20 cm has 16 triangles at a `grain` of 50 mm, so torn across its middle it leaves 8 on each side, and it would never come apart. At 25 mm it has 64, and would. So the least follows from the thing:

| A cloth, torn across its middle | `grain` | Triangles | On each side | A dozen alone | Least, as proposed |
|---|---|---|---|---|---|
| 10 × 10 cm | 50 mm | 8 | 4 | stays one | 2, comes apart |
| 5 × 30 cm | 50 mm | 12 | 6 | stays one | 3, comes apart |
| 10 × 20 cm | 50 mm | 16 | 8 | stays one | 4, comes apart |
| 10 × 20 cm | 25 mm | 64 | 32 | comes apart | 12, comes apart |
| 1 × 1 m | 50 mm | 800 | 400 | comes apart | 12, comes apart |

- **The quarter is of the thing as it was made**, also for a piece of a piece. So a small cloth ends as four pieces at most, and does not go on to crumbs.
- **What still does not come apart**: a piece under the least, such as one triangle at the corner of a cloth of eight, and a cloth that is a single triangle. From 48 triangles on the least is a dozen, which is 150 cm² at 50 mm and 38 at 25. To tear off less, take a finer `grain`.
- **The quarter is not tried.** The trial had the dozen and the eight alone. A small cloth with a pin at each end is to be tried first when it is built, as crumbs came off at the pins before. The least of a bendy thing is open too, and #355 is to set it.

## What the caller would see

- A `Soft` has a strength or, as today, none: newtons a metre for a cloth, newtons a square metre for the others. Lines are told with it, each with its share.
- After a step the `World` tells what tore: where, how hard, and what is now what. The heaviest part keeps the name, and the others get new ones.
- **Surface and fibres**: whatever was bound to the thing is asked for once more, and the answer is which part it is on and where. A fibre goes with the triangle or cube its root is in, whole. A triangle of the caller's own mesh goes with its middle.
- Pins and seams stay with the triangle or cube they hold. A pin right on the tear holds both sides.
- Lines, tips, means and the count a thing was made with are saved with the world. A world saved before has none, and tears nowhere.

## What the trial showed

A program thrown away since, with one thread, on cloths and on a cushion.

| A strip 20 cm wide of 100 N/m, pulled at its foot | `grain` 50 mm | 25 mm | 12.5 mm |
|---|---|---|---|
| whole: 20 N if the pull were even | 14.8 N | 13.5 N | 14.2 N |
| slit by 5 cm: 15 N if even | 13.8 N | 11.2 N | 13.2 N |

- **It begins early**, at 0.7 to 0.9 of the even pull, since the pull is highest beside pins and slits. With steps of 1/60 to 1/240 s the slit strip began at 11.0 to 13.2 N.
- **In two is two**: every strip and sheet came apart in two parts that weigh what the whole did.
- **A line at 0.4 of the strength**, aslant across a sheet of 60 cm: on a side of two panels the tear lay 0.5 mm off it on average at a `grain` of 25 mm, and 11 at 50 with a side slit counted in. Anywhere else 15 and 48. At 0.8 it hardly led the tear.
- **A ball of 0.5, 5 or 20 kg**, dropped half a metre onto a sheet held by two sides, tore a gap in it and fell through. The sheet stayed one thing, as it should. At 300 N/m it held the light one.
- **A cushion of 40 cm** pulled apart by its ends tore at the line it was given, and without one near an end where it was sewn on. One of the four, the finer one with a line, lost a lump at the end as well.
- **The same calls gave the same bits.** A sheet with a strength it never reached went just as one without, to the last bit.

**Not tried**: a least piece of a quarter, bendy things, fibres and a caller's mesh across a tear, a thing in a pose, drops and water on what tears, and saving halfway.

## What it costs

On a shared 4-core cloud machine, one thread.

| | 121 places, `rough` | 441 places | 1681 places | a cushion of 180 to 240 |
|---|---|---|---|---|
| no strength | nothing | nothing | nothing | nothing |
| a strength, awake, nothing tears | 0.01 ms a step | 0.05 | 0.21 | 0.03 to 0.06 |
| a step in which it tears, on top | 0.6 to 0.9 ms | 3.5 to 8 | 70 | 2 to 7 |

- **A live tick**: the `rough` sheet took 1.6 ms at worst while a 5 kg ball tore through it. The one of 441 places took 20 to 29, and 19 of that is what it takes at worst without tearing. So live is for `rough` ones, as it is now. The one of 1681 took 110 to 120 before it tore and 200 at worst; the trial works out the mean pull the plain way, which can be made cheaper.
- **The cushion** is made ready anew each time it tears. Its worst step was 3 to 9 ms with 180 places and 7 to 38 with 240, which has more of them after each tear. The times varied by several times from run to run, so the `bench` gate has to settle them.
- **Asleep** it costs what it does now. Two halves should cost about what the whole did, which was not measured.
- **A film** pays for each step that tears, and a frame may hold several. This is reckoned, not measured. It takes 24 frames a second, a tear in every step of the frame, and the times above for each step whatever its length:

| On top, for one frame that tears throughout | 441 places | 1681 places |
|---|---|---|
| 60 steps a second: 2 or 3 in a frame | 7 to 24 ms | 0.14 to 0.21 s |
| 240 steps a second: 10 in a frame | 35 to 80 ms | 0.7 s |

How many steps in a row tear was not written down, so what a whole film pays is not known. Frames in which nothing tears pay the second row of the first table for each step: for 1681 places 0.4 to 0.6 ms at 60 steps a second and 2 ms at 240.

## The limits it would have

- The edge of a tear is a zigzag as fine as the `grain`, but on a side of two panels. A torn cushion shows steps as wide as a cube, 4 to 5 cm in the trial. To look torn close up it needs fibres over it, or a finer thing.
- How far it tears in one step goes by its speed, a number of the material, not by how a real tear gathers pace.
- What is torn does not grow together again, and does not fray by itself.

## How it would be built

1. Cloth: strength, tear, two parts, the least piece for small and large ones, what the `World` tells. Laws for weight, surface, bits, and that what does not tear is as it was.
2. The favoured line, and what is bound to it: meshes, fibres, pins, seams.
3. Stuffed things, then bendy ones, by the same code for when it tears.
4. Saving, the `bench` gate, and two scenes: a sheet that a weight falls through, and a cushion pulled in two along a line.

The test scene (#298) is done and waits for none of it.

## What the owner decided

Asked in Drover as q7320 and answered on 2026-12-31: "Yes, this method, built on Mini (recommended)".

- **The method**: the one above, for cloth, stuffed things and bendy ones, in the order above, with a least piece that follows from the thing. Not taken: cloth alone, or another way.
- **The machine**: the Mini only. The proposal was made on a cloud machine, whose limit of six hours is too short for the building. Not taken: the cloud machine, one stage at a time.

The building is #355, written from this answer. #302 ends with this note.

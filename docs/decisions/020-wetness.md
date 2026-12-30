# 020: wetness by place

Status: made with #300, 2026-12-30. It adds no crate, no dependency and no arrow, and changes no crate rule.

The drops of 018 and 019 land, run and dry, and left what they touched as it was.

## The choice

`Wetness` is a value the caller keeps beside its `Drops`. It holds how much water is in and on each place that was touched, and gives that as plain values.

| Considered | For | Against |
|---|---|---|
| a picture for each thing, wrapped round its mesh | what a painter knows | asks for a mesh with a layout, which this crate has none of, and is as large for a dry thing as for a wet one |
| a value at each corner of a mesh | simplest to draw | a fine drop on a coarse mesh is lost, and a fibre has no corner |
| a ball for each landing, as `loom_render::Worn` takes them | draws at once | rain makes thousands on one spot, and water cannot spread or run from one ball to another |
| **places on an even grid across each thing, made only where water comes** | no mesh is needed, one way for all things, the cost goes by what is wet | the grid shows if it is coarser than a drop is wide |

## The method

- **All of it comes out of the drops.** What a place takes, the drop on it loses, and a drop that has given all is gone. So nothing is wet that no water reached, and on dry cloth a small drop soaks away.
- **Each drop wets what it touched, where and when it did.** `Drops` tells `Wetness` of each landing, each part of a run and each letting go, with its time in the tick. So one that slides off a board or joins another within a frame still wets where it struck, with water out of what is left of it or of the drop it joined. What came in a step that is not over yet is seen at once, but it does nothing until the next: it is kept and saved apart as `fresh`. So no water soaks in, runs or dries before it came, and it does the same however the time is cut into frames.
- **A place is where a line of an even grid meets the outside**, along that of its three axes which the outside there faces most. It is kept in the thing's own space at rest, so what is wet goes with a thing that moves, turns, bends or folds. Two places in one square of the grid are one only if no gap is between them. A cloth has one place for both of its sides, as it is wet right through.
- **Two depths of water a place**: `soaked` in the material, up to what that holds, and `film` on it. A drop leaves a film of 0.02 mm where it lands, lies and runs. The film soaks in at the material's own speed. What holds nothing, as glass, keeps the film and only shines.
- **Water goes from place to place** to the four beside it: evenly to what is drier, and down by how steep that way is as the thing lies now. A film runs down by the drops' own liquid, so what is thick runs slowly. The way is walked along the outside: round an edge, into a crease and up what stands there, on to a part that lies against this one, and across the sides that the triangles of a cloth share. Each part of that way is looked at all along and not only at its end: on parts by how far off the others are, on the ground every 0.8 mm. So it does not go through a board, be it thinner than a place, or over a gap of a millimetre or more, however that lies on the grid.
- **A place keeps three tenths of what it can hold** and gives on only what is over that. Without this a drop would spread for ever and fade, where a real stain comes to a halt with an edge.
- **What dries goes from the film first**, and goes slower once a place is nearly dry.
- **Steps of one length**, 1/60 s for a film and 1/15 s if `rough`, whatever the tick is. What is left over is carried on, as in 018. Which places are beside each other is saved as well, so that one that was loaded finds changed ground no sooner than one that went on. No chance, no thread, and no function that differs from one machine to another.
- **There is a limit, `most`.** At it, the thing with the most places gets its grid twice as coarse, with all its water, and so on in the same step until there is room or all are a metre apart. That is done as soon as a drop has no place to wet, before its water is left, so none that lands is passed over. So a limit that is lowered holds from the next step on, unless it is lower than the few places each thing needs. Were new places refused instead, a thing that is rained on late would stay dry.
- **`Stains` is what is saved and drawn.** Each `Stain` is a ball that is full to half its radius and fades to its edge, which is just how fibres take `Worn`. So fur and a plain face can be drawn from the same values. `Stains::at` tells how wet a corner of a mesh is, and `gathered` makes fewer balls for what takes only so many.

## The one simple look

`Damp::shade` is what a colour is multiplied by, down to 0.55 when full, as wet fibres are drawn today. `Damp::roughness` is how rough it looks, down to 0.08 under a film. No crate that draws is changed: neither may use this one, so the caller hands the numbers over. How that is to look in a film is #286.

## What was left out

- **Dripping from a hem.** What has soaked in stays in the thing until it dries, and gathers at its lowest edge.
- **The face of a cliff in the ground**, which is no height, so it has no place. A drop that lies on one keeps its water.
- **Weight.** A wet cloth hangs as a dry one.
- **From one thing to another.** A wet cloth that lies on a crate does not wet it.

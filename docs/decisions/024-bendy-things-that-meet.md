# 024: two bendy things that meet

Status: made with #352, 2026-12-31. It adds no crate, no dependency and no arrow, and changes no crate rule. It takes the place of what 016 said of
two bendy things; what meets a bendy thing and does not bend itself is met as before, to the last bit.

Two ears, straps or blades that crossed went through each other. The lines that a bendy thing is met by were made for what is hard or round: between two thin sheets
they slip past, and the pushes of two rows that both give were found one after another, so neither knew what the other did.

## The choice

| Considered | For | Against |
|---|---|---|
| letting them meet as they did, by their lines | nothing to write | 15 to 39 of 193 looks still showed one through the other, with 28 times the jerk and well over half as much time again |
| shorter steps where two are near | short to write | what slips past a line still does, and all the rest of the world pays for it |
| a push that grows with how near they are | smooth | firm enough to stop a fast one, it is a hard spring, and that trembles |
| **two strips, looked at and solved whole in each part of a step** | no gap to slip through, and one answer for both | each pair costs some milliseconds while it touches |

## The method

- **Each is a strip**: flat from one cut to the next, with two edges, or a round line if it is as thick as wide (`soft/strip.rs`). Where it bends between two cuts it gets more of
  them, up to eight times as many, as it is drawn in a curve and would else be met beside where it is. How many is looked at each time the knot looks, and not once a step: a straight blade that is struck
  bends by some 15 mm between two cuts before the step is over, and was met along the straight line.
- **Two strips meet at a corner over a face, or where two edges cross** (`soft/apart.rs`). Both are looked for on the way that they are about to go, by going no
  further at a time than the gap allows, so a fast one is met before it is through. Which side of the other each was on is known from the part before.
- **All the places where the two meet are one knot** (`solve/knot.rs`). It is looked for anew in each part of a step and not once a step, as a thin edge has moved on by then, and it is solved whole:
  each push knows how all of either row gives for it.
- **It tries out where they go.** A place that turns far goes elsewhere than its speed says, and a pose stops it. So the knot moves both, looks how far that is from what it
  thought and whether they meet elsewhere now, takes them back and solves again, for as long as that brings it nearer, and in 600 rounds at most.
- **A pose lets a place go only so far**, and the other has to go the rest. So how far each may still go counts as a gap of its own.
- **They touch hard, and softly at first.** Over the last 3 mm they slow down, so a touch is no knock. A push that gives a little was tried: it let more through and shook more.
- **They rub half as much as hard things would.** With all of it, two that slide along each other hook on and then snap free.
- **What may be dragged is known from the part before**, and a drag changes the less the further it is from what it was then. Else the drags of a knot's many places chase each other and come to no answer.
- **What no push can move is not pushed.** Next to a place that is held, a push of a newton second changes the speed by less than a millionth of a metre a second. To ask for more there asks for a push without end.
- **A pose that stops a strip is no push.** Where it comes to rest on the leash of its pose is found by letting it go on and looking how much of that the pose took back. So a push is not made larger for a way that the pose
  takes back anyway, and if both are stopped each counts the stop of the other.
- **One that its pose stops on what no push moves turns back before it goes back.** Next to a held end the other cannot give, so all the way has to come from the one that is led. It rolls over the edge, and its corners reach the end of the leash by that alone. To take back
  as much of its way as of its turn drew it into the held end a little in each part. Now it gives up its turn first. Everywhere else a leash takes both back alike, as before.
- **Once it leans like that, a push turns it no more.** Within half a link of a held end a push moves the next place mostly by turning it, and the wrong way: the far end of a strap of one link, pushed up 12 cm from its held end, goes down some 25 times as far as that place comes
  up. Its pose then took that turn back after each part, so the knot thought that it gave and it did not. Now what its pose has stopped is as good as fixed in its turn for the rest of the step: the knot asks anew how it goes for a push, and it goes up as a whole. Of 64 ways to lead one link over a held end at 1.5
  and 1.6 rad 63 went through before. That alone left 2, and with the next point none does.
- **Near its own held end it leans before its pose stops it** (`solve/lean.rs`). A link gives in its middle and nowhere else. So a led strip that is pushed in the link next to its held end cannot bend out of the way there: a push turns the next place and sinks it, and hardly lifts what is pushed. Each push turned it faster, from 21 to
  81 rad/s in six parts of a step, and sank it at 1.4 to 6.5 m/s, until it had used up all that its pose lets it go and had not gone up at all. Then the other had to go all the way, and was asked to turn 1 to 15 rad in one part, where 0.6 is the most. Now a place there that goes more than 0.4 mm against the push on it in one part of a step,
  next to how its pose goes, turns no more for the rest of the step, if what pushes it gives at most half as easily as itself. Two that only rest on each other sink by far less, and a rule that did not ask how far went on and off there and shook them. It is a way and not a speed, as a part is six times as long at 24 steps a second as at 144:
  with 0.2 m/s for all of them other crossings near these went through. From 0.3 to 0.5 mm, and from two to three fifths as easily, each crossing tried near these holds.
- **One that lies on what no push moves gives up its turn as soon as it feels its pose**, and not only once that stops it, wherever on it that is felt. How far it may still go is then counted without its turn. Else what it turned took the last millimetres, and the thin end of the other was whipped through it in the one part before it turned back.
- **One that comes more than 10 cm in a step** meets a strip that may have bent by then. So that is told of in more parts, and may turn twice as fast as else.
- **What meets is looked for along both ways a strip may go**: that of its pose and that of its pose with its lag. So a held end that is moved into one that sleeps wakes it in that same step.
- **A `rough` one is met from the middle of the link that is held**, in however many parts it is told of: 18.75 mm up a strap of 30 cm with 8 links.
- **What is not within reach of a knot is solved as if there were none**, by itself and first, and each group of what hangs together by itself too. Within reach is 4 mm on the way of one part of a step, or to have borne on each other of late.
  So a ball on a strap that only hangs near another goes to the same bit as if that were not there. What does hang together with a knot is settled to 0.3 m/s and not to 1 m/s, as the ears shake on the heads else.
- **Two that bear on each other are moved by a step of the world alone.** Water and thick matter shift what they push after the step as well, and pressed one through the other by
  a hair each time. So one that bears on its like, or would be shifted into it, is only made faster, and the next step moves it. One that is merely near is shifted as ever.
- **A step is cut finer only for those that come fast and meet nothing but each other** (`solve/alone.rs`). At 24 steps a second a part of a step takes 10 ms, so at 2 m/s two things come 20 mm nearer in it, with links of 37 mm. What is found on a straight
  way is not true for so far, and no more rounds make it so: 30 times as many mended 11 of 48 crossings, half the part 30 of them. So each 3 mm that they come nearer is a part of its own, up to eight. To leave a part whole up to 5 mm and cut it finer only then gave two long ears a jolt. To cut the step for the whole world was tried first, and a ball far off went another way.
  What also lies on something else, or is sewn to it, goes in whole parts as before.

## What it costs

The long toys, played for 8 s, against the same with ears that do not meet. The steps in which the middle of one ear is through another went from 293 of 769 to none in the film and from 184 of 481 to none live.
What is drawn overlaps by up to 0.53 mm in 146 steps of the film, and by up to 0.41 mm in 41 of the live one. The jerk of the ears went from 281 to 165 m/s³ in the film, and from 64 to 79 live.
It changes by half with the least change of anything, so less than that says nothing. The film took as long as without the ears meeting before steps were left uncut for the rest of the world; that made it 11 % dearer, and the live one 1 %. To tell of them as they bend within a step made it 4 % dearer again, and the live one 3 %.

## What it does not do

- Two that a pose leads so far into each other that neither can give that much go through each other. Else the solver would never end. That is mostly where one lies over the held end of the other.
  Counted over every pair of eleven kinds, at 0.1 to 3.0 rad, slow, at 2 m/s and turned, where a rough count leaves at least 5 mm of room: of 11,937 crossings at each rate 15 get through at 24 steps a second, 12 at 60, 20 at 96 and 27 at 144.
  Of these 74, 27 are led at 2 m/s over a held end within a few centimetres of it, at 1.6 and 1.7 rad, with the held ends 12 cm apart. The other 47 lie nearly along each other (0.1 rad). In 32 of those one lay over the other, slipped off it sideways and came to lie under it, and its pose then lifts it through.
  Before the two last points on leaning it was 92: 30 of those are mended, and 12 others get through that did not. Before what leans was fixed in its turn it was 131, and before the strips were told of as they bend, cut finer and turned back first it was 290.
  Lines instead of strips let 635 of 1,866 such crossings through at 24 steps a second, but hold 37 of these 74. No one cause was found for what is left, and the owner has taken it as a limit that is written down (q7331).
- One that is led more than 16 cm in one step may get through: at 24 steps a second that is 4 m/s.
- One that is hit hard by what is heavy, such as a ball of 30 g at 2 to 10 m/s with another strap 6 to 20 mm behind it, may be knocked through that: in 76 of 1,296 such hits, most of them at 24 steps a second.
- One that is hit by a lump of water, snow, mud or dough of several times its weight may be as well: at 4 m/s often, at 1 m/s mostly at 24 steps a second.
- Two that lean on each other may stir by some tenths of a millimetre a second and no more: a thing of one link, and a stem on the flat of another.
- Two `rough` ones still do not meet, and nothing meets itself. A `rough` one of a single link is met by nothing along its lower half, as that is half a link.

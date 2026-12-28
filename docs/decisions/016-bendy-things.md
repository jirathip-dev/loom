# 016: bendy things

Status: made with #299, 2026-12-29. It adds no crate, no dependency and no arrow, and changes no crate rule. `glam`'s `f64` feature is named in
`loom-physics`, which this needs.

An ear, a tail, a stem or a blade of grass bends far and hardly stretches. The lattice of cubes of a stuffed thing (014) would need cubes as
small as it is thick: thousands for one blade.

## The choice

A bendy thing is a `Soft` too, so contacts, seams, poses, sleep and `Press` are the ones that stuffed things have. Inside, it is a row of
places, each with a turn of its own, and each tied to the next.

| Considered | For | Against |
|---|---|---|
| hard capsules with a `Hold::Ball` between them | nothing new to write | a chain of joints solved one after another sags and shakes when it is stiff, and its stiffness depends on how many there are |
| points on a line with springs between | short to write | it has no width: a leaf would bend as easily along its width as through it, and could not twist |
| a row of places in the fixed matrix of 014, as that note expected | one matrix, made once | that matrix is right for small bends of a stiff thing. A blade that lies flat in the wind has turned by a right angle, and the push that bends it with it |
| **a row of places with turns, solved whole at each part of a step** | right at any stiffness and any bend; a row costs only as much as it is long | the matrix is made again in each part of a step |

So the solver's side of a soft thing is now a trait, `Body`, with two kinds behind it: `Stuffed`, as it was, and `Bent`.

## The method

- **Its stiffness is that of a beam** of its width, thickness and `firmness`, cut as an ellipse. So it hangs, leans and swings as far and as fast as a
  real one, and how finely it is cut hardly changes that from 4 links on. Its weight is in its places alone, so with fewer it swings slower, by a tenth with 2.
  The volume is kept, so it twists with a third of the stiffness it stretches with.
- **Each part of a step looks ahead**: it finds the speeds at which what bends it, where it then is, agrees with where it goes. A row in which each is
  tied only to the next is solved in one pass there and one back. If a place turns by more than 0.01 rad for it, it is looked at once more.
- **It is worked out in `f64`.** A blade is 500 times longer than thick, and resists a pull some hundred thousand times more than a bend.
- **What rounding leaves uneven is evened out** at each link of the pass. Else it grows from link to link until nothing is right.
- **The places are laid out again from how they have turned** after each move. Each turns about its own middle and goes straight on, which would
  pull the ties apart by as much as a turning arm falls short of a straight one. Ties that stiff would throw what is heavy about.
- **Too fast is slowed as a whole**: were each place slowed by itself, they would be pulled apart. What moves the whole is slowed only if that alone
  is too fast. That is done after the last push of each part as well, so nothing leaves a step too fast.
- **Damping takes from the wobble only**, not from how the whole goes and turns, so what is thrown flies on as it was.
- **It is met by lines, not balls**: capsules from place to place, side by side where it is broad. Few links leave no holes, and one lies across
  another wherever they cross. A line knows on which side of another it was, and tells those next to it, since what is a hair thin is
  soon past the middle of what it meets and where they cross moves along.
- **Where it is broad it has no holes between its lines.** For each thing that comes, one more line is laid just where that thing first gets to it, found by
  going no further at a time than the gap allows. The corners of what is flat or tumbles are held off the sheet between the edges as well. More lines
  once and for all would cost everyone, and something smaller would still go through.
- **What is narrower than the sheet comes to it straight.** A line within it that would push such a thing aside, towards the next line, counts only if
  nothing pushes it straight out. And what is only near on one of the two ways of a pose counts for nothing if the other leads past it.
- **Its outside is told of where its size changes, not only where it bends.** A leaf whose broadest cut lies between two links would else be met as if it were
  narrow all along. So each slice without which its outside would be more than half a millimetre off, or a tenth of its greatest width if that is less, is a
  cut of its own, that goes along with the places to either side as a mesh bound there does. What counts is the outside as it is met: how thick it is, how far its
  edges are out and which way, and where its middle is. Where it is broad one way and then the other it is round in between, and that is a cut too, also if no slice tells of it.
  It costs more to meet, and nothing to solve.
- **How broad it is counts cut by cut**, not for the whole of it: one broad cut is enough for it to have edges, and the cut that needs the most lines beside each other says
  how many it has. Else a thick base would make the thin strip that it ends in a line without a width.
- **From one cut to the next it grows evenly.** Each line that it is met by is a ball that goes along and grows on its way, not a capsule. Capsules would have to be as thick
  as their thicker end, so a taper would be met far beside its thin one, the more so the fewer the links; many short ones would be steps, each with a push of its own. Such a line cut in two is the
  same shape as before, so links change nothing. The nearest place of two shapes is found by halving, as how far off the balls are bends one way only. What is as thick all along is met by the same sums as ever.
- **Its rails lie along the longer side of its cut**, whichever of `wide` and `thick` that is. The ground and what lies on it meet its two edges as well, also
  where few links leave it one rail in the middle.
- **Another bendy thing looks for the sheet, not for its rails**: for the one that it comes to first on its way, and for those under its two tips. A thin rod
  between two rails is near neither. One line under each tip keeps a long one level; more on each link between would only make the pushes slower to settle.
  Two bendy things are solved until nothing changes by more than a millimetre a second, as a push at one end of a long one tips the other.
- **What rolls on it is pushed where it touches**, and that place does not turn along with it, as between hard pieces. Else a ball would roll through by its own spin.
- **Close to where it is held it is as good as held.** By a push there the rest would fly off as from a lever. What does not give way does
  not push it there at all, as it may stand in that very thing. Nor does anything, hard or soft, where a `rough` one is held: a post would stand there.
  One that is led and held by nothing is held by its first place, and that counts the same here.
- **The air pushes on its broad side and its edge** by the square of how fast it goes past, and slows it in the same way. Air that
  nobody told of lies still, and does just what a `blow` of none does: it wakes nothing that slept in still air either.
- **The more it is damped, the slower it must be to lie still**: it has further to go at the same speed, and would stop on its way back.
- **In a pose, its ties take the form of the pose.** The pose is asked for the middle of each place itself, and for how it is turned by points around it;
  from its corners alone, a curved pose would come out beside where it is. A held place goes just where the pose has it, and the rest is pulled along by the ties alone,
  so it lags as its weight and stiffness say. Where it may lag no further it is stopped: what its shift and its turn together do to the furthest
  corner of what goes by a place counts, so the edge of a broad one lags no further than its middle may. That limit is kept before anything is pushed as
  well as after, so nothing is pushed by a way that is not gone.
- **What it meets in a pose is looked for as far as the pose goes**, not only as far as its own speed takes it, as it has none when the pose sets off.
  Both ways are looked along, that of the pose and that of the pose with its lag, since a pose may turn off its way; what is held only goes the first.
- **A pose that turns goes round, in parts, if anything is beside it.** Its tip and its edges go round while the way ahead is looked for straight on, and
  would cut the corner past what is there. So the whole step is made in as many parts as keep its middle and its edges within half a millimetre of straight, up to 64, each to
  where the pose is by then, with the same forces and wind. What a joint bears is added up over all parts and held against its strength at the end, as in a step made in one.
  What is beside it is looked for with the search that finds what meets, so what never meets it is no reason, and many that turn at once cost as
  many times one. One detour for the edges alone would need pushes that turn along within a step. With nothing beside it, nothing changes.
- **Between two poses each place goes as a solid thing does that turns and goes on evenly.** Only the two ends are known. So what turns about any one point, its root or a
  neck it sits on, keeps its length and goes round that point, however far off it is, and what only moves goes straight. Were each place taken straight on, a thing
  that turns about its root would shrink on the way, by three tenths at a right angle, and its tip would pass inside what it should strike.
- **The first pose sets off from where the thing is**, if none of its outside goes further than `gives` for it. The points that the solver
  keeps for each place do not count, as they may stand far out from a thin thing. Else what is held would be there at once, past all on its way.
- **A turn of exactly half a circle** has two sides that are as short. The places next to each other go the same way round.

## The smaller setting

`Soft::rough`, with few links. Two rough ones do not meet, so a thousand blades look for no pairs among themselves, not
even if all stand in one place. One that nothing touches is
solved once a step. It ends where the fine one does, as the look ahead is right for a step of any length; only its swing dies down sooner.

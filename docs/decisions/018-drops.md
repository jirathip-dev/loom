# 018: drops

Status: made with #295, 2026-12-29. It adds no crate, no dependency and no arrow, and changes no crate rule.

`loom-render` draws flat water and rain that passes. Nothing landed, ran down a thing or dripped from it.

## The choice

`Drops` is a value that the caller keeps beside its `World`, as a `Car` is. It looks at the world and changes nothing in it, so a world without drops is as it was.

| Considered | For | Against |
|---|---|---|
| each drop a small `Piece` | nothing new | thousands of pieces a second, none of which bursts, joins another or hangs |
| particles that push each other, as water in a tank is made | also makes a body of water | a drop is then dozens of particles, and what holds it to a surface has to be tuned for each size and step |
| a film of water on the triangles of each thing | runs and gathers well | needs a mesh of everything, and knows nothing of what falls |
| **one ball or bead a drop, with the few forces that count at that size** | costs next to nothing, any size and any liquid from four numbers | it has no shape of its own: a stream is a row of beads, and a pool is not to be had |

## The method

- **Steps of one length**, 1/240 s for a film and 1/60 s if `rough`, whatever the caller's tick is. So a film at 24 frames and a game at 60 ticks reach the same bits. What a tick is longer or shorter than whole steps is carried on, so no time is lost.
  A tick of 1/60 s is no number that a computer has, and a sum of the nearest one drifts. So a tick, a rate and `falls` are each taken as the simplest fraction they can stand for, and summed in twice the digits. A step is whole only when all of its time has come, to a billionth of it, so nothing in it comes early.
- **What is kept is what is there at the caller's time.** If a tick ends within a step, that step is broken off there, and how all was when it began is kept beside it. The next tick makes it again from there, up to where it was broken off. If that comes out as it was shown, the whole step is made from its beginning, so its bits do not hang on the ticks.
  If not, since a thing is gone or was `put` in the way, the wind turned, the rain stopped or the limit is lower, it goes on from what was shown, with the rest of the step. So nothing that is still to come has to be taken back: no fall, run, burst, raindrop or drop that gave way. The first way kept a step that was ahead and took back each kind of thing by itself, and some were always forgotten.
- **What happens in a step happens in order of time**: what lands, bursts, comes with the rain, gives way, and is gone since it dried or fell for too long. That makes room from then on. So a step that is broken off is just the first part of the whole one. Whether something comes before it is broken off is asked in one way everywhere, with the same short numbers, or a landing just there would be told twice or never. What lands runs on for the rest of the step, what lets go falls on, and what bursts flies.
- **A way is held against the shapes themselves**, not against points or a mesh. A drop gains speed as it goes, so its way is a bow, and it may turn back within a step. A convex shape is nowhere nearer than the plane that touches it at its nearest place, so the drop goes on to where its bow meets that plane, and again from there. That comes to where they first touch and never passes it, however fast it is. What is shown of a fall is the same bow. A drop that runs is held against them as well, by the middle of its height, and goes on along what stops it.
- **The ground is asked at three points of the ball**: ahead, straight under, and against the way out of the ground. The last is where a ball touches a slope, and the first where it touches a cliff. None is outside the ball, so it never lands too soon. How far under the middle a slope may be when the ball touches it goes by how steep that is, which the ring below tells. The ground is asked where the drop would meet it if it went on as it slopes, at each place where it ends or breaks off, and at the least every 2 cm along it, or 2 mm close to it. Where it ends or breaks off, its slope is taken from the side that is there or goes on.
- **Ground that breaks off beside a drop is asked for on a ring of eight places round it**, 1.85 times as wide as the ball. A right corner that the ball reaches, or a post as wide as the ball, is over an eighth of that ring, however it is turned. Where a place is higher by more than a millimetre, the nearest place of the edge is found: straight across from the drop if the edge goes on to both sides, and else by narrowing down the way to it, as at a corner.
  The ball is then held against a straight edge through that place. What has no notch lies all behind it, so the ball goes on to where it would touch it, asks again from there, and never passes the true one. For a drop that also goes sideways, one ring is put round the whole way, and the way is halved where the ground breaks off within it. Four single places were asked before, and a corner beside them was missed.
- **The face of a cliff** is no height, so what lies on one is held against the ground just before and just behind it. Before it there may be no ground at all. It sticks there or runs down as on a board. A drop that runs over the upper edge falls past the face.
- **Where things overlap**, the outside of one may be within another. What finds no place by going out of one after the other goes the shortest way that leaves all of them, straight along a side of one or of the world.
- **What bursts goes by how hard it lands**: the measure of Weber and Reynolds that is known from drops on dry walls (57.7, squared 3329). The share thrown off grows with it up to four tenths. So a tear stays whole and what is thick bursts later, with no number of their own.
- **No chance is in it.** Where rain falls and which way a burst goes comes from the count of the drop, by multiples of the golden ratio and its two kin, which spread evenly however many are asked for. The crate may use no randomness, and a caller has no stream to hand over.
- **A drop that has landed lies as half a ball**, or flat if it is larger than its tension holds up. It runs if its weight along the surface is more than what sticks along its width, as fast as its thickness lets it. It hangs while its weight is less than what holds round its foot, which for
  water is up to a radius of 2.3 mm, as from a real leaf or tap.
- **It turns round an edge if it is slow and flies off if it is fast**, by the same force that holds it when it hangs. Nothing tells an edge from a bend.
- **Two that touch are one**, until that would be wider than its tension holds together. From there on they push each other aside. They touch only if water gets from one to the other by the middle of their height, straight or round the edge between them: not through a wall, however thin. Two that only a wall or too much water keeps apart are asked again 60 times a second, though they lie still, and all are when the liquid changes. So a flat top fills up and then runs over its edges, though no drop there feels a slope. A push of less than a hundredth of its width in 1/60 s does not move a drop, or a full groove would tremble for ever.
- **A drop that slows goes as far as its speed takes it**: the way is the sum of its speed as that changes evenly, down to where it stands. So what is shown of it between steps never goes back.
- **Its speed is no more than the way it went.** In a groove between two boards it would else fall towards one and then the other, and gain speed without moving.
- **What it lies on is asked for again 60 times a second**, by the drops' own clock and not by the caller's ticks, with the way out of it, and at once if any piece that stands still has changed. A thing that is taken away, `put` elsewhere or sets off needs to tell nobody.
- **A drop that lies dries**, a small one first, as each loses as much of its radius. In steady rain there would else be more of them for ever.
- **At the limit the one that has lain longest gives way**, when there is a new one and not before, be it rain or what bursts. Were new ones refused instead, the rain would stop once the ground is full. One that has begun to run or has let go by then lies no more, though it did when the step began, and does not give way.
- **What falls, falls until it lands.** Where nothing is under it, only the caller knows that, and sets `falls`. A time of our own would take water from a long fall.
- **Where a drop is, is kept in two parts.** Far out in the world a thick drop creeps by less than the last bit of its place.

## Room for what follows

What gives, what is thin and what moves came with #323 (019). A `Landing` names what was hit as a `Thing`, which may be a soft one, and is marked so that more can be told of it without breaking a caller. How it wets things came with #300 (020). A body of water is #301.

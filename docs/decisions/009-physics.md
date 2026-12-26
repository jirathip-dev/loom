# 009: physics

Status: accepted, 2026-12-26 (#214). It amends decision 001 for physics only.

Decision 001 says no engine feature is built before a game needs it. The owner has asked for physics ahead of that, in
three levels: a walking body, simple objects, and full physics with joints. The rule stands for everything else.

## The choice

`loom-physics` is written here. It is a crate of its own because a game must be able to leave it out, and because it
shares nothing with `loom-core` but the determinism rules.

| Considered | For | Against |
|---|---|---|
| `rapier3d` | years of use, more shapes, joints and speed than this will have | about 60,000 lines with `parry` and `nalgebra`, a second maths library beside `glam`, and its own ideas of saving a world |
| a module of `loom-core` | no new crate | every game would build it, and `loom-core` is already the largest simulation crate |
| **a crate written here** | on `glam` and `serde` alone, small enough to read, saves and hashes like any state | stacks, ropes and vehicles have to be made to hold here, with no one else's testing behind them |

The owner chose the third over Rapier, knowing the last column. If stacks or ropes do not hold up in a game, Rapier
comes back as the choice, and the crate's surface (`World`, `Piece`, `Shape`) is small enough to put it behind.

## The method

Each step finds contacts once, then solves them in sub-steps: soft contacts push pieces apart, and a second pass without
that push takes away the speed it gave. It is the method of Box2D 3 in three dimensions, chosen since it holds stacks and
joints with one pass a sub-step and needs no tuning by the caller.

A sub-step starts from the push the last one ended with. When `dt` changes that push is for the wrong length, and scaled up
from a very short step it is mostly noise, which threw stacks down. So each contact and joint also remembers the force it
bore of late, smoothed over 20 ms, and a sub-step of another length starts from that. The stiffness, which depends on the
length too, falls at once and rises over two seconds, since one that jumps up and down pumps a stack. With a constant `dt`
neither does anything.

Contacts are found once a step, but the mass a push has to move is worked out again each time the pieces have turned. A
thin stick is hundreds of times harder to turn across than along, so with the mass of the step's start each push on one that
turns overshoots, and the next one more. A limit on speed alone hides that and does not stop it. The points that meet turn
with their pieces for the same reason, and each lies on its own piece: one midway across a wide gap would swing through
the air as the piece turns, and tell of a gap that is not there.

A bounce by speed alone is not safe for a piece that turns as it is struck, or that is struck at many corners: giving each
point back the speed it came with can add up to many times the energy. So each contact counts the energy it takes, and a
bounce of `e` gives back at most `e²` of it, which for a ball is the same thing.

A joint's limit pushes along the very way its angle grows. Where the two differ, as for the twist of a limb that leans, it
feeds the limb instead of stopping it. Near half a turn of lean a twist means nothing, so its limit widens there
until it is gone, and that widening is part of the way it pushes.

## Which way it depends

`loom-physics` names no other loom crate and none names it. A game hands it the ground as a height function, so it
needs no terrain, and draws a piece with `Piece::matrix`, so it needs no renderer.

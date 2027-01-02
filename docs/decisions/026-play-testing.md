# 026: a kit to play-test a game

Status: accepted by the owner, 2027-01-01 (#368). It adds the crate `loom-play` and rule R12, and no package from outside.

An agent builds better games when it can play what it made and look at it. Each game on loom had written its own way to run without a
window, replay a log and take a picture, and a new game started with none of it.

## The choice

| Considered | For | Against |
|---|---|---|
| a script each game copies | no crate | it is what there was: each copy went its own way |
| a part of `loom-core` | nothing new to name | every game would build it |
| **a crate for tests and tools, `loom-play`** | one trait to write, and the same commands for every game | one more public API |

## What follows

- **A command line with files**: a log in, one JSON report and pictures out, and an exit code. Any agent and any CI can use that.
- **The log is `InputLog`'s own text**, for what an agent writes and for what the kit finds, so there is one form to learn.
- **No loom crate depends on it** (R12), not even in its tests. A game's playable build does not name it.
- **It touches no file.** R10 stays as it is: the binary of the game, a few lines, hands in how to read and write.
- **It writes its own PNG**, unpacked. A picture of 960x540 is 1.5 MB, and no package is needed.
- **A game is a plain value** that can be kept running between two calls, for the live connection to come (#371).

Left out: that connection, a player driven by a language model, real key presses and mouse moves, and judging whether a game is fun.
People do that last one.

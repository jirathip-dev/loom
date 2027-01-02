# loom-play

Lets an agent or a CI start a game, play it without a window, take pictures of it and get its faults reported. It is for
tests and tools: a game's playable build does not name it (`../../decisions/026-play-testing.md`).

May use: `loom-core` and `loom-render`. No loom crate may depend on it (R12, `../crate-rules.md`). Never: files. The game's own
small binary hands in the disk (R10).

## From nothing to a first report

**1. Say what the game is.** In a crate for the game's tools, put `Game` on a value that holds the running game:

| Piece | In `Game` | What it is |
|---|---|---|
| Start | `start(setup, save)` | a new game from its setup, or the one in the bytes of a save |
| Do | `take(command)`, `tick()` | takes a command, then runs one tick, which moves the tick on by one |
| Offer | `offer()` | the commands that make sense now |
| Tell | `tell()` | where things stand, in a few plain sentences |
| Judge | `judge()` | what is wrong right now, a sentence each: stuck, out of the world, a goal that cannot be reached |
| Show | `show(gpu, props)` | the scene at this moment; may be left out, with `type Props = ()` |
| | `state()`, `SIM` | the tick and hash, `Ok(registry.capture(&world)?.hash()?)` with `loom-core`, and the version of the rules |

`examples/grid/game.rs` and `examples/walk/game.rs` are whole ones to copy from: two rooms on a grid, and a walking body in a yard.

**2. Give it a binary.** This is all of it, with `examples/grid/disk.rs` copied beside it:

```rust
mod disk;

fn main() -> std::process::ExitCode {
    loom_play::main::<MyGame>(&loom_play::Disk {
        read: |path| std::fs::read(path),
        real: |path| std::fs::canonicalize(path),
        folder: |path| std::fs::create_dir_all(path),
        write: disk::write,
    })
}
```

**3. Write a log**: the setup on the first line, then a command a line, in the order of `(tick, seq)`. The first line alone is a
log too. This is one of the grid, in which the planted fault is switched on:

```json
{"format":1,"sim":1,"setup":{"worn":true}}
{"tick":0,"seq":0,"cmd":{"go":"south"}}
{"tick":1,"seq":0,"cmd":{"go":"south"}}
```

**4. Ask.** With that in `start.jsonl`:

```console
$ cargo run -p loom-play --example grid -- play start.jsonl                  # where things stand, and what can be done now
$ cargo run -p loom-play --example grid -- wander start.jsonl                # 100 seeds of 1,000 ticks look for a fault
$ cargo run -p loom-play --example grid -- look start.jsonl --at 0,2         # target/play/tick-0.png and tick-2.png
```

To play, read `stands` in the report of `play`, add a command from `offered` to the log, and ask again.

## The commands

| Command | What it does | It held if |
|---|---|---|
| `play <log>` | runs the log, for `--ticks N` or to its last command; tells how things stand at the end and at each of `--at` | nothing was judged wrong |
| `replay <log> --ticks N --hash HASH` | runs it again and compares the hash at the end | the hash is that one and nothing was judged wrong |
| `wander <log>` | goes on from the log with commands picked from what is offered, once for each of `--seeds` from `--first` on | no seed met a fault |
| `look <log> --at T,T` | `play` with a picture at each of these ticks, `--size` 960x540 | nothing was judged wrong |

Each takes `--save FILE`, to start from a save, and `--out FOLDER`. A log for a save names ticks from the save's own on. Without
words the tool prints how it is used.

- **Out comes one report**, printed and kept as `report.json` in the folder, `target/play` if none is named, with the pictures
  and logs it names beside it. **The exit code** is 0 if it held, 1 if not, and 2 with an `error` in the report if it could not be run
  or its files could not be kept.
- **A run never writes over a file it reads.** If its log or save is one of the files it may write in that folder, it is refused
  with code 2 before it writes anything, the report too. Name another folder with `--out`, or the log something else. What an
  earlier run left there is written over. Only the run itself shows that there are more than eight faults: if one of their logs
  would be written over what it reads, the report says so and no log or save is written.
- **A file is written anew and then given its name**, by `disk::write`. So a log or save with a second name in that folder, a hard
  link, keeps what is in it, and a run that is cut off leaves no half of a file under a name that it gives.
- **The same words, log and game give the same report**, byte for byte. How long it took is in `times.json` and nowhere else.
- **Ticks.** A fault or a picture at tick 5 is the state after five ticks; the command of tick 5 comes next. A `play` goes on
  after a fault, and a fault is told once, with the first tick it was so. `taken` counts the commands the
  game was handed, the one it stopped at too, and `left` those it was not.
- **A fault of `wander`** has the first seed that met it, how many did, and the shortest log that shows it, `fault-1.jsonl`. `again`
  has the words that show it again; run them in that folder. A save it started from is copied there as `start.save`, so the folder
  has all it takes. Once it is mended, `play` the same log to see that it is gone.
- **The shortest log** is the one from which no command, no two commands and no tick of waiting before a command can be left out. That
  is not always the shortest there is. `least` is false if 4,000 tries were not enough, or if a log of over 30 commands is left,
  whose pairs are not tried.
- **A panic in the game is a fault** like any other, with its place in the source, if the build unwinds. There is no hash then,
  so its `replay` has `--hash stopped`.
- **`repeats` is false** if the same log did not show the fault again. Then the game does not keep to its log: see
  `../determinism.md`.
- `wander` ends a seed at its first fault and begins no new one after eight different faults.

## What a game has to keep to

- **The same fault is the same sentence.** `wander` tells faults apart by it. Put numbers that change into `tell`: "The walker is
  out of the yard", not where it is.
- **`take` refuses what makes no sense now** by changing nothing. A log can hold any command, and a shortened one leaves out
  what came before.
- **`offer`** has an order that depends on the state alone. An empty one lets time pass. For commands that go on until the next
  one, such as walking, call `wander` with `--pause 30`: it then lets 0 to 30 ticks pass after each.
- **`judge` runs after every tick**, so keep it cheap. It may remember, such as how long nobody moved, in the value itself.
- **`show` changes nothing.** What it uploads stays in `Props`, so that it does so once. Each picture is drawn as the first after a cut, until its edges and
  light have settled, and does not hang on the ones before it.

## From Rust

`play`, `replay`, `wander` and `look` are functions as well, for a game's own tests: each takes a `Log` and gives what the report
holds, and `held()` says whether it held. A log is refused as the tool refuses it: for another
`SIM` or format, or if its commands are out of order. `look` also takes the GPU and the game's `Props`: a test that looks more than once on one GPU
hands in the same `Props` each time, as a mesh or texture that was uploaded anew would stay on the GPU.
`text` writes a log that `InputLog::parse` reads, every float to its last bit. `answer` is the whole tool as a
function of its words. A `Game` is a plain value with no borrowed part that the kit needs, so a caller can keep one
running between two calls.

## Laws under test

`tests/play/laws.rs`: a log gives the same report each time, also once it was written down; a replay holds to its own hash and to no
other; the same seeds find the same faults, and each shortened log shows its own. `src/shorten/tests.rs`: nothing can be left
out of a shortened log. `tests/play/faults.rs`: the planted fault of both examples is found and shown again, and without it
nothing is found.

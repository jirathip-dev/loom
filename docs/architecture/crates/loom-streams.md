# loom-streams

The run's `Seed` and the random numbers drawn from it. `Streams` keeps one PCG `Stream` a `StreamName`, made from
the seed and the name's XXH3 hash on first use, so a new stream never moves another's numbers. A saved stream goes on
where it stopped. `loom-core` re-exports every item, so a game that uses `loom-core` never names this crate.

It is a crate of its own so that `loom-procgen` and `loom-audio`, which need nothing else of `loom-core`, are checked
beside it and not after it. It depends on no other loom crate (R4, `../crate-rules.md`): anything added here is waited
for by all three, so only what each of them needs belongs in it.

May use: `rand_pcg`, `xxhash-rust`, `serde`, `serde_json`, and `bevy_ecs`, since `Streams` is a resource of the world.
Never: another generator (D1, `../determinism.md`), threads, a clock, files.

## Laws under test

Kani proves that `unit` is always a finite number in [0, 1), that `below(0)` is 0 and that `chance` keeps to its
probability's bounds (`src/kani_proofs.rs`); the first is the law `law-stream-unit`. `tests/streams.rs` holds the draws
to the bits they come from, their spread, and, over cases `proptest` makes up, each stream to the same stream drawn alone
and a stream saved between any draws to one never saved. `src/streams.rs` and `src/lib.rs` are under
`[rust.mutants]`, as `loom-core`'s files are.

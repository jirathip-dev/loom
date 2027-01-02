# Determinism

The promise: on one platform and one binary, the same setup and the same input log give the same
`StateHash` at every tick, whether the run goes straight through, is replayed from its log, or is saved and
resumed. loom holds the parts; a game built on it checks the whole promise with its own runs, since loom has
no simulation of its own: no world loop, and no primitive that runs unless the caller steps it. Identical
results across platforms are not promised. D11 takes away one cause of a difference, the processor's own code in
`glam`, so that physics that is right on one is right on the other (#364).

"Simulation code" below is `loom-core`, `loom-streams`, `loom-physics`, `loom-procgen`, and the caller's own simulation crate.

## The rules and their enforcers

| # | Rule | Enforcer |
|---|---|---|
| D1 | All randomness comes from `Streams`: no ambient generator and no `RandomState` | sim-lints (`disallowed_types`: `std::hash::RandomState`), fixture `ambient-rng`; `loom-streams` depends on no generator but `rand_pcg`, and `loom-core` on none (`.gatekeeper/deps.toml`, gatekeeper's `core/deps`) |
| D2 | The world keeps entities in `SimId` order and hands them out in no other | types: every search of `World` walks a list of ids that is kept sorted, no other call gives out more than one entity, and no other crate can write a search (`xtask/tests/xtask/world_seal.rs`). Test `prop_a_world_agrees_with_its_model_after_every_call` (`crates/loom-core/tests/core/world_laws.rs`) holds each kind of search to a model in order of id, after every call of random histories |
| D3 | No `HashMap`, `HashSet` or other unordered collection | sim-lints (`disallowed_types`), fixtures `hash-map`, `hash-set` |
| D4 | Transcendental maths goes through `libm`; `glam` is built on `libm` | sim-lints (`disallowed_methods`: `sin`, `cos`, `tan`, `exp`, `ln`, `powf`, `atan2` and the rest of that family, for `f32` and `f64`), fixture `std-trig`; R6 for `glam` |
| D5 | One schedule, one thread, one total order: the order the caller lists | types: a `Runner` is a list of functions that each take the whole world, called one after another. Test `a_step_runs_each_system_once_in_order_then_advances_the_tick` (`crates/loom-core/tests/core/schedule.rs`); sim-lints (`std::thread::spawn`, `scope`, `Builder`), fixture `thread-spawn` |
| D6 | No wall clock, environment or file reads | sim-lints (`Instant`, `SystemTime`, `std::env`, `std::fs`), fixtures `wall-clock`, `env-read`, `fs-read`; R10's `std::fs` ban |
| D7 | An entity has one name, its `SimId`; there is no other handle | types: every call of `World` takes and gives a `SimId` and nothing else for an entity; R6 keeps `bevy_ecs`, whose `Entity` was the other handle, out of the build. Test `an_entity_is_its_id_and_an_id_is_given_once` (`crates/loom-core/tests/core/world.rs`): `spawn` refuses an id that is taken |
| D8 | Every component and resource in the world is in the state registry, so it is saved and hashed | `Registry::unregistered(&world)` counts the parts that are neither registered nor loom's own; the caller asserts it is 0 after its runs. Test `bug_163_every_part_present_and_not_registered_is_counted_once` (`crates/loom-core/tests/core/registry_laws.rs`) checks the count for every mix of present and registered parts, and `a_part_that_no_entity_has_any_more_is_still_counted`, beside it, that a part which came and went is counted too, and `a_type_that_is_part_and_shared_value_is_known_only_where_it_is_registered` that a type held as both is counted for each |
| D9 | State holds finite floats only | the save path: `serde_json` writes a non-finite float as `null`, which `Registry::restore` cannot read back into a float, so a saved and resumed run fails loudly. Test `a_float_that_is_not_finite_fails_to_load_instead_of_changing_the_run` (`crates/loom-core/tests/core/registry_laws.rs`) |
| D10 | A float in a save or a log is read back to its last bit | `loom-core` turns on `float_roundtrip` of `serde_json` in its own dependency, so every build with `loom-core` has it. The graph test (`crate-rules.md`) refuses a `loom-core` that has it only in its tests, behind a feature or on one system; fixtures `core-reads-floats-fast`, `core-reads-floats-exactly-in-tests`, `core-may-read-floats-exactly`, `core-reads-floats-exactly-on-one-system`. Test `prop_a_float_in_a_save_or_a_log_is_read_to_its_last_bit` (`crates/loom-core/tests/core/exact_laws.rs`) |
| D11 | loom's own simulation crates do the same sums on ARM and on x86_64: they call nothing of `glam` that it does by other steps on each | the gate `alike` (`ci/alike/run`) reads rustc's MIR, which names every call, and refuses a call on `Quat`, `Vec4` or `Mat4` that is not in its list, fixture `ci/alike/fixture.rs`. `crates/loom-physics/src/turn.rs` has the same sums in plain arithmetic. Tests `bug_364_a_turn_is_the_same_to_its_last_bit_on_every_processor` and `bug_364_what_glam_does_alike_is_the_same_to_its_last_bit_on_every_processor`, in that file, hold the bits of both |

## What a caller may rely on when it reads a save

`InputLog::parse` reads a log. A `State` and a `SaveHeader` have no reader of their own: the caller reads them with its own
`serde_json`. Cargo builds one `serde_json` 1 for a program and joins the features that its crates ask for, so the
caller's is exact as well (D10) and its manifest need not say so. With that:

- Every finite `f32` and `f64` in a component, a resource, a setup or a command comes back with the same bits, -0.0 too.
- `State::hash` of the state read from a file, before any `restore`, is the hash of the state that was written. So a load
  can hold it against the `hash` in its `SaveHeader`.

It does not hold by itself in these cases:

- **A program without `loom-core`**, such as a viewer of saves, or a game that takes `loom-physics` alone: it names
  `serde_json = { version = "1", features = ["float_roundtrip"] }` itself. A build script is such a program too.
- **Another reader than `serde_json` 1.** It has to read floats exactly on its own.
- **An `f32` in a setup or a command whose type has `#[serde(tag)]`, `untagged` or `flatten`.** serde keeps it as an `f64`
  on the way. Of all finite `f32`, only 7.038531e-26 and its negative come back changed, by one bit. In a `State` they do not.

## sim-lints

A gate of this repo (`.gatekeeper/gates/sim-lints.toml`). `ci/sim-lints/run -p <package>...` runs clippy on
the packages named, with `ci/sim-lints/clippy.toml`: the simulation-only `disallowed_types` and
`disallowed_methods` lists, each entry with the rule it serves as its reason. Then it runs the same lints on
`ci/sim-lints/fixture/src/`, one file a banned use, and fails unless every line of every fixture is refused
and every list entry refuses at least one line. It fails if its list is missing.

A caller runs the same runner on its own simulation crate, from the folder cargo keeps loom in, so there is
one list and it lives here. A new banned call is a new list entry and a fixture line it refuses.

## alike

`glam` has its own code for each processor behind `Quat`, `Vec4` and `Mat4`. Most of it gives the same bits. What does not:
`Quat * Vec3`, and every `dot`, `length`, `normalize`, `lerp`, `slerp` and `from_rotation_arc` of a `Quat` or a `Vec4`, since
ARM adds the four products in another order, and turns a vector with steps joined in one. Three tests of `loom-physics` passed
on ARM and failed on x86_64 for the last bits of these alone (#364).

`glam`'s own `scalar-math` feature would do away with the difference, but Cargo turns a feature on for the whole program, and it
cost `loom-render` up to 31 % more instructions a frame (`ci/steady`, swaying-farm). So only the simulation crates do without.

## The parts in `loom-core`

`Streams` and `StreamName` live in `loom-streams`; `loom-core` re-exports them.

| Part | What it guarantees |
|---|---|
| `Streams`, `StreamName` | one PCG stream a name: the run's seed, and the name's XXH3 hash as the stream selector; adding a stream never moves another; a stream saves and resumes where it stopped |
| `World` | one shared value a type; entities named by `SimId` alone; every search in `SimId` order |
| `Runner` | every system once a step, in the listed order, on one thread; then `Tick` advances by one |
| `canonical` | the canonical bytes of any `Serialize` value: fixed-width little-endian numbers, floats by their bits, lengths before contents |
| `Registry`, `State`, `HashReport` | the world's state captured by name, entities in `SimId` order; restored into a new world; hashed per section and in total |
| `InputLog`, `Stamped`, `LogHeader`, `SaveHeader` | commands stamped `(tick, seq)`; a log out of order, a wrong `format` or a wrong `sim` version is `Refused`, also one made in code, by `InputLog::check`; a float is read to its last bit (D10) |
| `NavGrid`, `LayeredNav`, `Explored`, `step_crowd`, `TransportNetwork`, `DispatchQueue`, `ReservationLedger`, `Workstation` | plain values in the caller's state: ordered collections only, ties broken by id, no clock or randomness of their own; the same inputs and calls give the same bits |
| `cheapest_route`, `reach_within` | the same answer whatever order a node's steps come in, as long as the caller's steps and estimate are the same for the same node: ties go by cost, estimate and the node's own order |

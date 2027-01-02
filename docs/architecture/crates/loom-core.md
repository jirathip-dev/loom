# loom-core

The engine's deterministic core: the world with its ticks and ids, the canonical state hash, the state registry, the input
log and save header, and the single-threaded schedule runner. Beside them, five sets of neutral simulation primitives: a body that
walks, jumps and swims, a cost grid and its paths with the search behind them, local crowd steering, a transport graph with a
queue of haul orders, and inventories with reservations and a workstation. It knows no game and depends on no
other loom crate but `loom-streams` (R4), whose `Seed` and streams it re-exports. Its rules are in `../determinism.md`.

## Who owns what

loom-core holds pieces; the caller holds the simulation. None of the primitives runs on its own: no system,
no timer, no thread, no world loop. Each is a value the caller keeps in its own state (every one is
`Serialize`, so it saves and hashes through `Registry` like any resource) and calls from its own systems.

| The caller owns | What loom-core gives it |
|---|---|
| The loop: when a step runs and in what order (D5) | `Runner`, which calls the functions the caller lists, each on the whole `World` |
| The clock: how much time or work a step is worth | `step_crowd` takes `dt`; `Workstation::step` takes the work units granted |
| The rules: who claims what, when a trip starts, what happens on arrival or failure | `DispatchQueue`, `ReservationLedger`: claims and states, moved only by the caller's calls |
| The data: what a cell costs, which modes exist, what a resource is, what a recipe makes | `TileCost(u16)`, `LinkKind(u16)`, `ResourceId(u16)`, `SiteId(u32)`, `Recipe`: numbers and lists with no names |

A minimal caller is `crates/loom-core/tests/core/caller.rs`: a `Runner` of four caller systems that route,
steer, haul and produce, checked for unit conservation every tick and for the same hash straight through
and after a save and resume.

## The world: `world`

`World` keeps the simulation's shared values, one of each type, and its entities. An entity is a `SimId` with parts, at most
one of each type. Any type that is `Send + Sync + 'static` will do for either, with no trait to derive, but for `SimId` as a part. It is loom's own
(`../../decisions/025-own-world.md`): a sorted table a type, in safe Rust, with no outside package.

| To | Call |
|---|---|
| read or change a shared value that must be there | `resource::<T>()`, `resource_mut::<T>()`; without one they stop and name the type |
| ask for one that may be missing | `get_resource::<T>()`, `get_resource_mut::<T>()` |
| put one in, or in place of the old one | `insert_resource(value)` |
| use one beside the rest of the world | `resource_scope(\|world, value: &mut T\| ..)` |
| add an entity, or take it away with all its parts | `spawn(id, (a, b))`, `despawn(id)` |
| give it parts, or take one | `insert(id, (a, b))`, `remove::<T>(id)` |
| read, change or look for one part | `get::<T>(id)`, `get_mut::<T>(id)`, `has::<T>(id)` |
| search | `query::<D>()`, `query_filtered::<D, F>()`; `query_mut` and `query_filtered_mut` if `D` changes a part |

- **A search** gives `(SimId, what D asks for)`, always in `SimId` order. `D` is `&T`, `&mut T`, `Option` of either, or a tuple
  of up to 12 of these; `()` asks for the ids alone. `F` is `With<T>`, `Without<T>`, `Or<(With<A>, With<B>)>`, or a tuple
  that must all hold. It starts from the shortest table it needs, so a part that few entities have makes it short.
- **A search that changes parts** names each type once, or it stops and names the type. The world is lent to it until it
  ends, so what it finds to spawn or despawn is collected first.
- **Nothing is dropped unseen.** `spawn` gives `false` and changes nothing if the id is taken, `insert` if there is no such
  entity; the compiler warns when the answer is not looked at. The ids come from `NextId`.
- **`SimId` is no part.** Each search gives it as the first of its pair, and `spawn` and `insert` take it as their first argument. To name it
  as a part, in a search, a filter, a call, a tuple or `Registry::component`, stops at once and says so, also in an empty world.
- **While a value is lent out** by `resource_scope` the world is without it. It comes back when the work ends, and when the work
  panics. Work that leaves a second value of that type in the world stops with the type's name, and the lent one stays.
- **A search, a filter or a tuple of parts is one of those above.** `Fetch` and `Parts` can be named in a bound, but no other crate can
  implement them, so none can give out ids in another order or give a part to an id that is not there.
- **What is not registered is counted** by `Registry::unregistered`, parts and shared values apart: a type that is both has to be
  registered as both, and `derived` and loom's own types are known as shared values alone.
- **How it is kept.** A table is a list of ids that ascend and, beside it, a list of parts: the nth part is that of the nth id. The nth id is at least
  the first plus n, so a search for an id looks no further than its distance from the first. A type keeps its table when its last part goes, so that
  `Registry::unregistered` still counts it.
- **What it costs.** A part is found at once while no id below it is missing, and by halving otherwise. An entity that goes moves all that
  stand behind it in its tables: near nothing among 1,000 entities, about 6 µs each among 10,000.

## A walking body: `body`

`Body` is one upright character moved directly, by a player or a script. `step(wish, gait, around, dt)` takes a
`Wish` (a velocity over the ground and whether to jump), a `Gait` (its size, step height, jump, gravity and grip)
and what is `Around` it: the ground's height and the water's surface as functions of a place, and a list of
`Solid`s, each a post or a turned box from `low` to `high`. The caller picks the solids nearby and the tick length.

- It walks up a ledge no higher than `Gait::step`, and slides along a higher one, whatever way the edge runs. In the
  air it steps half as high. A jump begun just before a ledge goes on from the ledge.
- It follows the ground down by up to a step and falls beyond that. `Footing` says whether it stands, falls or swims.
- `Body::stood` keeps the height of the ground it last stood clear on. While the edge of a ledge still holds its feet it
  can walk back up to that height, and no higher than a step above it. Once it has come down, it needs a jump.
- Water deeper over the floor than `Gait::wade` carries it, whether it walked, fell or swam there, and it moves at the
  share `Gait::swim` of its wish.
- A solid's top is ground for as long as any of the body is over it, so it can stand on a crate or a wall, and it falls
  past one only when it is clear of its side. No push out of one solid takes it into another. A solid's underside stops
  a jump or a rise in water, and one it is already under never pushes it aside. It does not step up where its head
  has no room, nor is it lifted there when it rises beside a ledge; it can still move away from that ledge.
- A move is made in parts no longer than half its radius, so it passes through no solid, however thin. There are at
  most 64 parts in a step; a wish too fast for them falls short.
- The sloping edge of a wall is no floor for a body that only gets away from that wall: it neither lifts it nor keeps
  it there. So whoever lands beside a cliff, or stands at the foot of a wall, walks away the way they wish, and nobody
  gets up one that way. A solid's top still holds it.
- A place whose ground is not finite is a wall. When the ground under the body itself is not finite, it keeps its
  height. A wish or a tick that is not finite counts as none, and a broken solid is left out, so a body never holds a
  number that is not finite.
- Ground raised round its feet does not hold it: it can always leave towards lower ground, and never into another wall.
- A body on the ground whose edge is in a wall, such as one that landed where four levels meet crosswise, slips when its
  wish gets it less than a tenth of the way: to the lowest of the eight ways round it that lie within a right angle of
  the wish, and of equally low ones to the one nearest the wish. A slip goes only downhill, and never lifts it. The walls
  it is in may rise, on average round it, by less than the ground under it falls; it touches a new wall by no more than
  half its radius, and never a hole. So on level ground it gets no deeper into any wall. From wherever it comes to rest
  some way leads on, but from a place too narrow for it to stand clear of the walls, such as a hole one tile wide: that
  needs a jump.

It uses no trigonometry, so D4 holds as it is.

## Navigation: `nav`

`NavGrid` is a rectangle of `TileCost` cells; `TileCost::IMPASSABLE` (0) is a wall and any other value is
the price of a cardinal step onto the cell; a diagonal step costs 1.4 times it, rounded down, and every
step at least 1. No diagonal squeezes between two walls. `find_path` is 8-way A*; its estimate prices each step at the grid's
cheapest walkable cell, so the first route found is a cheapest one, and the open set is ordered by estimate total,
then estimate, then `CellPos`, so the same grid gives the same route. An unreachable goal, a wall or a cell off the grid is `None`.
`find_world_path` snaps blocked ends to the nearest walkable cell within three cells, string-pulls the
cells into straight legs, and keeps an end cell's centre as a waypoint when the exact endpoint leg would
clip a wall or costlier cell.

`reachable(start, budget)` uses the same step costs and corner rules to price every destination
within an inclusive budget. Its `Reach` stores one predecessor per visited cell. Query costs or paths
from that snapshot until the grid changes. Ties follow cost and coordinate order, so an equal-cost path
may differ from the one returned by A*. A blocked start yields an empty result.
`visible(from, to)` traces cell centres through positive-cost cells. Prices do not obscure the line.
Supply a separate grid when sight blockers differ from movement blockers.

`area(shape, seen_from)` lists the grid's cells in an `AreaShape` (circle, ring, cone or line, lengths in
cells) in cell order, walls included; with `seen_from`, only those `visible` from that cell. A cell counts by
its centre, edges included. A cone includes its apex and opens to its full `angle` in radians; a line is never
thinner than one cell. A shape with a negative or non-finite length is empty.

`Explored` remembers a grid a bit a cell: `look(sight, viewers)` replaces what is `Seen::Now`, and what was
seen earlier stays `Seen::Before`. A viewer sees the cells visible within its radius and the walls touching
them, corners included. A viewer on a cell that blocks sight sees nothing. Equal knowledge has equal canonical
bytes.

`LayeredNav` stacks grids of one cell size at world heights and joins them by `NavLink`s: a step between two
cells at its own price (0 counts as 1), one-way or two-way, open or closed. A link with an end on a wall carries
nobody. `find_path` and `reachable` run the flat grid's search with its step prices and corner rules, so one
layer without links gives the grid's own routes. When an open link is cheaper than the ground it skips, the path
search drops its estimate and visits more cells. `set_cost` and `fill_rect` change a layer's cells; its size and
cell size are fixed once added. `sphere` lists cells of every layer within a radius in space, edges included:
between heights, a distance within `f32` rounding of the radius counts as on the edge, whatever the cell size.
`visible` on one layer is that grid's own sight, whatever other layers share its height. Between layers, both
cells must be walkable and the flat line must meet no wall of a layer from one height to the other, both ends'
heights included. Cells a layer does not cover hide nothing, so a balcony or a separate wing blocks only by its own
walls. Floors themselves do not block, so a caller with solid floors filters by layer.

`Arc::first_hit` follows a ballistic flight cell by cell and returns the first `Blocker` or `Ground` it dips
under: `ground` gives the height at a world XZ point, `blocker` the top of what stands in a cell, if anything
does. Blockers are met exactly, both sides of a corner crossing included; ground is sampled at least every half
cell of travel, or every 4,096th of the flight so far once that is longer, so the time limit never changes what
is hit before it. A `Ground` hit names the cell that `NavGrid::world_to_cell` gives for its point, and is a
`Blocker` hit if one stands there. A flight ends after 65,536 cells and samples. `Arc::landing` gives the launch
that reaches a point in a given time. Negative gravity counts as 0 in all three of `landing`, `at` and
`first_hit`.

## Any other graph: `search`

A world that is not flat grids, such as one of blocks with tunnels, is searched as it stands. The caller picks a node
type that is `Copy` and `Ord`, and gives `steps`: the nodes one step from a node, each with its price. Nothing is copied
into a grid first, and the graph may have no end. `NavGrid`, `LayeredNav` and `TransportNetwork` run the same two calls.

- `cheapest_route(start, goal, limit, estimate, steps)` gives a cheapest route, both ends included, and its cost, or
  `None` if there is none. `estimate` guesses the cost left from a node to the goal. A guess never above the true cost
  gives a cheapest route; a higher one may give a dearer route, and `|_| 0` is always safe. Costs stop at `u32::MAX`.
- `reach_within(start, budget, limit, steps)` gives the `Reach` of every node that costs at most `budget`.

A search opens a node when it asks for its steps, and opens at most `limit` of them. When it would need one more, the
answer is `LimitReached`, never a partial one, so "no route" and "gave up" stay apart. A reach opens each node it returns
once. A route does not open its goal, and may open a node again if the estimate drops by more than the price of a step.
`usize::MAX` is no limit: on a graph with no end, a search for a goal it cannot reach then never returns.

A search keeps each node once, its cost beside the node before it, and finds it by one walk down a sorted tree for each
step. A cheaper way leaves the node's old entry in the heap of open nodes; when that entry's turn comes it is passed over
and does not count against `limit`. A goal that is shut in costs the most: everything else within reach is opened before
the answer is `None`. A `Reach` is the search's own tree and list, kept as they are, so a reach of a few cells pays for
no conversion.

Nodes that are equal by `Ord` are one node, also when they carry more than that, such as the door a room was entered by. A
path ends with the node that was asked for, and each node before it is the one whose steps were taken. `Reach::cells`
gives each node as it was first found.

Run `cargo run --release --locked -p loom-core --example route_timing` for local times of short, winding and shut-in
routes on a flat grid, on layers and over a caller's own blocks, and of a reach from 1 cell up, with the number of nodes
each opens. The nightly `bench`
gate prints them too, with no limit.

Both take `start` as given: a caller whose start can be blocked checks it first. Ties go by estimated total, then
estimate, then node order, so the order of a node's steps does not matter. `steps` and `estimate` must answer the same for the
same node throughout a search. A grid described by its own steps and estimate gives `NavGrid`'s own routes.

## Steering: `steer`

`step_crowd` takes the agents, circular obstacles, `SteerParams` and `dt`, and returns each agent's next
position and velocity, in the order given; the caller writes them back. Each agent seeks its `goal`, slows
inside `arrival_radius`, is pushed off agents within `separation_radius` (two on one spot split by `id`, or
slice order on equal ids) and slides around obstacles. A step never ends inside an obstacle that overlaps no
other; where obstacles overlap, the push out of one can land in another. Speed is capped at `max_speed`, and a
`max_speed` that is not positive and finite counts as 0. A `dt` that is not positive and finite moves no
agent along its velocity nor blends it, though one inside an obstacle is still pushed out. A NaN weight counts
as 0 and an infinite one as the largest finite weight; a push too strong to add up in `f32` is added again at
a smaller scale and keeps its direction at the capped speed, so no `SteerParams` puts a non-finite float in the
result (D9).

For 128 or more agents, the solver bins positions in a square grid each step. Each cell is slightly wider
than the longest possible separation reach to allow for floating point rounding. A cell and its eight
neighbors supply candidates in original slice order, preserving the order of additions and overlap
tie-breaks. Small crowds, non-finite inputs to the grid, tiny or overflowing reach and coordinates outside
the index range use a full scan. Dense clusters can still require quadratic work. Obstacles are scanned
separately for each agent.

Run `cargo run --locked -p loom-core --example crowd_timing` for a local
CPU measurement. It times a single step including grid construction on a 100-column lattice spaced 1.5
units apart with no obstacles. The timing excludes rendering and all other simulation work.
The nightly `bench` gate runs it in release with no limit; its job prints the times, green or red.

Kani proves the steering rules over a contract for `Vec2::length` (`src/steer/length.rs`): a push has no side over
one, two things push only when they touch, a capped velocity is never faster nor turned round, and no sum of pushes
wants more than `max_speed`. A test holds glam's own `length` to that contract, since Kani cannot read the `sqrt`
instruction behind it. The proofs take lengths that fit an `f32` (the sum of pushes in quarter steps up to 32) and
check the x side, whose code y shares. The grid against a full scan is a property test.

## Transport: `transport`

`TransportNetwork` is nodes at points and directed links of a `LinkKind` with a speed factor.
A link's cost is its length over its speed, in hundredths, at least 1; a speed below 0.05 counts as
0.05 and one not positive and finite as 1. `route(start, goal, allowed)` is Dijkstra by that cost over the links whose kind `allowed` accepts; no
route is `None`. `DispatchQueue` holds `HaulOrder`s with monotonic `u64` ids (saturating at `u64::MAX`):
`claim_next` hands a carrier the highest-priority open order, first in among equals; `release_carrier`
reopens what a carrier claimed or is carrying; `complete` and `cancel` end a live order and keep it as
history until the caller calls `prune_ended`. An order names reservations; releasing them is the caller's.

## Production: `economy`

`Inventory` holds counts of `ResourceId` under an optional total capacity (`u32::MAX` when unbounded);
`add` and `take` move only what fits or what is there and say how much. `ReservationLedger` claims stock to take or room to fill at a
`SiteId` under monotonic `u64` ids (saturating at `u64::MAX`): a claim is refused if unclaimed stock or room
cannot cover it, `commit` moves the units, `release` and `release_holder` cancel without touching stock.
`Workstation::step(recipe, work)` starts a batch when the inputs are there (a resource listed twice needs
both amounts) and the outputs will fit, taking the inputs then, and finishes it once the work granted
reaches `recipe.work_ticks.max(1)` (0 counts as 1). The station does not keep the recipe: the caller passes
the same one until the batch finishes.

Kani proves the stock, claim and batch laws (`src/invariant_proofs.rs`). Under `cfg(kani)` `economy` keeps its stocks in
`small_map`, a two-entry stand-in for `BTreeMap`, so the proofs cover this crate's logic and take the standard map as given.
A `proofs.rs` under a module holds that module's own laws: mutual sight on a 3 by 3 grid with any walls, `fill_rect`,
`Explored`, `Arc` input, broken areas, the order of a log, the steering inputs, and what a walking body stands on and hits its head on
(`src/body/stride/proofs.rs`). Searches and `step_crowd` are held by
tests alone: Kani does not finish on `BTreeMap`, and glam's `sqrt` is inline assembly on some targets.

## Laws under test

The `*_laws.rs` files in `crates/loom-core/tests/core/` hold a part to a second, plainer account of itself over
seeded cases: `Inventory`, `ReservationLedger`, `Workstation` and `DispatchQueue` to a model checked after every call,
`TransportNetwork::route` to relaxation over every link, `canonical` to bytes written out by hand for each serde type,
`Registry::unregistered` to every mix of present and registered parts, and `World` to one map of whole entities. `NavGrid` routes and reach are held to relaxation
over every step, they, layered and transport routes and random graphs, these at every limit, to the search as it was before issue 367, the same grid described to `search` to both, sight to whole-number geometry, `area` to a scan of the
whole grid, `Explored` to the cells in sight of each viewer, `Arc::first_hit` to the flight solved cell by cell, and
`step_crowd` to an `f64` account of its pushes. A `Body` in the open is held to an `f64` account of its gait, on the
ground, in the air and in water, and `Solid::gap` to the nearest side of a rounded box. `src/steer/tests.rs` holds the
crowd grid to the pairs a full scan finds in reach. The cases come from the tests' own generator, `cases.rs`, so a
broken `Stream` cannot hide itself.

Tests named `prop_`, and all of `props.rs`, hold a law over cases `proptest` makes up, and print the shortest one that
breaks it: grid and layered routes against relaxation over every step, `DispatchQueue` and `TransportNetwork::route`
against the models above, a binned crowd against a full scan, `step_crowd` to finite, capped results under any
`SteerParams`, a log of any text, `canonical` to different bytes for different values, every search of a `World` after any history of calls to its model, a world saved at any tick to the one that
went on, `cheapest_route` to every way there is, and a `Body` under any orders to its ground. `rust/proptest` runs every test with `prop` in its name on a fixed seed when
loom-core changes, and `rust/proptest-nightly` runs 10,000 cases. A failure is saved in
`crates/loom-core/tests/proptest-regressions/`: commit it with the fix, and every run replays it.

Each source of every crate that ships a function is held by a proof or a property: in the file, in a `*proofs.rs` directly below it, or
in its own `tests.rs` or `tests/`. For any other file `ci/laws/<crate>.toml` names under `[held]` the laws that hold it, or gives
under `[open]` what checks it instead. `local/laws` (`cargo xtask laws`) fails on a source that is in neither place, on a line there
that is no longer true, and on a crate whose Kani proofs no nightly gate runs whole. It reads names, not meaning: whether a law
says enough is for a review. `OWED` in `xtask/src/laws.rs` names the crates that owe theirs, `loom-physics` alone; that list only gets
shorter.

The files under `[rust.mutants]` in `.gatekeeper/config.toml` have no surviving mutant, and
`.gatekeeper/baseline/rust-mutants.txt` is empty to keep it so: `rust/mutants` fails on the first one. No pull request
runs it. The `mutants` job of `.github/workflows/nightly.yml` does, when that workflow is dispatched on a Sunday (UTC)
or, on any day, with its `mutants` input on. The workflow has no schedule of its own, so until drover dispatches it every
Sunday the gate is manual; by hand it is `./.gatekeeper/run check --nightly --gate rust/mutants`.
Code whose mutant no test can tell apart is redundant, so it is simplified and not listed. Every source file of the crate
is under it, `lib.rs` too, as a constant there has mutants, but for the files no build ships (`small_map.rs`, `steer/length.rs`,
`steer/tests.rs` and the proofs).

The other engine crates have the same rule, each from a gate of its own, `local/mutants-<crate>`, in a weekly job of its
own (`engine-mutants` in `nightly.yml`). `xtask/tests/xtask/mutant_gates.rs` (and `cargo xtask mutant-gates`, by hand) fails on a crate, or a source file of a crate
judged in parts as this one is, that no gate judges, unless `JUDGED_BY_NONE_YET` in `xtask/src/gates.rs`, the list of what is still owed, names it: part of `loom-physics` and of
`loom-trace`. That list only gets shorter, and no file joins it unless the owner says so. Each gate runs `ci/mutants`, which
builds all the mutants of a crate into one test binary and picks one by number when the process starts, so a crate is
compiled once and not once a mutant. A first run notes which functions each test reaches, and a mutant meets only those
tests. `.cargo/mutants.toml` leaves out what no test can meet, each with its reason. A file is left out whole by its path, and only if no
library, binary or build script loads it but under `#[cfg(kani)]` or `#[cfg(test)]`. Anything else is one function, one mutation at the only
place in a function that has it, or an inline module of proofs, named in one file: the same test refuses a wider entry, and a
`mutants::` attribute in a source. It reads the targets from `cargo metadata` and follows each `mod` to its file, so code outside `src/` is
owed too, by the path `cargo mutants --list` gives it. What ships from a file that `cargo-mutants` does not find is refused: one taken in by
`include!`, declared in a macro, or named by a `path` in a `cfg_attr`; give each file its own `mod` under its own `cfg`. By hand it is
`ci/mutants <crate>`, or `ci/mutants <crate>/<part>` for the files whose path under `src` starts so, and `--only <regex>` picks the
mutants whose name matches.

A mutant may never end, or take memory until the machine has none. `ci/mutants` runs each test program in a process group of
its own and stops the whole group at a limit of time or of memory. The mutant then "ran away": its name is printed with the reason and the last
line counts it on its own, as no test failed and nothing outlived every test either, so it does not fail the run. One that
passes the limit of memory and ends before it is stopped ran away too, by the peak the system kept of it. The
memory is what macOS calls the footprint, and on Linux what is resident or swapped out, of all the group's processes. One
program may hold 3,072 MB, or less when many `--jobs` would take more than 24,576 MB together; `--memory` sets another limit. A test that
passes the limit with no mutant ends the run with an error that names it. A run that is ended from outside, even by a
signal it cannot catch, leaves no test behind: a second process waits for its end and then ends the groups it left.
`local/runaway` (`ci/runaway`) holds all of this to a small crate whose mutants grow, hang, leave a child, take much memory for a moment or just fail.

A test written so that a planted mistake is noticed, such as a second, plainer account of what a function makes, goes into a
folder `mutants` below a `tests` folder of its crate: `src/shape/tests/mutants/solid.rs`, `tests/core/mutants/stride.rs`. A
test that says what the code promises stays outside. `[tests] exclude` in `.gatekeeper/config.toml` keeps the Rust in
those folders out of the ratio of tests to code, and `local/mutant-room` holds them to 7,500 lines together, blank ones
not counted. Only the owner raises that. The gate also refuses a test there that sleeps or reads the clock, Rust there
that ships, Rust that ships from where the gate cannot follow it, and any other name under `exclude`. Another language
there counts as an ordinary test, but a shader does not (below). `cargo xtask mutant-room` tells how many lines are left. A `use` names no path
through a module `mutants`, as the guard above takes `mutants::` for the attribute: what others need from there gets a `#[path]`, like `loom-brush`'s `plain`.

`core/test-health` keeps the lines of tests at or under the lines of code, blank ones not counted. Code is the Rust that is
no test and, by `[tests] src`, each shader (`*.wgsl`) below a crate's `src`. A shader below a crate's own `tests` or
`examples` counts as neither. One in a `tests` folder inside `src` would count as code, so a test's shader goes into the
crate's own `tests`.

A fixed bug has a test whose name starts with `bug_<n>_`, the number of its issue, and that test was seen to fail with the
defect put back.

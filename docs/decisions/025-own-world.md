# 025: loom keeps its own world

Status: accepted by the owner, 2027-01-01 (#359). It replaces the ECS line and the table row of [001](001-foundation.md), and changes D2, D5, D7
and R6. It adds no crate, no dependency and no arrow.

`bevy_ecs` brought 35 of the packages in a Mac build, and loom named it in four source files. Every repo on `loom-core` or `loom-streams` built it, and
one used it: as a cupboard for shared values by type and parts of an entity by type, with about 30 searches.

## The choice

| Considered | For | Against |
|---|---|---|
| keep `bevy_ecs` | nothing to do; the fastest at scattered entities | 35 packages for a small part of one; a second name for an entity, and an order that is not ours, each kept off by a rule |
| a smaller package from outside | fewer packages | the same two rules stay, and its upgrades are ours to follow |
| **a `World` in `loom-core`: a sorted table a type** | no package, no `unsafe`, no derive; order and the one name hold by how it is made | slower where many entities leave at once, and at a few other things; see below |

There are no archetypes, no parallel work, no systems with parameters, no commands, events or change detection: nothing used them.

## What follows

- **The saved form, the canonical bytes and every hash stay as they were.** The old build and the new one were driven side by side by 3,000 random
  histories and logs, 90,000 ticks, each going on from what the other had saved. Nothing differed.
- **A system is a function of the whole world.** What it keeps between ticks is in the world, where it is saved and hashed, as it has no other place.
- **Any type can be held**, without a derive. So a wrong type is not refused when it is put in: `Registry::unregistered` counts it (D8), a part and a
  shared value of one type each for itself.
- **Four mistakes of a caller stop at once**, in every build, and say what is wrong: to read, change or lend a shared value that is not there, to name one
  type twice in a search that changes parts, to name `SimId` as a part, and to leave a second value of a type in the world while its own is lent out.
- **`SimId` is no part.** With `bevy_ecs` it was one, and nearly every search named it. Here such a search would find nothing and such a part would be
  a second copy of the name, so each way to name it stops. It can be a shared value, or stand within a part.
- **A caller uses the searches and tuples that are here** and can write none of its own, as one could break the order or reach an id that is gone.
- The exceptions for two versions in `deny.toml` stay. `hashbrown` 0.16, `syn` 2 and `rustc-hash` 1 looked like Bevy's, but `gpu-allocator`, the Android
  crates with `thiserror` 1, and `naga` need them too.

## What it costs

On a shared 4-core cloud machine, in release, the least of many rounds. The old side is what a caller had to write: a kept query, its items sorted by
`SimId`. In the last column two ids in three are gone, as in a world that has run for long.

Old → new, in µs:

| | 10 entities | 1,000 | 10,000 | 1,000, with gaps |
|---|---|---|---|---|
| search, two parts read | 0.05 → 0.08 | 5.3 → 3.2 | 54 → 32 | 6.1 → 3.5 |
| search, one written beside one read | 0.07 → 0.07 | 7.3 → 3.2 | 73 → 32 | 7.5 → 3.2 |
| search, two written | 0.09 → 0.08 | 13 → 3.2 | 92 → 32 | 9.1 → 3.3 |
| search, four read, one of them optional | 0.08 → 0.14 | 7.1 → 6.2 | 64 → 60 | 6.3 → 6.1 |
| search, filtered to a tenth of them | 0.02 → 0.03 | 0.3 → 0.5 | 1.6 → 3.0 | 0.2 → 1.4 |
| 1,000 parts read by `SimId`; the old side through a map to `Entity` | 5.6 → 4.1 | 10 → 4.5 | 16 → 6.5 | 9.7 → 15 |
| the same, the old side by an `Entity` kept at hand | 3.5 → 4.1 | 4.0 → 4.5 | 4.4 → 6.5 | 4.5 → 15 |
| a tenth of the entities leave, as many come | 0.1 → 0.1 | 16 → 85 | 140 → 6,000 | 14 → 89 |
| capture for a save | 9 → 8 | 700 → 770 | 13,000 → 13,000 | 720 → 660 |

Shared values, of 40 types: 1,000 reads 4.3 → 10.3, 200 writes 1.4 → 2.0, 40 scopes 2.7 → 1.7.

Among 1,000 entities a full search is as fast or faster, as nothing is collected and sorted. What got slower stays small beside a frame of 16 ms. A
world of 10,000 in which hundreds leave each tick would want more than plain tables.

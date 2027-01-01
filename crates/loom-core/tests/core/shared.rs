use std::collections::BTreeMap;

use loom_core::{CellPos, NextId, Seed, SimId, Streams, Tick, World, canonical};
use serde::Serialize;

use crate::cell;

/// Adds an id that the engine gave out to those it gave out before.
pub fn issue<T: Copy + PartialOrd>(issued: &mut Vec<T>, id: T) {
    assert!(issued.iter().all(|&old| old < id), "ids only ever grow");
    issued.push(id);
}

pub fn bytes<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let mut out = vec![0xEE];
    canonical(value, &mut out).unwrap();
    assert_eq!(out.remove(0), 0xEE, "bytes are appended");
    out
}

pub fn core_world(tick: u64, next_id: u64, seed: u64) -> World {
    let mut world = World::new();
    world.insert_resource(Tick(tick));
    world.insert_resource(NextId(SimId(next_id)));
    world.insert_resource(Streams::new(Seed(seed)));
    world
}

/// What a step onto a neighbouring cell costs in a plain account of the grid's rules.
pub fn step_price(price: impl Fn(CellPos) -> u32, a: CellPos, b: CellPos) -> Option<u32> {
    let (dx, dz) = (a.x.abs_diff(b.x), a.z.abs_diff(b.z));
    let mut corners = [a, b, cell(a.x, b.z), cell(b.x, a.z)].into_iter();
    let clear = dx.max(dz) == 1 && corners.all(|c| price(c) > 0);
    let tenths = [10, 14][usize::from(dx + dz == 2)];
    clear.then(|| (price(b) * tenths / 10).max(1))
}

/// The least that a way between two cells can cost when no cell is cheaper than `floor`.
pub fn apart(floor: u32, a: CellPos, b: CellPos) -> u32 {
    let (dx, dz) = (a.x.abs_diff(b.x), a.z.abs_diff(b.z));
    dx.min(dz) * (floor * 14 / 10).max(1) + dx.abs_diff(dz) * floor
}

/// The least cost of every node that the edges reach, found by relaxing them until nothing changes.
pub fn cheapest<N: Copy + Ord>(edges: &[(N, N, u32)], start: N) -> BTreeMap<N, u32> {
    let mut best = BTreeMap::from([(start, 0)]);
    loop {
        let mut settled = true;
        for &(from, to, price) in edges {
            let Some(there) = best.get(&from).map(|here| here + price) else {
                continue;
            };
            if best.get(&to).is_none_or(|&seen| there < seen) {
                best.insert(to, there);
                settled = false;
            }
        }
        if settled {
            return best;
        }
    }
}

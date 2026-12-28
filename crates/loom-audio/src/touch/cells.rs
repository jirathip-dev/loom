use std::collections::BTreeMap;

use loom_streams::{Seed, Stream};

use crate::mixer::stream;

pub(super) type Cell = [i64; 3];

const SIDE_TO_REACH: f64 = 0.57;
const REMEMBERED_SECS: f32 = 60.0;

type Key = (u64, Cell);

pub(super) fn cell(at: [f64; 3], side: f64) -> Cell {
    at.map(|one| {
        ordered(if side > 0.0 {
            (one / side).floor()
        } else {
            one
        })
    })
}

fn ordered(value: f64) -> i64 {
    let bits = (value + 0.0).to_bits().cast_signed();
    bits ^ ((bits >> 63) & i64::MAX)
}

#[derive(Clone, Debug)]
pub(super) struct Chances {
    seed: Seed,
    age: f32,
    lately: BTreeMap<Key, Stream>,
    before: BTreeMap<Key, Stream>,
}

impl Chances {
    pub(super) const fn new(seed: Seed) -> Self {
        Self {
            seed,
            age: 0.0,
            lately: BTreeMap::new(),
            before: BTreeMap::new(),
        }
    }

    pub(super) fn pass(&mut self, secs: f32) {
        self.age += secs;
        while self.age >= REMEMBERED_SECS {
            self.age -= REMEMBERED_SECS;
            self.before = std::mem::take(&mut self.lately);
        }
    }

    pub(super) fn near(&mut self, at: [f64; 3], reach: f32) -> &mut Stream {
        let side = f64::from(reach) * SIDE_TO_REACH;
        let key = (side.to_bits(), cell(at, side));
        let (seed, before) = (self.seed, &mut self.before);
        self.lately
            .entry(key)
            .or_insert_with(|| before.remove(&key).unwrap_or_else(|| first(seed, key)))
    }
}

fn first(seed: Seed, (side, cell): Key) -> Stream {
    let ways = cell.map(i64::cast_unsigned);
    let seed = [side]
        .into_iter()
        .chain(ways)
        .fold(seed, |seed, way| Seed(stream(seed, "touches").bits() ^ way));
    stream(seed, "touches")
}

#[cfg(test)]
mod tests;

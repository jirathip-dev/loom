use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt;

use crate::nav::CellPos;

const ROOM: usize = 16;

/// The search had more nodes to open than its limit allows, so its answer is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitReached;

impl fmt::Display for LimitReached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the search reached its limit of opened nodes before it had an answer")
    }
}

impl std::error::Error for LimitReached {}

#[derive(Clone, Copy, Debug)]
struct Way<N> {
    cost: u32,
    from: usize,
    parent: N,
}

/// A bounded cost field and one shortest path to each cell, frozen at query time.
#[derive(Clone, Debug, Default)]
pub struct Reach<N: Ord = CellPos> {
    slots: BTreeMap<N, usize>,
    ways: Vec<Way<N>>,
}

impl<N: Ord> PartialEq for Reach<N> {
    fn eq(&self, other: &Self) -> bool {
        self.told().eq(other.told())
    }
}

impl<N: Ord> Eq for Reach<N> {}

impl<N: Ord> Reach<N> {
    fn told(&self) -> impl Iterator<Item = (&N, Option<(u32, &N)>)> {
        let way = |slot: usize| self.ways.get(slot).map(|way| (way.cost, &way.parent));
        self.slots
            .iter()
            .map(move |(cell, &slot)| (cell, way(slot)))
    }
}

impl<N: Copy + Ord> Reach<N> {
    /// Minimum movement cost, including the destination and excluding the start.
    #[must_use]
    pub fn cost(&self, cell: N) -> Option<u32> {
        Some(self.ways.get(*self.slots.get(&cell)?)?.cost)
    }

    /// All reachable cells in coordinate order, including the start at cost zero.
    pub fn cells(&self) -> impl ExactSizeIterator<Item = (N, u32)> + '_ {
        let cost = |slot: usize| self.ways.get(slot).map_or(u32::MAX, |way| way.cost);
        self.slots
            .iter()
            .map(move |(&cell, &slot)| (cell, cost(slot)))
    }

    /// A cheapest route including both endpoints, with ties settled by cost then cell.
    #[must_use]
    pub fn path_to(&self, cell: N) -> Option<Vec<N>> {
        let slot = *self.slots.get(&cell)?;
        let before = |&(_, slot): &(N, usize)| {
            let way = self.ways.get(slot).filter(|way| way.from != slot)?;
            Some((way.parent, way.from))
        };
        let back = std::iter::successors(Some((cell, slot)), before);
        let mut path: Vec<N> = back.map(|(cell, _)| cell).collect();
        path.reverse();
        Some(path)
    }

    fn explore<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        goal: Option<N>,
        mut limit: usize,
        estimate: impl Fn(N) -> u32,
        add: impl Fn(u32, u32) -> Option<u32>,
        steps: impl Fn(N) -> S,
    ) -> Result<Self, LimitReached> {
        let mut reach = Self {
            slots: BTreeMap::new(),
            ways: Vec::with_capacity(ROOM),
        };
        reach.improve(start, 0, 0, start);
        let mut first = Some(Reverse((0, start, 0, 0)));
        let mut open = BinaryHeap::new();
        while let Some(Reverse((_, at, base, from))) = first.take().or_else(|| open.pop()) {
            if reach.ways.get(from).is_some_and(|way| way.cost < base) {
                continue;
            }
            if goal == Some(at) {
                break;
            }
            limit = limit.checked_sub(1).ok_or(LimitReached)?;
            for (cell, step) in steps(at) {
                let Some(cost) = add(base, step) else {
                    continue;
                };
                if let Some(slot) = reach.improve(cell, cost, from, at) {
                    let left = estimate(cell);
                    let rank = (u64::from(cost.saturating_add(left)) << 32) + u64::from(left);
                    open.push(Reverse((rank, cell, cost, slot)));
                }
            }
        }
        Ok(reach)
    }

    fn improve(&mut self, cell: N, cost: u32, from: usize, parent: N) -> Option<usize> {
        let way = Way { cost, from, parent };
        let slot = *self.slots.entry(cell).or_insert(self.ways.len());
        match self.ways.get_mut(slot) {
            None => self.ways.push(way),
            Some(known) if cost < known.cost => *known = way,
            Some(_) => return None,
        }
        Some(slot)
    }
}

/// A cheapest route with both ends and its cost, `None` if there is none; opens at most `limit` nodes.
pub fn cheapest_route<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    start: N,
    goal: N,
    limit: usize,
    estimate: impl Fn(N) -> u32,
    steps: impl Fn(N) -> S,
) -> Result<Option<(Vec<N>, u32)>, LimitReached> {
    let add = |base: u32, step| Some(base.saturating_add(step));
    let reach = Reach::explore(start, Some(goal), limit, estimate, add, steps)?;
    Ok(reach.path_to(goal).zip(reach.cost(goal)))
}

/// Everything that costs at most `budget` to reach from `start`; opens at most `limit` nodes.
pub fn reach_within<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    start: N,
    budget: u32,
    limit: usize,
    steps: impl Fn(N) -> S,
) -> Result<Reach<N>, LimitReached> {
    let add = |base: u32, step| base.checked_add(step).filter(|&sum| sum <= budget);
    Reach::explore(start, None, limit, |_| 0, add, steps)
}

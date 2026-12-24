use std::collections::{BTreeMap, BTreeSet};

use super::search::reconstruct;
use super::{CellPos, NavGrid};

/// A bounded cost field and one shortest path to each cell, frozen at query time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach<N: Ord = CellPos> {
    costs: BTreeMap<N, u32>,
    parents: BTreeMap<N, N>,
}

impl<N: Copy + Ord> Reach<N> {
    /// Minimum movement cost, including the destination and excluding the start.
    #[must_use]
    pub fn cost(&self, cell: N) -> Option<u32> {
        self.costs.get(&cell).copied()
    }

    /// All reachable cells in coordinate order, including the start at cost zero.
    pub fn cells(&self) -> impl ExactSizeIterator<Item = (N, u32)> + '_ {
        self.costs.iter().map(|(&cell, &cost)| (cell, cost))
    }

    /// A cheapest route including both endpoints, with ties settled by cost then cell.
    #[must_use]
    pub fn path_to(&self, cell: N) -> Option<Vec<N>> {
        self.cost(cell)?;
        Some(reconstruct(&self.parents, cell))
    }

    pub(super) fn flood<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        budget: u32,
        steps: impl Fn(N) -> S,
    ) -> Self {
        let mut reach = Self {
            costs: BTreeMap::from([(start, 0)]),
            parents: BTreeMap::new(),
        };
        let mut frontier = BTreeSet::from([(0_u32, start)]);
        while let Some((base, cell)) = frontier.pop_first() {
            for (next, price) in steps(cell) {
                let Some(cost) = base.checked_add(price).filter(|&sum| sum <= budget) else {
                    continue;
                };
                if let Some(previous) = reach.cost(next) {
                    if previous <= cost {
                        continue;
                    }
                    frontier.remove(&(previous, next));
                }
                reach.costs.insert(next, cost);
                reach.parents.insert(next, cell);
                frontier.insert((cost, next));
            }
        }
        reach
    }
}

impl NavGrid {
    /// Floods once through cells costing at most `budget`. A blocked start reaches nothing.
    #[must_use]
    pub fn reachable(&self, start: CellPos, budget: u32) -> Reach {
        if !self.cost(start).walkable() {
            return Reach::default();
        }
        Reach::flood(start, budget, |cell| self.steps(cell))
    }
}

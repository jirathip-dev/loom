use std::collections::{BTreeMap, BTreeSet};

use super::{CellPos, NavGrid, reconstruct};

/// A bounded cost field and one shortest path to each cell, frozen at query time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    costs: BTreeMap<CellPos, u32>,
    parents: BTreeMap<CellPos, CellPos>,
}

impl Reach {
    /// Minimum movement cost, including the destination and excluding the start.
    #[must_use]
    pub fn cost(&self, cell: CellPos) -> Option<u32> {
        self.costs.get(&cell).copied()
    }

    /// All reachable cells in coordinate order, including the start at cost zero.
    pub fn cells(&self) -> impl ExactSizeIterator<Item = (CellPos, u32)> + '_ {
        self.costs.iter().map(|(&cell, &cost)| (cell, cost))
    }

    /// A cheapest route including both endpoints, with ties settled by cost then cell.
    #[must_use]
    pub fn path_to(&self, cell: CellPos) -> Option<Vec<CellPos>> {
        self.cost(cell)?;
        Some(reconstruct(&self.parents, cell))
    }
}

impl NavGrid {
    /// Floods once through cells costing at most `budget`. A blocked start reaches nothing.
    #[must_use]
    pub fn reachable(&self, start: CellPos, budget: u32) -> Reach {
        let mut reach = Reach::default();
        if !self.cost(start).walkable() {
            return reach;
        }
        reach.costs.insert(start, 0);
        let mut frontier = BTreeSet::from([(0_u32, start)]);
        while let Some((base, cell)) = frontier.pop_first() {
            for (next, price) in self.steps(cell) {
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

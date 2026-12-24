use std::collections::{BTreeMap, BTreeSet};

use crate::nav::CellPos;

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
        let parent = |at: &N| self.parents.get(at).copied();
        let mut path: Vec<N> = std::iter::successors(Some(cell), parent).collect();
        path.reverse();
        Some(path)
    }

    pub(crate) fn flood<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        budget: u32,
        steps: impl Fn(N) -> S,
    ) -> Self {
        let add = |base: u32, step| base.checked_add(step).filter(|&sum| sum <= budget);
        Self::explore(start, None, |_| 0, add, steps)
    }

    fn explore<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        goal: Option<N>,
        estimate: impl Fn(N) -> u32,
        add: impl Fn(u32, u32) -> Option<u32>,
        steps: impl Fn(N) -> S,
    ) -> Self {
        let mut reach = Self {
            costs: BTreeMap::from([(start, 0)]),
            parents: BTreeMap::new(),
        };
        let mut open = BTreeSet::from([(0, 0, start)]);
        while let Some((_, _, at)) = open.pop_first() {
            if goal == Some(at) {
                break;
            }
            let base = reach.cost(at).unwrap_or(u32::MAX);
            for (next, step) in steps(at) {
                let Some(cost) = add(base, step) else {
                    continue;
                };
                if reach.cost(next).is_none_or(|seen| cost < seen) {
                    reach.costs.insert(next, cost);
                    reach.parents.insert(next, at);
                    let left = estimate(next);
                    open.insert((cost.saturating_add(left), left, next));
                }
            }
        }
        reach
    }
}

pub(crate) fn shortest_path<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    start: N,
    goal: N,
    estimate: impl Fn(N) -> u32,
    steps: impl Fn(N) -> S,
) -> Option<(Vec<N>, u32)> {
    let add = |base: u32, step| Some(base.saturating_add(step));
    let reach = Reach::explore(start, Some(goal), estimate, add, steps);
    Some((reach.path_to(goal)?, reach.cost(goal)?))
}

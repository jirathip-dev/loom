use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::nav::CellPos;

/// The search had more nodes to open than its limit allows, so its answer is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitReached;

impl fmt::Display for LimitReached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the search reached its limit of opened nodes before it had an answer")
    }
}

impl std::error::Error for LimitReached {}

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

    fn explore<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        goal: Option<N>,
        mut limit: usize,
        estimate: impl Fn(N) -> u32,
        add: impl Fn(u32, u32) -> Option<u32>,
        steps: impl Fn(N) -> S,
    ) -> Result<Self, LimitReached> {
        let mut reach = Self {
            costs: BTreeMap::from([(start, 0)]),
            parents: BTreeMap::new(),
        };
        let mut open = BTreeSet::from([(0, 0, start)]);
        while let Some((_, _, at)) = open.pop_first() {
            if goal == Some(at) {
                break;
            }
            limit = limit.checked_sub(1).ok_or(LimitReached)?;
            let base = reach.cost(at).unwrap_or(u32::MAX);
            for (next, step) in steps(at) {
                let Some(cost) = add(base, step) else {
                    continue;
                };
                let seen = reach.cost(next);
                if seen.is_none_or(|seen| cost < seen) {
                    reach.costs.insert(next, cost);
                    reach.parents.insert(next, at);
                    let left = estimate(next);
                    let entry = |cost: u32| (cost.saturating_add(left), left, next);
                    if let Some(seen) = seen {
                        open.remove(&entry(seen));
                    }
                    open.insert(entry(cost));
                }
            }
        }
        Ok(reach)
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

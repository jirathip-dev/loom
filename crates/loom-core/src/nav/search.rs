use std::collections::{BTreeMap, BTreeSet};

pub(super) fn cheapest<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    start: N,
    goal: N,
    estimate: impl Fn(N) -> u32,
    steps: impl Fn(N) -> S,
) -> Option<Vec<N>> {
    let mut open = BTreeSet::new();
    let mut g_score = BTreeMap::new();
    let mut came_from = BTreeMap::new();
    let h0 = estimate(start);
    g_score.insert(start, 0_u32);
    open.insert((h0, h0, start));

    while let Some((_, _, current)) = open.pop_first() {
        if current == goal {
            return Some(reconstruct(&came_from, goal));
        }
        let base_g = g_score.get(&current).copied().unwrap_or(u32::MAX);
        for (next, step) in steps(current) {
            let tentative = base_g.saturating_add(step);
            if g_score.get(&next).is_none_or(|&seen| tentative < seen) {
                came_from.insert(next, current);
                g_score.insert(next, tentative);
                let h = estimate(next);
                open.insert((tentative.saturating_add(h), h, next));
            }
        }
    }
    None
}

pub(super) fn reconstruct<N: Copy + Ord>(came_from: &BTreeMap<N, N>, mut current: N) -> Vec<N> {
    let mut path = vec![current];
    while let Some(&prev) = came_from.get(&current) {
        current = prev;
        path.push(current);
    }
    path.reverse();
    path
}

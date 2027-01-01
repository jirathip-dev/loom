use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use loom_core::{LimitReached, Reach, cheapest_route, reach_within};
use proptest::collection::vec;
use proptest::prelude::*;

/// The search as it was before issue 367: what it answers, the engine's own must answer.
pub struct Model<N> {
    costs: BTreeMap<N, u32>,
    parents: BTreeMap<N, N>,
}

impl<N: Copy + Ord> Model<N> {
    fn explore<S: IntoIterator<Item = (N, u32)>>(
        start: N,
        goal: Option<N>,
        mut limit: usize,
        estimate: impl Fn(N) -> u32,
        add: impl Fn(u32, u32) -> Option<u32>,
        steps: impl Fn(N) -> S,
    ) -> Result<Self, LimitReached> {
        let mut model = Self {
            costs: BTreeMap::from([(start, 0)]),
            parents: BTreeMap::new(),
        };
        let mut open = BTreeSet::from([(0, 0, start)]);
        while let Some((_, _, at)) = open.pop_first() {
            if goal == Some(at) {
                break;
            }
            limit = limit.checked_sub(1).ok_or(LimitReached)?;
            let base = model.costs[&at];
            for (next, step) in steps(at) {
                let Some(cost) = add(base, step) else {
                    continue;
                };
                let seen = model.costs.get(&next).copied();
                if seen.is_none_or(|seen| cost < seen) {
                    model.costs.insert(next, cost);
                    model.parents.insert(next, at);
                    let left = estimate(next);
                    let entry = |cost: u32| (cost.saturating_add(left), left, next);
                    if let Some(seen) = seen {
                        open.remove(&entry(seen));
                    }
                    open.insert(entry(cost));
                }
            }
        }
        Ok(model)
    }

    fn path_to(&self, cell: N) -> Option<Vec<N>> {
        self.costs.get(&cell)?;
        let parent = |at: &N| self.parents.get(at).copied();
        let mut path: Vec<N> = std::iter::successors(Some(cell), parent).collect();
        path.reverse();
        Some(path)
    }
}

pub type Answer<N> = Result<Option<(Vec<N>, u32)>, LimitReached>;

pub fn model_route<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    [start, goal]: [N; 2],
    limit: usize,
    estimate: impl Fn(N) -> u32,
    steps: impl Fn(N) -> S,
) -> Answer<N> {
    let add = |base: u32, step| Some(base.saturating_add(step));
    let model = Model::explore(start, Some(goal), limit, estimate, add, steps)?;
    Ok(model.path_to(goal).zip(model.costs.get(&goal).copied()))
}

pub fn model_reach<N: Copy + Ord, S: IntoIterator<Item = (N, u32)>>(
    start: N,
    budget: u32,
    limit: usize,
    steps: impl Fn(N) -> S,
) -> Result<Model<N>, LimitReached> {
    let add = |base: u32, step| base.checked_add(step).filter(|&sum| sum <= budget);
    Model::explore(start, None, limit, |_| 0, add, steps)
}

pub fn same_reach<N: Copy + Ord + Debug>(reach: &Reach<N>, model: &Model<N>, all: &[N]) {
    same_reach_told(reach, model, all, |node| node);
}

fn same_reach_told<N: Copy + Ord + Debug, T: PartialEq + Debug>(
    reach: &Reach<N>,
    model: &Model<N>,
    all: &[N],
    told: impl Fn(N) -> T,
) {
    let cells = reach.cells().map(|(cell, cost)| (told(cell), cost));
    assert!(cells.eq(model.costs.iter().map(|(&c, &p)| (told(c), p))));
    for &at in all {
        assert_eq!(reach.cost(at), model.costs.get(&at).copied());
        let [ours, models] = [reach.path_to(at), model.path_to(at)]
            .map(|path| path.map(|path| path.into_iter().map(&told).collect::<Vec<_>>()));
        assert_eq!(ours, models, "the way to {at:?}");
    }
}

const GIVEN: usize = usize::MAX;
const ASKED: usize = usize::MAX - 1;

#[derive(Clone, Copy, Debug)]
struct Spot(usize, usize);

impl Ord for Spot {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl PartialOrd for Spot {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Spot {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Spot {}

fn both(Spot(id, door): Spot) -> (usize, usize) {
    (id, door)
}

fn told(path: Vec<Spot>) -> Vec<(usize, usize)> {
    path.into_iter().map(both).collect()
}

#[derive(Clone, Debug)]
struct Graph {
    steps: Vec<Vec<(usize, u32)>>,
    guesses: Vec<u32>,
}

impl Graph {
    fn steps(&self, at: Spot) -> impl Iterator<Item = (Spot, u32)> + '_ {
        let steps = self.steps[at.0].iter().enumerate();
        steps.map(move |(place, &(id, price))| (Spot(id, at.0 * 10 + place), price))
    }

    fn hold(&self, start: usize, goal: usize, guess: impl Fn(usize) -> u32) -> usize {
        let opened = [const { RefCell::new(Vec::new()) }; 2];
        let noted = |by: usize| {
            let opened = &opened[by];
            move |at| {
                opened.borrow_mut().push(at);
                self.steps(at)
            }
        };
        let guess = |at: Spot| guess(at.0);
        let [from, to] = [Spot(start, GIVEN), Spot(goal, ASKED)];
        for limit in 0.. {
            let route = cheapest_route(from, to, limit, guess, noted(0));
            let model = model_route([from, to], limit, guess, noted(1));
            let [route, model] = [route, model]
                .map(|answer| answer.map(|found| found.map(|(path, cost)| (told(path), cost))));
            assert_eq!(route, model, "{start} to {goal}, limit {limit}");
            let [ours, models] = opened.each_ref().map(|opened| told(opened.take()));
            assert_eq!(ours, models, "{start} to {goal}, limit {limit}");
            if route.is_ok() {
                assert_eq!(limit, ours.len(), "the first limit that is enough");
                return limit;
            }
        }
        unreachable!("a limit that is enough")
    }

    fn hold_reach(&self, start: usize, budget: u32) -> Reach<Spot> {
        let all: Vec<_> = (0..self.steps.len()).map(|id| Spot(id, ASKED)).collect();
        let start = Spot(start, GIVEN);
        for limit in 0.. {
            let reach = reach_within(start, budget, limit, |at| self.steps(at));
            let model = model_reach(start, budget, limit, |at| self.steps(at));
            assert_eq!(reach.is_ok(), model.is_ok(), "limit {limit}");
            if let (Ok(reach), Ok(model)) = (reach, model) {
                same_reach_told(&reach, &model, &all, both);
                assert_eq!(limit, reach.cells().len());
                return reach;
            }
        }
        unreachable!("a limit that is enough")
    }
}

fn graph() -> impl Strategy<Value = Graph> {
    let price = prop_oneof![
        3 => Just(0),
        3 => Just(1),
        4 => 0..12_u32,
        1 => Just(u32::MAX / 2),
        1 => Just(u32::MAX),
    ];
    let guess = prop_oneof![4 => 0..12_u32, 1 => Just(u32::MAX - 3), 1 => Just(u32::MAX)];
    (2..12_usize).prop_flat_map(move |nodes| {
        let steps = vec(vec((0..nodes, price.clone()), 0..6), nodes);
        (steps, vec(guess.clone(), nodes)).prop_map(|(steps, guesses)| Graph { steps, guesses })
    })
}

proptest! {
    #[test]
    fn prop_routes_over_any_graph_are_those_of_the_old_search_at_every_limit(
        graph in graph(),
        start in 0..2_usize,
    ) {
        for goal in 0..graph.steps.len() {
            graph.hold(start, goal, |_| 0);
            graph.hold(start, goal, |at| graph.guesses[at]);
        }
    }

    #[test]
    fn prop_a_reach_over_any_graph_is_that_of_the_old_search_at_every_limit(
        mut graph in graph(),
        budget in prop_oneof![0..30_u32, Just(u32::MAX)],
    ) {
        let reach = graph.hold_reach(0, budget);
        graph.steps.iter_mut().for_each(|steps| steps.reverse());
        prop_assert_eq!(&reach, &graph.hold_reach(0, budget), "steps told in another order");
        let model = |id| model_reach(Spot(id, GIVEN), budget, usize::MAX, |at| graph.steps(at));
        let (here, there) = (model(0).unwrap(), model(1).unwrap());
        let same = (here.costs, here.parents) == (there.costs, there.parents);
        prop_assert_eq!(reach == graph.hold_reach(1, budget), same);
    }
}

#[test]
fn an_outdated_entry_is_neither_opened_nor_counted() {
    let steps = vec![
        vec![(1, 9), (2, 1)],
        vec![(3, 9)],
        vec![(1, 1)],
        vec![],
        vec![],
    ];
    let graph = Graph {
        steps,
        guesses: Vec::new(),
    };
    assert_eq!(graph.hold(0, 3, |_| 0), 3);
    assert_eq!(graph.hold_reach(0, u32::MAX).cells().len(), 4);
    let far = |at| if at == 1 { u32::MAX } else { 0 };
    assert_eq!(graph.hold(0, 4, far), 4, "two entries of one rank");
}

#[test]
fn nodes_that_are_equal_but_carry_more_come_back_as_the_old_search_gave_them() {
    let (front, side, desk) = (0, 20, ASKED);
    let steps = vec![vec![(1, 9), (2, 1)], vec![(3, 1)], vec![(1, 1)], vec![]];
    let graph = Graph {
        steps,
        guesses: Vec::new(),
    };
    graph.hold(0, 1, |_| 0);
    graph.hold(0, 3, |_| 0);
    let reach = graph.hold_reach(0, u32::MAX);
    let cells: Vec<_> = reach.cells().map(|(spot, _)| both(spot)).collect();
    assert_eq!(cells, [(0, GIVEN), (1, front), (2, 1), (3, 10)]);

    let [from, room, past] = [Spot(0, GIVEN), Spot(1, desk), Spot(3, desk)];
    let to_room = [(0, GIVEN), (2, 1), (1, desk)];
    let through = [(0, GIVEN), (2, 1), (1, side), (3, desk)];
    for (goal, way) in [(room, &to_room[..]), (past, &through[..])] {
        let route = cheapest_route(from, goal, usize::MAX, |_| 0, |at| graph.steps(at));
        assert_eq!(told(route.unwrap().unwrap().0), way);
        assert_eq!(told(reach.path_to(goal).unwrap()), way);
    }
    assert_eq!(told(reach.path_to(Spot(0, desk)).unwrap()), [(0, desk)]);
}

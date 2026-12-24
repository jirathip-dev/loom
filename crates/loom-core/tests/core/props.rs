use std::collections::BTreeMap;

use glam::Vec2;
use loom_core::{
    CellPos, FORMAT, InputLog, LayerCell, LayerId, LayeredNav, LinkId, LogHeader, NavGrid, NavLink,
    Obstacle, Seed, Stamped, SteerAgent, SteerParams, StreamName, Streams, Tick, TileCost,
    canonical, step_crowd,
};
use proptest::collection::vec;
use proptest::prelude::*;
use serde::Serialize;

const SIDE: i32 = 5;
const NAMES: [&str; 3] = ["", "a", "ab"];

type Costs = BTreeMap<LayerCell, u32>;

#[derive(Clone, Copy, Debug)]
enum Call {
    Cost(LayerCell, u16),
    Link(NavLink),
    Remove(u32),
    Open(u32, bool),
}

fn cell(layers: u16) -> impl Strategy<Value = LayerCell> {
    (0..layers, 0..SIDE, 0..SIDE)
        .prop_map(|(layer, x, z)| LayerCell::new(LayerId(layer), CellPos::new(x, z)))
}

fn cost() -> impl Strategy<Value = u16> {
    prop_oneof![
        Just(0),
        Just(0),
        Just(1),
        Just(10),
        1..30_u16,
        Just(u16::MAX)
    ]
}

fn tiles() -> impl Strategy<Value = Vec<u16>> {
    let even = prop_oneof![1 => Just(0), 3 => Just(10), 1 => 10..15_u16];
    prop_oneof![vec(even, 25), vec(cost(), 25)]
}

fn call() -> impl Strategy<Value = Call> {
    let link = (cell(2), cell(2), 0..60_u32, any::<bool>(), any::<bool>());
    let link = link.prop_map(|(from, to, price, two_way, open)| NavLink {
        from,
        to,
        price,
        two_way,
        open,
    });
    prop_oneof![
        4 => (cell(2), cost()).prop_map(|(at, cost)| Call::Cost(at, cost)),
        3 => link.prop_map(Call::Link),
        1 => (0..6_u32).prop_map(Call::Remove),
        1 => (0..6_u32, any::<bool>()).prop_map(|(id, open)| Call::Open(id, open)),
    ]
}

fn step(costs: &Costs, a: LayerCell, b: LayerCell) -> Option<u32> {
    let (dx, dz) = (a.cell.x.abs_diff(b.cell.x), a.cell.z.abs_diff(b.cell.z));
    let open = |x, z| costs[&LayerCell::new(a.layer, CellPos::new(x, z))] > 0;
    let beside = a.layer == b.layer && dx.max(dz) == 1;
    let clear = beside && open(a.cell.x, b.cell.z) && open(b.cell.x, a.cell.z);
    let tenths = if dx + dz == 2 { 14 } else { 10 };
    (clear && costs[&a] > 0 && costs[&b] > 0).then(|| (costs[&b] * tenths / 10).max(1))
}

fn edges(costs: &Costs, links: &[NavLink]) -> Vec<(LayerCell, LayerCell, u32)> {
    let mut edges = Vec::new();
    for &a in costs.keys() {
        for &b in costs.keys() {
            edges.extend(step(costs, a, b).map(|price| (a, b, price)));
        }
    }
    for link in links.iter().filter(|link| link.open) {
        if costs[&link.from] > 0 && costs[&link.to] > 0 {
            edges.push((link.from, link.to, link.price.max(1)));
            if link.two_way {
                edges.push((link.to, link.from, link.price.max(1)));
            }
        }
    }
    edges
}

fn cheapest(edges: &[(LayerCell, LayerCell, u32)], start: LayerCell) -> Costs {
    let mut best = Costs::from([(start, 0)]);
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

fn price(edges: &[(LayerCell, LayerCell, u32)], path: &[LayerCell]) -> Option<u32> {
    let step = |pair: &[LayerCell]| {
        let between = edges.iter().filter(|e| [e.0, e.1] == *pair);
        between.map(|e| e.2).min()
    };
    path.windows(2).map(step).sum()
}

fn costs(layers: u16, cost: impl Fn(LayerCell) -> u32) -> Costs {
    let mut costs = Costs::new();
    for (layer, x) in (0..layers).flat_map(|l| (0..SIDE).map(move |x| (l, x))) {
        for z in 0..SIDE {
            let at = LayerCell::new(LayerId(layer), CellPos::new(x, z));
            costs.insert(at, cost(at));
        }
    }
    costs
}

fn open_grid() -> NavGrid {
    let side = SIDE.unsigned_abs();
    NavGrid::new(CellPos::new(0, 0), side, side, 1.0, TileCost(10))
}

fn near() -> impl Strategy<Value = Vec2> {
    [-20.0_f32..20.0, -20.0_f32..20.0].prop_map(Vec2::from)
}

fn agent() -> impl Strategy<Value = SteerAgent> {
    let size = (0.0_f32..2.0, 0.0_f32..10.0);
    (0_u64..4, near(), near(), near(), size).prop_map(
        |(id, pos, vel, goal, (radius, max_speed))| SteerAgent {
            id,
            pos,
            vel,
            goal,
            radius,
            max_speed,
        },
    )
}

fn obstacle() -> impl Strategy<Value = Obstacle> {
    (near(), 0.0_f32..4.0).prop_map(|(center, radius)| Obstacle { center, radius })
}

fn params() -> impl Strategy<Value = SteerParams> {
    let any_float = || proptest::num::f32::ANY;
    [
        any_float(),
        any_float(),
        any_float(),
        any_float(),
        any_float(),
        any_float(),
    ]
    .prop_map(|[a, b, c, d, e, f]| SteerParams {
        separation_radius: a,
        separation_weight: b,
        obstacle_margin: c,
        obstacle_weight: d,
        arrival_radius: e,
        blend_rate: f,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
enum Part {
    Empty,
    Text(String),
    Numbers(Vec<u8>),
    Maybe { first: Option<u8>, rest: Option<u8> },
}

fn part() -> impl Strategy<Value = Part> {
    let small = || proptest::option::of(0_u8..2);
    prop_oneof![
        Just(Part::Empty),
        "[ab]{0,2}".prop_map(Part::Text),
        vec(0_u8..2, 0..3).prop_map(Part::Numbers),
        (small(), small()).prop_map(|(first, rest)| Part::Maybe { first, rest }),
    ]
}

fn bytes(parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::new();
    canonical(parts, &mut out).unwrap();
    out
}

proptest! {
    #[test]
    fn a_crowd_stays_finite_and_under_its_speed_whatever_the_params(
        agents in vec(agent(), 1..8),
        obstacles in vec(obstacle(), 0..4),
        params in params(),
        dt in 0.0_f32..0.5,
    ) {
        let next = step_crowd(&agents, &obstacles, params, dt);
        prop_assert_eq!(next.len(), agents.len());
        for (agent, (pos, vel)) in agents.iter().zip(next) {
            prop_assert!(pos.is_finite() && vel.is_finite(), "{} {}", pos, vel);
            prop_assert!(vel.length() <= agent.max_speed * 1.0001 + f32::EPSILON, "{}", vel);
        }
    }

    #[test]
    fn a_log_of_any_text_reads_back_as_written(
        seed: u64,
        sim: u32,
        cmds in prop::collection::btree_map((any::<u64>(), any::<u32>()), any::<String>(), 0..8),
    ) {
        let header = LogHeader { format: FORMAT, sim, setup: seed };
        let entries: Vec<Stamped<String>> = cmds
            .into_iter()
            .map(|((tick, seq), cmd)| Stamped { tick: Tick(tick), seq, cmd })
            .collect();
        let mut text = serde_json::to_string(&header).unwrap();
        for entry in &entries {
            text.push('\n');
            text.push_str(&serde_json::to_string(entry).unwrap());
        }
        prop_assert_eq!(InputLog::parse(&text, sim), Ok(InputLog { header, entries }));
    }

    #[test]
    fn canonical_bytes_are_equal_only_for_equal_values(
        values in vec(vec(part(), 0..3), 64),
    ) {
        let mut seen = BTreeMap::new();
        for value in &values {
            let first = *seen.entry(bytes(value)).or_insert(value);
            prop_assert_eq!(first, value);
        }
    }

    #[test]
    fn a_stream_saved_after_any_draws_resumes_with_the_same_numbers_in_range(
        seed: u64,
        bounds in vec(prop_oneof![0_u32..8, any::<u32>()], 1..32),
        cut: prop::sample::Index,
    ) {
        let name = StreamName("props");
        let mut straight = Streams::new(Seed(seed));
        let mut resumed = straight.clone();
        let cut = cut.index(bounds.len());
        for (i, &n) in bounds.iter().enumerate() {
            if i == cut {
                let saved = serde_json::to_string(&resumed).unwrap();
                resumed = serde_json::from_str(&saved).unwrap();
            }
            let drawn = straight.of(name).below(n);
            prop_assert!(drawn < n || (n, drawn) == (0, 0), "{} of {}", drawn, n);
            prop_assert_eq!(resumed.of(name).below(n), drawn);
        }
        prop_assert_eq!(resumed, straight);
    }

    #[test]
    fn prop_a_grid_route_is_a_cheapest_one_or_there_is_none(
        tiles in tiles(),
        start in cell(1),
        goal in cell(1),
    ) {
        let mut grid = open_grid();
        let tile = |at: LayerCell| tiles[usize::try_from(at.cell.z * SIDE + at.cell.x).unwrap()];
        let costs = costs(1, |at| tile(at).into());
        for at in costs.keys() {
            grid.set_cost(at.cell, TileCost(tile(*at)));
        }
        let edges = edges(&costs, &[]);
        let best = cheapest(&edges, start).get(&goal).copied();
        let expected = best.filter(|_| costs[&start] > 0);
        let route = grid.find_path(start.cell, goal.cell);
        let lift = |cell: &CellPos| LayerCell::new(start.layer, *cell);
        let route: Option<Vec<_>> = route.map(|cells| cells.iter().map(lift).collect());
        if let Some(cells) = &route {
            prop_assert_eq!((cells.first(), cells.last()), (Some(&start), Some(&goal)));
        }
        prop_assert_eq!(route.map(|cells| price(&edges, &cells)), expected.map(Some));
    }

    #[test]
    fn prop_layered_routes_stay_cheapest_after_any_history_of_calls(
        calls in vec(call(), 0..40),
        ends in vec((cell(2), cell(2)), 1..4),
        budget in 0..200_u32,
    ) {
        let mut nav = LayeredNav::default();
        for height in [0.0, 3.0] {
            prop_assert!(nav.add_layer(open_grid(), height).is_some());
        }
        let mut costs = costs(2, |_| 10);
        let mut links: BTreeMap<LinkId, NavLink> = BTreeMap::new();
        let mut added = 0;
        for call in calls {
            match call {
                Call::Cost(at, cost) => {
                    nav.set_cost(at, TileCost(cost));
                    costs.insert(at, cost.into());
                }
                Call::Link(link) => {
                    prop_assert_eq!(nav.add_link(link), Some(LinkId(added)));
                    links.insert(LinkId(added), link);
                    added += 1;
                }
                Call::Remove(id) => {
                    prop_assert_eq!(nav.remove_link(LinkId(id)), links.remove(&LinkId(id)));
                }
                Call::Open(id, open) => {
                    let link = links.get_mut(&LinkId(id));
                    let known = link.map(|link| link.open = open).is_some();
                    prop_assert_eq!(nav.set_open(LinkId(id), open), known);
                }
            }
        }
        prop_assert!(nav.links().eq(links.iter().map(|(&id, link)| (id, link))));
        let links: Vec<NavLink> = links.into_values().collect();
        let edges = edges(&costs, &links);
        for (start, goal) in ends {
            let mut best = cheapest(&edges, start);
            best.retain(|_, _| costs[&start] > 0);
            let route = nav.find_path(start, goal);
            let paid = route.map(|cells| price(&edges, &cells));
            prop_assert_eq!(paid, best.get(&goal).map(|&cost| Some(cost)));
            best.retain(|_, cost| *cost <= budget);
            let reach = nav.reachable(start, budget);
            for (&at, &cost) in &best {
                let path = reach.path_to(at).unwrap();
                prop_assert_eq!((path[0], path[path.len() - 1]), (start, at));
                prop_assert_eq!(price(&edges, &path), Some(cost));
            }
            prop_assert!(reach.cells().eq(best));
        }
    }

    #[test]
    fn prop_a_stream_draws_the_same_however_the_others_are_used(
        seed: u64,
        draws in vec((0..NAMES.len(), any::<bool>()), 0..64),
    ) {
        let mut together = Streams::new(Seed(seed));
        let mut alone = NAMES.map(|name| Streams::new(Seed(seed)).of(StreamName(name)).clone());
        for (who, saved) in draws {
            if saved {
                let text = serde_json::to_string(&together).unwrap();
                together = serde_json::from_str(&text).unwrap();
            }
            let drawn = together.of(StreamName(NAMES[who])).bits();
            prop_assert_eq!(drawn, alone[who].bits());
        }
    }
}

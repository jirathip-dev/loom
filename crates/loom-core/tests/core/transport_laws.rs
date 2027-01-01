use std::collections::BTreeMap;

use glam::Vec2;
use loom_core::{
    DispatchQueue, HaulOrder, HaulOrderId, HaulState, LinkKind, NodeId, ReservationId, ResourceId,
    Route, SiteId, TransportNetwork,
};
use proptest::prelude::*;

use crate::cases::Cases;
use crate::search_laws::model_route;
use crate::shared::{cheapest, issue};

const KINDS: [LinkKind; 2] = [LinkKind(0), LinkKind(3)];
const SPEEDS: [f32; 4] = [0.5, 1.0, 2.0, 4.0];

struct Map {
    net: TransportNetwork,
    at: BTreeMap<NodeId, u16>,
    ids: Vec<NodeId>,
    links: Vec<(NodeId, NodeId, LinkKind, u32)>,
}

fn map(cases: &mut Cases) -> Map {
    let mut net = TransportNetwork::default();
    let mut at = BTreeMap::new();
    for i in 0..2 + cases.below(7) {
        let (id, x) = (NodeId(u32::from(i * 5 % 11)), cases.below(6));
        net.add_node(id, Vec2::new(f32::from(x), 2.0));
        at.insert(id, x);
    }
    let ids: Vec<NodeId> = at.keys().copied().collect();
    let mut links = Vec::new();
    for _ in 0..cases.below(14) {
        let (a, b) = (cases.pick(&ids), cases.pick(&ids));
        let (kind, speed) = (cases.pick(&KINDS), usize::from(cases.below(4)));
        net.connect_both(a, b, kind, SPEEDS[speed]);
        let cost = (u32::from(at[&a].abs_diff(at[&b])) * [200, 100, 50, 25][speed]).max(1);
        links.push((a, b, kind, cost));
        links.push((b, a, kind, cost));
    }
    Map {
        net,
        at,
        ids,
        links,
    }
}

fn reached(map: &Map, start: NodeId, allowed: &[LinkKind]) -> BTreeMap<NodeId, u32> {
    let links = map.links.iter().filter(|link| allowed.contains(&link.2));
    let links: Vec<_> = links.map(|link| (link.0, link.1, link.3)).collect();
    cheapest(&links, start)
}

fn first_way(
    map: &Map,
    best: &BTreeMap<NodeId, u32>,
    goal: NodeId,
    allowed: &[LinkKind],
) -> Vec<NodeId> {
    let mut nodes = vec![goal];
    let mut at = goal;
    while best[&at] > 0 {
        let steps = map.links.iter().filter(|(from, to, kind, cost)| {
            *to == at
                && allowed.contains(kind)
                && best.get(from).is_some_and(|c| c + cost == best[&at])
        });
        at = steps.map(|(from, ..)| (best[from], *from)).min().unwrap().1;
        nodes.push(at);
    }
    nodes.reverse();
    nodes
}

fn routes_are_cheapest(seed: u64) -> usize {
    let mut cases = Cases::new(seed);
    let map = map(&mut cases);
    let allowed = cases.pick(&[&KINDS[..], &KINDS[..1], &KINDS[1..], &[]]);
    let mut found = 0;
    for &start in &map.ids {
        let best = reached(&map, start, allowed);
        for &goal in &map.ids {
            let route = map.net.route(start, goal, |k| allowed.contains(&k));
            let Some(route) = route else {
                assert!(!best.contains_key(&goal), "seed {seed}: a way was missed");
                continue;
            };
            assert_eq!(Some(&route.total_cost), best.get(&goal), "seed {seed}");
            assert_eq!(route.nodes, first_way(&map, &best, goal, allowed));
            let old = model_route(
                [start, goal],
                usize::MAX,
                |_| 0,
                |at| {
                    let links = map.links.iter().filter(move |link| link.0 == at);
                    let links = links.filter(|link| allowed.contains(&link.2));
                    links.map(|link| (link.1, link.3))
                },
            );
            assert_eq!(old, Ok(Some((route.nodes.clone(), route.total_cost))));
            let place = |node| Vec2::new(f32::from(map.at[node]), 2.0);
            let places: Vec<Vec2> = route.nodes.iter().map(place).collect();
            assert_eq!(map.net.waypoints(&route), places);
            found += usize::from(route.nodes.len() > 2);
        }
    }
    found
}

#[test]
fn a_route_is_a_cheapest_one_and_ties_go_to_the_nearest_then_lowest_node() {
    let found: usize = (0..400).map(routes_are_cheapest).sum();
    assert!(found > 1000, "{found} routes of three nodes or more");
}

#[test]
fn bug_164_a_route_is_found_exactly_when_links_join_the_ends_at_any_cost() {
    for seed in 0..200 {
        let mut cases = Cases::new(seed);
        let mut map = map(&mut cases);
        for &id in &map.ids {
            let x = f32::from(cases.below(9)) * cases.pick(&[1.0, 1e6, 1e8, 1e30]);
            map.net.add_node(id, Vec2::new(x, 0.0));
        }
        for &start in &map.ids {
            let joined = reached(&map, start, &KINDS);
            for &goal in &map.ids {
                let route = map.net.route(start, goal, |_| true);
                assert_eq!(route.is_some(), joined.contains_key(&goal), "seed {seed}");
                let nodes = route.map_or_default(|r| r.nodes);
                assert!(nodes.windows(2).all(|pair| {
                    let link = |l: &(NodeId, NodeId, LinkKind, u32)| [l.0, l.1] == *pair;
                    map.links.iter().any(link)
                }));
            }
        }
    }
}

#[test]
fn bug_164_a_route_whose_cost_saturates_is_still_found() {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(1e7, 0.0));
    net.add_node(NodeId(3), Vec2::new(2e7, 0.0));
    net.connect_both(NodeId(1), NodeId(2), KINDS[0], 0.05);
    net.connect_both(NodeId(2), NodeId(3), KINDS[0], 0.05);
    let route = net.route(NodeId(1), NodeId(3), |_| true);
    assert_eq!(
        route.as_ref().map(|r| r.nodes.clone()),
        Some(vec![NodeId(1), NodeId(2), NodeId(3)])
    );
    assert_eq!(route.map(|r| r.total_cost), Some(u32::MAX));
}

fn pair_cost(distance: f32, speed: f32) -> Option<u32> {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(-1.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(-1.0, distance));
    net.connect_both(NodeId(1), NodeId(2), KINDS[0], speed);
    let there = net.route(NodeId(1), NodeId(2), |_| true)?.total_cost;
    let back = net.route(NodeId(2), NodeId(1), |_| true)?.total_cost;
    assert_eq!(there, back);
    Some(there)
}

#[test]
fn a_link_costs_its_length_over_its_usable_speed_in_hundredths() {
    for unusable in [0.0, -0.0, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(pair_cost(10.0, unusable), Some(1000), "speed {unusable}");
    }
    for slow in [f32::MIN_POSITIVE, 0.01, 0.05] {
        assert_eq!(pair_cost(10.0, slow), Some(20_000), "speed {slow}");
    }
    for (distance, speed, cost) in [
        (10.0, 0.1, 10_000),
        (10.0, 4.0, 250),
        (0.014, 1.0, 1),
        (0.016, 1.0, 2),
        (0.0, 1.0, 1),
        (7.0, f32::MAX, 1),
        (f32::MAX, 0.05, 4_294_967_040),
    ] {
        assert_eq!(pair_cost(distance, speed), Some(cost), "{distance}/{speed}");
    }
}

#[test]
fn a_node_that_was_never_added_has_no_place_and_no_route() {
    let mut net = TransportNetwork::default();
    let (known, unknown) = (NodeId(1), NodeId(2));
    net.add_node(known, Vec2::new(3.0, -4.0));
    net.connect_both(known, unknown, KINDS[0], 1.0);
    let both = Route {
        nodes: vec![known, unknown],
        total_cost: 0,
    };
    assert_eq!(net.waypoints(&both), [Vec2::new(3.0, -4.0)]);
    for (start, goal) in [(known, unknown), (unknown, known), (unknown, unknown)] {
        assert_eq!(net.route(start, goal, |_| true), None);
    }
}

#[derive(Default)]
struct Orders {
    queue: DispatchQueue,
    model: BTreeMap<HaulOrderId, HaulOrder>,
    issued: Vec<HaulOrderId>,
}

fn ended(order: &HaulOrder) -> bool {
    matches!(order.state, HaulState::Delivered | HaulState::Cancelled)
}

impl Orders {
    fn enqueue(&mut self, cases: &mut Cases) {
        let (from, to) = (SiteId(cases.below(3).into()), SiteId(cases.below(3).into()));
        let (resource, amount) = (ResourceId(cases.below(4)), u32::from(cases.below(9)));
        let priority = cases.pick(&[0, 1, 1, 200]);
        let id = self.queue.enqueue(from, to, resource, amount, priority);
        issue(&mut self.issued, id);
        let order = HaulOrder {
            id,
            from,
            to,
            resource,
            amount,
            priority,
            take_reservation: None,
            put_reservation: None,
            state: HaulState::Open,
        };
        self.model.insert(id, order);
    }

    fn claim(&mut self, carrier: u64) {
        let open = self
            .model
            .values_mut()
            .filter(|o| o.state == HaulState::Open);
        let due = open.min_by_key(|o| (u8::MAX - o.priority, o.id));
        let expected = due.map(|order| {
            order.state = HaulState::Claimed { carrier };
            order.id
        });
        assert_eq!(self.queue.claim_next(carrier), expected);
    }

    fn carry(&mut self, id: HaulOrderId, carrier: u64) {
        let edit = |order: &mut HaulOrder| {
            order.state = HaulState::Carrying { carrier };
            order.take_reservation = Some(ReservationId(carrier));
        };
        let known = self.queue.get_mut(id).map(edit);
        assert_eq!(known, self.model.get_mut(&id).map(edit));
    }

    fn end(&mut self, id: HaulOrderId, state: HaulState) {
        let live = self.model.get_mut(&id).filter(|o| !ended(o));
        let expected = live.map(|order| order.state = state).is_some();
        let done = if state == HaulState::Delivered {
            self.queue.complete(id)
        } else {
            self.queue.cancel(id)
        };
        assert_eq!(done, expected);
    }

    fn release(&mut self, carrier: u64) {
        let held = [
            HaulState::Claimed { carrier },
            HaulState::Carrying { carrier },
        ];
        let orders = self.model.values_mut();
        let mut reopened = 0;
        for order in orders.filter(|order| held.contains(&order.state)) {
            order.state = HaulState::Open;
            reopened += 1;
        }
        assert_eq!(self.queue.release_carrier(carrier), reopened);
    }

    fn step(&mut self, cases: &mut Cases) {
        let carrier = u64::from(cases.below(3));
        let unknown = HaulOrderId(999);
        let id = if cases.below(8) == 0 || self.issued.is_empty() {
            unknown
        } else {
            cases.pick(&self.issued)
        };
        match cases.below(12) {
            0..=3 => self.enqueue(cases),
            4..=6 => self.claim(carrier),
            7 => self.carry(id, carrier),
            8 => self.end(id, HaulState::Delivered),
            9 => self.end(id, HaulState::Cancelled),
            10 => self.release(carrier),
            _ => {
                let before = self.model.len();
                self.model.retain(|_, o| !ended(o));
                assert_eq!(self.queue.prune_ended(), before - self.model.len());
            }
        }
        for id in self.issued.iter().chain([&unknown]) {
            assert_eq!(self.queue.get(*id), self.model.get(id));
        }
    }
}

proptest! {
    #[test]
    fn prop_a_dispatch_queue_agrees_with_its_model_after_every_call(seed: u64, calls in 0..96) {
        let mut cases = Cases::new(seed);
        let mut orders = Orders::default();
        for _ in 0..calls {
            orders.step(&mut cases);
        }
    }

    #[test]
    fn prop_a_route_is_a_cheapest_one_and_ties_go_to_the_nearest_then_lowest_node(seed: u64) {
        routes_are_cheapest(seed);
    }
}

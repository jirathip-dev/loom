use glam::Vec2;
use loom_core::{DispatchQueue, HaulState, LinkKind, NodeId, ResourceId, SiteId, TransportNetwork};

const SLOW: LinkKind = LinkKind(0);
const FAST: LinkKind = LinkKind(1);

fn triangle() -> TransportNetwork {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(10.0, 0.0));
    net.add_node(NodeId(3), Vec2::new(5.0, 4.0));
    net.connect_both(NodeId(1), NodeId(2), SLOW, 1.0);
    net.connect_both(NodeId(1), NodeId(3), FAST, 4.0);
    net.connect_both(NodeId(3), NodeId(2), FAST, 4.0);
    net
}

#[test]
fn the_faster_mode_wins_and_a_mode_filter_is_honoured() {
    let net = triangle();
    let fast = net.route(NodeId(1), NodeId(2), |_| true).map(|r| r.nodes);
    assert_eq!(fast, Some(vec![NodeId(1), NodeId(3), NodeId(2)]));
    let slow = net
        .route(NodeId(1), NodeId(2), |k| k == SLOW)
        .map(|r| r.nodes);
    assert_eq!(slow, Some(vec![NodeId(1), NodeId(2)]));
    let back = net.route(NodeId(2), NodeId(1), |_| true).map(|r| r.nodes);
    assert_eq!(back, Some(vec![NodeId(2), NodeId(3), NodeId(1)]));
}

#[test]
fn a_node_with_no_allowed_link_is_unreachable() {
    let mut net = triangle();
    net.add_node(NodeId(4), Vec2::new(20.0, 0.0));
    assert!(
        net.route(NodeId(1), NodeId(4), |_| true).is_none(),
        "island node"
    );
    assert!(
        net.route(NodeId(1), NodeId(9), |_| true).is_none(),
        "unknown node"
    );
    assert!(
        net.route(NodeId(1), NodeId(2), |_| false).is_none(),
        "no mode allowed"
    );
    net.connect_both(NodeId(2), NodeId(4), SLOW, 1.0);
    let joined = net.route(NodeId(1), NodeId(4), |_| true).map(|r| r.nodes);
    assert_eq!(
        joined,
        Some(vec![NodeId(1), NodeId(3), NodeId(2), NodeId(4)])
    );
    let route = net.route(NodeId(3), NodeId(3), |_| false);
    assert_eq!(
        route.map(|r| (r.nodes, r.total_cost)),
        Some((vec![NodeId(3)], 0))
    );
}

#[test]
fn equal_cost_routes_choose_the_same_way_every_time() {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(5.0, 5.0));
    net.add_node(NodeId(3), Vec2::new(5.0, -5.0));
    net.add_node(NodeId(4), Vec2::new(10.0, 0.0));
    for mid in [NodeId(3), NodeId(2)] {
        net.connect_both(NodeId(1), mid, SLOW, 1.0);
        net.connect_both(mid, NodeId(4), SLOW, 1.0);
    }
    let first = net.route(NodeId(1), NodeId(4), |_| true);
    assert!(first.is_some());
    for _ in 0..8 {
        assert_eq!(net.clone().route(NodeId(1), NodeId(4), |_| true), first);
    }
    let waypoints = first.map_or_default(|r| net.waypoints(&r));
    assert_eq!(waypoints.len(), 3);
}

#[test]
fn orders_are_claimed_by_priority_then_first_in() {
    let mut q = DispatchQueue::default();
    let low = q.enqueue(SiteId(1), SiteId(2), ResourceId(1), 2, 1);
    let high_a = q.enqueue(SiteId(1), SiteId(3), ResourceId(2), 1, 9);
    let high_b = q.enqueue(SiteId(1), SiteId(4), ResourceId(2), 1, 9);
    assert_eq!(q.claim_next(100), Some(high_a));
    assert_eq!(q.claim_next(101), Some(high_b));
    assert_eq!(q.claim_next(102), Some(low));
    assert_eq!(q.claim_next(103), None);
}

#[test]
fn a_released_carrier_reopens_its_order_and_a_finished_order_stays_finished() {
    let mut q = DispatchQueue::default();
    let a = q.enqueue(SiteId(1), SiteId(2), ResourceId(1), 1, 0);
    let b = q.enqueue(SiteId(1), SiteId(2), ResourceId(1), 1, 0);
    assert_eq!(q.claim_next(7), Some(a));
    assert_eq!(q.release_carrier(7), 1);
    assert_eq!(q.get(a).map(|o| o.state), Some(HaulState::Open));

    assert!(q.cancel(a));
    assert!(!q.complete(a), "a cancelled order is not delivered");
    assert_eq!(q.get(a).map(|o| o.state), Some(HaulState::Cancelled));
    assert_eq!(
        q.claim_next(8),
        Some(b),
        "a cancelled order is never claimed"
    );
    assert!(q.complete(b));
    assert!(!q.cancel(b), "a delivered order is not cancelled");
    assert_eq!(q.get(b).map(|o| o.state), Some(HaulState::Delivered));
    assert!(!q.complete(loom_core::HaulOrderId(99)));

    let c = q.enqueue(SiteId(1), SiteId(2), ResourceId(1), 1, 0);
    assert_eq!(q.claim_next(9), Some(c));
    if let Some(order) = q.get_mut(c) {
        order.state = HaulState::Carrying { carrier: 9 };
    }
    assert_eq!(q.release_carrier(9), 1);
    assert_eq!(q.get(c).map(|o| o.state), Some(HaulState::Open));
    assert_eq!(q.prune_ended(), 2);
    assert!(q.get(a).is_none());
    assert!(q.get(b).is_none());
    assert!(q.get(c).is_some());
}

#[test]
fn a_long_slow_link_costs_its_full_time_and_loses_to_a_faster_detour() {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(1000.0, 0.0));
    net.add_node(NodeId(3), Vec2::new(500.0, 10.0));
    net.connect_both(NodeId(1), NodeId(2), SLOW, 0.1);
    net.connect_both(NodeId(1), NodeId(3), FAST, 1.0);
    net.connect_both(NodeId(3), NodeId(2), FAST, 1.0);
    let route = net.route(NodeId(1), NodeId(2), |_| true);
    assert_eq!(
        route.as_ref().map(|r| r.nodes.clone()),
        Some(vec![NodeId(1), NodeId(3), NodeId(2)])
    );
    let direct = net
        .route(NodeId(1), NodeId(2), |k| k == SLOW)
        .map(|r| r.total_cost);
    assert_eq!(direct, Some(1_000_000));
}

#[test]
fn a_very_slow_link_stays_slow() {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(10.0, 0.0));
    net.add_node(NodeId(3), Vec2::new(5.0, 1.0));
    net.connect_both(NodeId(1), NodeId(2), SLOW, 0.01);
    net.connect_both(NodeId(1), NodeId(3), FAST, 0.5);
    net.connect_both(NodeId(3), NodeId(2), FAST, 0.5);
    let route = net.route(NodeId(1), NodeId(2), |_| true).map(|r| r.nodes);
    assert_eq!(route, Some(vec![NodeId(1), NodeId(3), NodeId(2)]));
    let direct = net
        .route(NodeId(1), NodeId(2), |k| k == SLOW)
        .map(|r| r.total_cost);
    assert_eq!(direct, Some(20_000), "0.01 counts as the floor 0.05");
}

#[test]
fn bug_164_a_route_whose_cost_saturates_is_still_found() {
    let mut net = TransportNetwork::default();
    net.add_node(NodeId(1), Vec2::new(0.0, 0.0));
    net.add_node(NodeId(2), Vec2::new(1e7, 0.0));
    net.add_node(NodeId(3), Vec2::new(2e7, 0.0));
    net.connect_both(NodeId(1), NodeId(2), SLOW, 0.05);
    net.connect_both(NodeId(2), NodeId(3), SLOW, 0.05);
    let route = net.route(NodeId(1), NodeId(3), |_| true);
    assert_eq!(
        route.as_ref().map(|r| r.nodes.clone()),
        Some(vec![NodeId(1), NodeId(2), NodeId(3)])
    );
    assert_eq!(route.map(|r| r.total_cost), Some(u32::MAX));
}

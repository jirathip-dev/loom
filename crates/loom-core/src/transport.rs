use std::collections::{BTreeMap, BTreeSet};

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::economy::{ReservationId, ResourceId, SiteId};

pub(crate) const MIN_SPEED: f32 = 0.05;
pub(crate) const MAX_EDGE_COST: f32 = 4_294_967_040.0;

/// Identifier for a junction or depot in a transport network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(pub u32);

/// Mode of travel along a transport link; the caller gives each of its modes a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LinkKind(pub u16);

/// Directed connection between two nodes with a travel-time speed multiplier.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransportLink {
    pub from: NodeId,
    pub to: NodeId,
    pub kind: LinkKind,
    pub speed_factor: f32,
}

/// Computed route across a transport network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub nodes: Vec<NodeId>,
    pub total_cost: u32,
}

/// Multi-modal graph of nodes and directed links, routed by travel time over the modes a caller allows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TransportNetwork {
    nodes: BTreeMap<NodeId, Vec2>,
    pub(crate) links: Vec<TransportLink>,
}

impl TransportNetwork {
    pub fn add_node(&mut self, id: NodeId, pos: Vec2) {
        self.nodes.insert(id, pos);
    }

    #[must_use]
    pub fn position(&self, id: NodeId) -> Option<Vec2> {
        self.nodes.get(&id).copied()
    }

    /// Links `a` and `b` both ways; a speed below 0.05 counts as 0.05, one not positive and finite as 1.
    pub fn connect_both(&mut self, a: NodeId, b: NodeId, kind: LinkKind, speed_factor: f32) {
        let speed_factor = if speed_factor.is_finite() && speed_factor > 0.0 {
            speed_factor.max(MIN_SPEED)
        } else {
            1.0
        };
        self.links.push(TransportLink {
            from: a,
            to: b,
            kind,
            speed_factor,
        });
        self.links.push(TransportLink {
            from: b,
            to: a,
            kind,
            speed_factor,
        });
    }

    /// Shortest travel-time route using only links accepted by `allowed`.
    #[must_use]
    pub fn route(
        &self,
        start: NodeId,
        goal: NodeId,
        allowed: impl Fn(LinkKind) -> bool,
    ) -> Option<Route> {
        if !self.nodes.contains_key(&start) || !self.nodes.contains_key(&goal) {
            return None;
        }
        if start == goal {
            return Some(Route {
                nodes: vec![start],
                total_cost: 0,
            });
        }
        let mut best = BTreeMap::new();
        let mut prev = BTreeMap::new();
        let mut queue = BTreeSet::new();
        best.insert(start, 0_u32);
        queue.insert((0_u32, start));

        while let Some((cost, current)) = queue.pop_first() {
            if current == goal {
                let mut nodes = vec![goal];
                let mut cur = goal;
                while let Some(&p) = prev.get(&cur) {
                    cur = p;
                    nodes.push(cur);
                }
                nodes.reverse();
                return Some(Route {
                    nodes,
                    total_cost: cost,
                });
            }
            if cost > best.get(&current).copied().unwrap_or(u32::MAX) {
                continue;
            }
            for link in self
                .links
                .iter()
                .filter(|l| l.from == current && allowed(l.kind))
            {
                let (Some(&a), Some(&b)) = (self.nodes.get(&link.from), self.nodes.get(&link.to))
                else {
                    continue;
                };
                let step = edge_cost(a.distance(b), link.speed_factor);
                let next_cost = cost.saturating_add(step);
                if best.get(&link.to).is_none_or(|&seen| next_cost < seen) {
                    best.insert(link.to, next_cost);
                    prev.insert(link.to, current);
                    queue.insert((next_cost, link.to));
                }
            }
        }
        None
    }

    /// Converts a node route into world XZ waypoints.
    #[must_use]
    pub fn waypoints(&self, route: &Route) -> Vec<Vec2> {
        route
            .nodes
            .iter()
            .filter_map(|id| self.nodes.get(id).copied())
            .collect()
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a non-negative travel cost in hundredths of distance over speed, clamped into u32"
)]
pub(crate) fn edge_cost(distance: f32, speed_factor: f32) -> u32 {
    let raw = (distance.max(0.0) / speed_factor.max(MIN_SPEED) * 100.0).round();
    raw.clamp(1.0, MAX_EDGE_COST) as u32
}

/// Unique identifier for a hauling order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HaulOrderId(pub u64);

/// Lifecycle state of a hauling order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HaulState {
    Open,
    Claimed { carrier: u64 },
    Carrying { carrier: u64 },
    Delivered,
    Cancelled,
}

/// One transport order moving `amount` of `resource` from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaulOrder {
    pub id: HaulOrderId,
    pub from: SiteId,
    pub to: SiteId,
    pub resource: ResourceId,
    pub amount: u32,
    pub priority: u8,
    pub take_reservation: Option<ReservationId>,
    pub put_reservation: Option<ReservationId>,
    pub state: HaulState,
}

/// Deterministic priority queue for assigning open hauling orders to idle carriers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchQueue {
    next: u64,
    orders: BTreeMap<HaulOrderId, HaulOrder>,
}

impl HaulOrder {
    pub(crate) fn finish(&mut self, end: HaulState) -> bool {
        let live = !matches!(self.state, HaulState::Delivered | HaulState::Cancelled);
        if live {
            self.state = end;
        }
        live
    }

    pub(crate) fn release(&mut self, carrier: u64) -> bool {
        let held = matches!(
            self.state,
            HaulState::Claimed { carrier: c } | HaulState::Carrying { carrier: c } if c == carrier
        );
        if held {
            self.state = HaulState::Open;
        }
        held
    }
}

pub(crate) fn first_due<'a>(orders: impl Iterator<Item = &'a HaulOrder>) -> Option<HaulOrderId> {
    orders
        .filter(|o| o.state == HaulState::Open)
        .max_by(|a, b| a.priority.cmp(&b.priority).then_with(|| b.id.cmp(&a.id)))
        .map(|o| o.id)
}

impl DispatchQueue {
    pub fn enqueue(
        &mut self,
        from: SiteId,
        to: SiteId,
        resource: ResourceId,
        amount: u32,
        priority: u8,
    ) -> HaulOrderId {
        self.next = self.next.saturating_add(1);
        let id = HaulOrderId(self.next);
        self.orders.insert(
            id,
            HaulOrder {
                id,
                from,
                to,
                resource,
                amount,
                priority,
                take_reservation: None,
                put_reservation: None,
                state: HaulState::Open,
            },
        );
        id
    }

    /// Claims the highest-priority open order for `carrier`.
    pub fn claim_next(&mut self, carrier: u64) -> Option<HaulOrderId> {
        let best = first_due(self.orders.values())?;
        if let Some(order) = self.orders.get_mut(&best) {
            order.state = HaulState::Claimed { carrier };
        }
        Some(best)
    }

    #[must_use]
    pub fn get(&self, id: HaulOrderId) -> Option<&HaulOrder> {
        self.orders.get(&id)
    }

    pub fn get_mut(&mut self, id: HaulOrderId) -> Option<&mut HaulOrder> {
        self.orders.get_mut(&id)
    }

    /// Marks a live order delivered, kept as history; false if unknown, delivered or cancelled.
    pub fn complete(&mut self, id: HaulOrderId) -> bool {
        self.finish(id, HaulState::Delivered)
    }

    /// Cancels a live order, kept as history; its reservations are the caller's to release.
    pub fn cancel(&mut self, id: HaulOrderId) -> bool {
        self.finish(id, HaulState::Cancelled)
    }

    fn finish(&mut self, id: HaulOrderId, end: HaulState) -> bool {
        self.orders
            .get_mut(&id)
            .is_some_and(|order| order.finish(end))
    }

    /// Re-opens any claimed or carrying order held by `carrier` (for example if interrupted).
    pub fn release_carrier(&mut self, carrier: u64) -> usize {
        let mut released = 0;
        for order in self.orders.values_mut() {
            released += usize::from(order.release(carrier));
        }
        released
    }

    /// Removes delivered and cancelled orders from the queue, returning how many were dropped.
    pub fn prune_ended(&mut self) -> usize {
        let before = self.orders.len();
        self.orders
            .retain(|_, o| !matches!(o.state, HaulState::Delivered | HaulState::Cancelled));
        before.saturating_sub(self.orders.len())
    }
}

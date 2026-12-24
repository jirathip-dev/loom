use crate::economy::{fits, reserved};
use crate::nav::octile;
use crate::streams::{bits_to_unit, unit_below};
use crate::transport::{MAX_EDGE_COST, MIN_SPEED, edge_cost, first_due};
use crate::{
    CellPos, HaulOrder, HaulOrderId, HaulState, Inventory, LinkKind, NavGrid, NodeId, Recipe,
    Reservation, ReservationId, ReservationKind, ReservationLedger, ResourceId, SiteId, TileCost,
    TransportNetwork, Workstation,
};

const R0: ResourceId = ResourceId(0);
const R1: ResourceId = ResourceId(1);
const SITE: SiteId = SiteId(7);

fn some_stock() -> u32 {
    let amount: u32 = kani::any();
    kani::assume(amount > 0);
    amount
}

fn stocked(capacity: Option<u32>, a: u32, b: u32) -> Inventory {
    kani::assume(u64::from(a) + u64::from(b) <= u64::from(capacity.unwrap_or(u32::MAX)));
    let mut inv = Inventory {
        capacity,
        ..Inventory::default()
    };
    inv.stocks.insert(R0, a);
    inv.stocks.insert(R1, b);
    inv
}

#[kani::proof]
#[kani::unwind(4)]
fn inventory_add_accepts_only_what_fits() {
    let (a, b) = (some_stock(), some_stock());
    let capacity: Option<u32> = kani::any();
    let mut inv = stocked(capacity, a, b);
    let free = capacity.unwrap_or(u32::MAX) - a - b;
    assert_eq!(inv.free_space(), free);
    let amount: u32 = kani::any();
    let stored = inv.add(R0, amount);
    assert_eq!(stored, amount.min(free));
    assert_eq!(inv.count(R0), a + stored);
    assert_eq!(inv.count(R1), b);
    assert_eq!(inv.total(), a + b + stored);
    assert_eq!(inv.free_space(), free - stored);
}

#[kani::proof]
#[kani::unwind(4)]
fn inventory_take_gives_at_most_the_stock() {
    let (a, b) = (some_stock(), some_stock());
    let mut inv = stocked(None, a, b);
    let want: u32 = kani::any();
    let taken = inv.take(R0, want);
    assert_eq!(taken, a.min(want));
    assert_eq!(inv.count(R0), a - taken);
    assert_eq!(inv.count(R1), b);
    assert_eq!(inv.stocks().len(), if taken == a { 1 } else { 2 });
}

fn any_reservation() -> Reservation {
    Reservation {
        id: ReservationId(kani::any()),
        holder: kani::any(),
        site: SiteId(kani::any()),
        resource: ResourceId(kani::any()),
        amount: kani::any(),
        kind: if kani::any() {
            ReservationKind::Take
        } else {
            ReservationKind::Put
        },
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn ledger_grants_never_promise_more_than_there_is() {
    let active = [any_reservation(), any_reservation(), any_reservation()];
    let [first, second, new] = active;
    let counts =
        |r: &Reservation| r.site == new.site && r.resource == new.resource && r.kind == new.kind;
    let there: u32 = kani::any();
    let before = reserved([first, second].iter(), counts);
    let exact = [first, second]
        .map(|r| if counts(&r) { u64::from(r.amount) } else { 0 })
        .iter()
        .sum::<u64>();
    assert_eq!(u64::from(before), exact.min(u64::from(u32::MAX)));
    kani::assume(exact <= u64::from(there));
    let free = there.saturating_sub(before);
    let granted = fits(new.amount, free);
    assert_eq!(
        granted,
        new.amount > 0 && exact + u64::from(new.amount) <= u64::from(there)
    );
    if granted {
        assert!(reserved(active.iter(), counts) <= there);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn ledger_commits_a_reservation_exactly_once() {
    let (stock, held) = (some_stock(), some_stock());
    kani::assume(held <= stock);
    let mut inv = stocked(None, stock, 1);
    let mut ledger = ReservationLedger::default();
    let id = ledger.reserve_take(1, SITE, &inv, R0, held).unwrap();
    assert_eq!(ledger.available_to_take(SITE, &inv, R0), stock - held);
    assert_eq!(ledger.commit(id, &mut inv), held);
    assert_eq!(inv.count(R0), stock - held);
    assert_eq!(ledger.commit(id, &mut inv), 0);
    assert_eq!(inv.count(R0), stock - held);
    assert_eq!(ledger.active_count(), 0);
}

#[kani::proof]
#[kani::unwind(4)]
fn ledger_release_holder_drops_only_that_holder() {
    let holders: [u64; 2] = [kani::any(), kani::any()];
    let gone: u64 = kani::any();
    let room = Inventory::unbounded();
    let mut ledger = ReservationLedger::default();
    for holder in holders {
        assert!(ledger.reserve_put(holder, SITE, &room, R0, 1).is_some());
    }
    let dropped = holders.iter().filter(|&&holder| holder == gone).count();
    assert_eq!(ledger.release_holder(gone), dropped);
    assert_eq!(ledger.active_count(), 2 - dropped);
}

fn one_to_one(need: u32, make: u32, work_ticks: u32) -> Recipe {
    Recipe {
        inputs: vec![(R0, need)],
        outputs: vec![(R1, make)],
        work_ticks,
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn workstation_starts_only_with_every_input_and_room() {
    let (stock, need, make, ticks) = (some_stock(), some_stock(), some_stock(), some_stock());
    let output_cap: u32 = kani::any();
    let mut station = Workstation::new(u32::MAX, output_cap);
    station.input = stocked(None, stock, 1);
    let work: u32 = kani::any();
    kani::assume(work < ticks);
    assert!(!station.step(&one_to_one(need, make, ticks), work));
    let started = stock >= need && output_cap >= make;
    assert_eq!(station.working, started);
    assert_eq!(station.progress, if started { work } else { 0 });
    let used = if started { need } else { 0 };
    assert_eq!(station.input.count(R0), stock - used);
    assert!(station.output.stocks().is_empty());
    assert_eq!(station.completed, 0);
}

#[kani::proof]
#[kani::unwind(4)]
fn workstation_finishes_once_and_makes_the_outputs() {
    let make = some_stock();
    let (ticks, progress, work): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let output_cap: u32 = kani::any();
    let stored = some_stock();
    let mut station = Workstation::new(u32::MAX, output_cap);
    station.output = stocked(Some(output_cap), 1, stored);
    station.working = true;
    station.progress = progress;
    let done = station.step(&one_to_one(1, make, ticks), work);
    let worked = progress.saturating_add(work);
    assert_eq!(
        done,
        worked >= ticks.max(1) && output_cap - 1 - stored >= make
    );
    assert_eq!(station.working, !done);
    assert_eq!(station.progress, if done { 0 } else { worked });
    assert_eq!(station.completed, u64::from(done));
    let made = if done { make } else { 0 };
    assert_eq!(station.output.count(R1), stored + made);
}

fn any_order(id: u64) -> HaulOrder {
    let carrier = kani::any();
    let state = match kani::any::<u8>() % 5 {
        0 => HaulState::Open,
        1 => HaulState::Claimed { carrier },
        2 => HaulState::Carrying { carrier },
        3 => HaulState::Delivered,
        _ => HaulState::Cancelled,
    };
    HaulOrder {
        id: HaulOrderId(id),
        from: SiteId(1),
        to: SiteId(2),
        resource: R0,
        amount: 1,
        priority: kani::any(),
        take_reservation: None,
        put_reservation: None,
        state,
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn dispatch_claims_the_highest_priority_oldest_first() {
    let orders = [any_order(1), any_order(2), any_order(3)];
    let open = |o: &&HaulOrder| o.state == HaulState::Open;
    let Some(best) = first_due(orders.iter()) else {
        assert!(!orders.iter().any(|o| open(&o)));
        return;
    };
    let best = orders.iter().find(|o| o.id == best).unwrap();
    assert!(open(&best));
    for other in orders.iter().filter(open) {
        assert!(other.priority <= best.priority);
        assert!(other.priority < best.priority || other.id >= best.id);
    }
}

#[kani::proof]
fn dispatch_terminal_states_are_irreversible() {
    let mut order = any_order(1);
    let ended = matches!(order.state, HaulState::Delivered | HaulState::Cancelled);
    let before = order.state;
    let end = if kani::any() {
        HaulState::Delivered
    } else {
        HaulState::Cancelled
    };
    assert_eq!(order.finish(end), !ended);
    let after = if ended { before } else { end };
    assert_eq!(order.state, after);
    assert!(!order.finish(HaulState::Delivered));
    assert!(!order.finish(HaulState::Cancelled));
    assert!(!order.release(kani::any()));
    assert_eq!(order.state, after);
}

#[kani::proof]
fn dispatch_release_opens_only_that_carriers_orders() {
    let mut order = any_order(1);
    let before = order.state;
    let gone: u64 = kani::any();
    let held = before == HaulState::Claimed { carrier: gone }
        || before == HaulState::Carrying { carrier: gone };
    assert_eq!(order.release(gone), held);
    assert_eq!(order.state, if held { HaulState::Open } else { before });
}

#[kani::proof]
fn edge_cost_is_positive_and_bounded() {
    let distance: f32 = kani::any();
    let speed: f32 = kani::any();
    kani::assume(speed.is_finite());
    let cost = edge_cost(distance, speed);
    assert!(cost >= 1);
    assert!(f64::from(cost) <= f64::from(MAX_EDGE_COST));
    assert!(MIN_SPEED > 0.0);
}

#[kani::proof]
#[kani::unwind(3)]
fn connect_both_adds_one_link_each_way_at_one_valid_speed() {
    let mut net = TransportNetwork::default();
    let speed: f32 = kani::any();
    net.connect_both(NodeId(1), NodeId(2), LinkKind(0), speed);
    let [there, back] = net.links.as_slice() else {
        panic!("one link each way");
    };
    assert_eq!((there.from, there.to), (back.to, back.from));
    assert_eq!(there.kind, back.kind);
    assert_eq!(there.speed_factor.to_bits(), back.speed_factor.to_bits());
    assert!(there.speed_factor.is_finite() && there.speed_factor >= MIN_SPEED);
}

#[kani::proof]
#[kani::unwind(17)]
fn nav_index_is_a_bijection_onto_the_grid() {
    let origin = CellPos::new(kani::any(), kani::any());
    let (width, height) = (4_u32, 3_u32);
    let grid = NavGrid::new(origin, width, height, 1.0, TileCost(1));
    let a = CellPos::new(kani::any(), kani::any());
    let b = CellPos::new(kani::any(), kani::any());

    let inside = i64::from(a.x) >= i64::from(origin.x)
        && i64::from(a.x) < i64::from(origin.x) + i64::from(width)
        && i64::from(a.z) >= i64::from(origin.z)
        && i64::from(a.z) < i64::from(origin.z) + i64::from(height);
    let index = grid.index(a);
    assert_eq!(index.is_some(), inside);
    if let Some(i) = index {
        let dx = i64::from(a.x) - i64::from(origin.x);
        let dz = i64::from(a.z) - i64::from(origin.z);
        assert_eq!(i64::try_from(i).unwrap(), dz * i64::from(width) + dx);
        assert!(i < usize::try_from(width * height).unwrap());
        if grid.index(b) == Some(i) {
            assert_eq!(a, b);
        }
    }
    assert_eq!(grid.cost(a).walkable(), inside);
}

#[kani::proof]
#[kani::unwind(17)]
fn nav_set_cost_writes_only_its_cell() {
    let origin = CellPos::new(kani::any(), kani::any());
    let mut grid = NavGrid::new(origin, 4, 4, 1.0, TileCost(3));
    let target = CellPos::new(kani::any(), kani::any());
    let probe = CellPos::new(kani::any(), kani::any());
    let cost = TileCost(kani::any());
    let before = grid.cost(probe);
    grid.set_cost(target, cost);
    if probe == target && grid.index(target).is_some() {
        assert_eq!(grid.cost(probe), cost);
    } else if probe != target {
        assert_eq!(grid.cost(probe), before);
    }
}

#[kani::proof]
fn nav_cell_size_is_positive_and_finite() {
    let requested: f32 = kani::any();
    let grid = NavGrid::new(CellPos::default(), 0, 0, requested, TileCost(1));
    let size = grid.cell_size();
    assert!(size.is_finite() && size > 0.0);
    if requested.is_finite() && requested > 0.0 {
        assert_eq!(size.to_bits(), requested.to_bits());
    } else {
        assert_eq!(size.to_bits(), 1.0_f32.to_bits());
    }
}

const CELL_COSTS: [u16; 3] = [1, 10, u16::MAX];

fn near_cell() -> CellPos {
    CellPos::new(kani::any::<i16>().into(), kani::any::<i16>().into())
}

#[kani::proof]
#[kani::unwind(4)]
fn octile_is_symmetric_and_zero_only_at_the_goal() {
    let (a, b) = (near_cell(), near_cell());
    for cheapest in CELL_COSTS {
        assert_eq!(octile(a, b, cheapest), octile(b, a, cheapest));
        assert_eq!(octile(a, b, cheapest) == 0, a == b);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn octile_never_overestimates_a_step() {
    let at = CellPos::new(kani::any::<i8>().into(), kani::any::<i8>().into());
    let (dx, dz): (i32, i32) = (kani::any(), kani::any());
    kani::assume((-1..=1).contains(&dx) && (-1..=1).contains(&dz) && (dx, dz) != (0, 0));
    let next = CellPos::new(at.x + dx, at.z + dz);
    let scale = if dx != 0 && dz != 0 { 14 } else { 10 };
    let goal = CellPos::default();
    for cheapest in CELL_COSTS {
        let step = (u32::from(cheapest) * scale / 10).max(1);
        let here = u64::from(octile(at, goal, cheapest));
        let there = u64::from(octile(next, goal, cheapest));
        assert!(here <= there + u64::from(step));
    }
}

#[kani::proof]
fn chance_respects_its_probability_bounds() {
    let bits: u64 = kani::any();
    let p: f32 = kani::any();
    let q: f32 = kani::any();
    let unit = bits_to_unit(bits);
    let hit = unit_below(bits, p);
    if p <= 0.0 || p.is_nan() {
        assert!(!hit);
    }
    if p >= 1.0 {
        assert!(hit);
    }
    if hit && q >= p {
        assert!(unit < q);
    }
}

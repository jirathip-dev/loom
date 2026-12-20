use loom_core::{Inventory, Recipe, ReservationLedger, ResourceId, SiteId, Workstation};

const A: ResourceId = ResourceId(1);
const B: ResourceId = ResourceId(2);
const SITE: SiteId = SiteId(10);

#[test]
fn an_inventory_stores_and_hands_back_no_more_than_it_has_room_or_stock_for() {
    let mut inv = Inventory::with_capacity(10);
    assert_eq!(inv.add(A, 7), 7);
    assert_eq!(inv.add(B, 7), 3, "only the free space is accepted");
    assert_eq!(inv.total(), 10);
    assert_eq!(inv.take(A, 9), 7, "only the stock is handed back");
    assert_eq!(inv.count(A), 0);
    assert!(
        !inv.stocks().contains_key(&A),
        "an empty stock leaves no entry"
    );
    assert_eq!(inv.free_space(), 7);
    assert_eq!(Inventory::unbounded().free_space(), u32::MAX);
}

#[test]
fn moving_units_between_sites_through_the_ledger_conserves_them() {
    let (from, to) = (SiteId(1), SiteId(2));
    let mut source = Inventory::with_capacity(20);
    let mut sink = Inventory::with_capacity(6);
    assert_eq!(source.add(A, 12), 12);
    let mut ledger = ReservationLedger::default();
    let mut moved = 0;
    for carrier in 0..10 {
        let Some(take) = ledger.reserve_take(carrier, from, &source, A, 4) else {
            continue;
        };
        let Some(put) = ledger.reserve_put(carrier, to, &sink, A, 4) else {
            assert!(ledger.release(take).is_some());
            continue;
        };
        let carried = ledger.commit(take, &mut source);
        let stored = ledger.commit(put, &mut sink);
        assert_eq!(carried, stored);
        moved += stored;
        assert_eq!(
            source.total() + sink.total(),
            12,
            "units neither made nor lost"
        );
    }
    assert_eq!(moved, 4, "the second load has nowhere to go: 4 + 4 > 6");
    assert_eq!(ledger.active_count(), 0);
}

#[test]
fn a_reservation_is_exclusive_until_cancelled() {
    let mut inv = Inventory::with_capacity(10);
    let _ = inv.add(A, 5);
    let mut ledger = ReservationLedger::default();

    let first = ledger.reserve_take(1, SITE, &inv, A, 3);
    assert!(first.is_some());
    assert!(
        ledger.reserve_take(2, SITE, &inv, A, 3).is_none(),
        "no double claim"
    );
    assert_eq!(ledger.available_to_take(SITE, &inv, A), 2);
    assert!(
        ledger.reserve_take(2, SiteId(11), &inv, A, 3).is_some(),
        "sites are separate"
    );

    let released = first.and_then(|id| ledger.release(id));
    assert_eq!(released.map(|r| (r.holder, r.amount)), Some((1, 3)));
    assert_eq!(inv.count(A), 5, "cancelling touches no stock");
    assert!(
        first.and_then(|id| ledger.release(id)).is_none(),
        "cancelled once"
    );
    assert_eq!(
        first.map(|id| ledger.commit(id, &mut inv)),
        Some(0),
        "a cancelled claim moves nothing"
    );
    assert!(ledger.reserve_take(2, SITE, &inv, A, 3).is_some());

    let put = ledger.reserve_put(3, SITE, &inv, B, 5);
    assert!(put.is_some());
    assert!(
        ledger.reserve_put(4, SITE, &inv, B, 1).is_none(),
        "no overfill"
    );
    assert_eq!(ledger.release_holder(3), 1);
    assert_eq!(ledger.free_to_put(SITE, &inv), 5);
    assert!(
        ledger.reserve_take(5, SITE, &inv, A, 0).is_none(),
        "an empty claim is refused"
    );
}

#[test]
fn a_workstation_produces_only_as_far_as_the_caller_steps_it() {
    let recipe = Recipe {
        inputs: vec![(A, 2)],
        outputs: vec![(B, 4)],
        work_ticks: 3,
    };
    let mut station = Workstation::new(8, 8);
    let _ = station.input.add(A, 4);
    assert!(!station.step(&recipe, 1));
    assert!(station.working);
    assert_eq!(
        station.input.count(A),
        2,
        "inputs are taken when a batch starts"
    );
    assert!(!station.step(&recipe, 1));
    assert!(station.step(&recipe, 1));
    assert_eq!(station.output.count(B), 4);
    assert_eq!(station.completed, 1);
    assert!(
        station.step(&recipe, 5),
        "the caller may grant a whole batch of work at once"
    );
    assert_eq!((station.input.count(A), station.output.count(B)), (0, 8));
    assert!(!station.step(&recipe, 5), "no inputs left");
    assert!(!station.working);
}

#[test]
fn a_workstation_waits_while_its_output_is_full() {
    let recipe = Recipe {
        inputs: vec![(A, 1)],
        outputs: vec![(B, 3)],
        work_ticks: 1,
    };
    let mut station = Workstation::new(4, 4);
    let _ = station.input.add(A, 2);
    assert!(station.step(&recipe, 1));
    assert!(!station.step(&recipe, 1), "3 more do not fit beside 3");
    assert_eq!(
        station.input.count(A),
        1,
        "a blocked batch does not consume inputs"
    );
    assert_eq!(station.output.take(B, 3), 3);
    assert!(station.step(&recipe, 1));
    assert_eq!(station.completed, 2);
}

#[test]
fn an_unbounded_inventory_refuses_what_it_cannot_count() {
    let mut inv = Inventory::unbounded();
    assert_eq!(inv.add(A, u32::MAX - 2), u32::MAX - 2);
    assert_eq!(inv.add(A, 5), 2);
    assert_eq!(inv.add(B, 5), 0);
    assert_eq!(inv.count(A), u32::MAX);
    assert_eq!(inv.total(), u32::MAX);
}

#[test]
fn a_resource_listed_twice_in_a_recipe_needs_both_amounts() {
    let recipe = Recipe {
        inputs: vec![(A, 2), (A, 2)],
        outputs: vec![(B, 1)],
        work_ticks: 1,
    };
    let mut station = Workstation::new(8, 8);
    let _ = station.input.add(A, 3);
    assert!(!station.step(&recipe, 1));
    assert_eq!(station.input.count(A), 3);
    let _ = station.input.add(A, 1);
    assert!(station.step(&recipe, 1));
    assert_eq!((station.input.count(A), station.output.count(B)), (0, 1));
}

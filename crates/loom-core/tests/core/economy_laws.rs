use std::collections::BTreeMap;

use loom_core::{
    Inventory, Recipe, Reservation, ReservationId, ReservationKind, ReservationLedger, ResourceId,
    SiteId, Workstation,
};

use crate::cases::Cases;

const AMOUNTS: [u32; 9] = [0, 1, 1, 2, 3, 5, 8, u32::MAX - 1, u32::MAX];
const RESOURCES: [ResourceId; 3] = [ResourceId(0), ResourceId(1), ResourceId(7)];
const CAPACITIES: [Option<u32>; 6] = [None, Some(0), Some(1), Some(9), Some(30), Some(u32::MAX)];

fn inventory(capacity: Option<u32>) -> Inventory {
    capacity.map_or_else(Inventory::unbounded, Inventory::with_capacity)
}

#[derive(Clone)]
struct Stock {
    held: BTreeMap<ResourceId, u64>,
    room: u64,
}

impl Stock {
    fn new(capacity: Option<u32>) -> Self {
        Self {
            held: BTreeMap::new(),
            room: u64::from(capacity.unwrap_or(u32::MAX)),
        }
    }

    fn count(&self, resource: ResourceId) -> u64 {
        self.held.get(&resource).copied().unwrap_or(0)
    }

    fn total(&self) -> u64 {
        self.held.values().sum()
    }

    fn free(&self) -> u64 {
        self.room - self.total()
    }

    fn add(&mut self, resource: ResourceId, amount: u32) -> u64 {
        let moved = u64::from(amount).min(self.free());
        *self.held.entry(resource).or_insert(0) += moved;
        moved
    }

    fn take(&mut self, resource: ResourceId, amount: u32) -> u64 {
        let moved = u64::from(amount).min(self.count(resource));
        *self.held.entry(resource).or_insert(0) -= moved;
        moved
    }

    fn check(&self, inv: &Inventory) {
        let held: BTreeMap<_, _> = inv
            .stocks()
            .iter()
            .map(|(&r, &n)| (r, u64::from(n)))
            .collect();
        let mut expected = self.held.clone();
        expected.retain(|_, n| *n > 0);
        assert_eq!(held, expected, "an empty stock leaves no entry");
        assert_eq!(u64::from(inv.total()), self.total());
        assert_eq!(u64::from(inv.free_space()), self.free());
        for resource in RESOURCES {
            assert_eq!(u64::from(inv.count(resource)), self.count(resource));
        }
    }
}

#[test]
fn an_inventory_agrees_with_its_model_after_every_move() {
    for seed in 0..96 {
        let mut cases = Cases::new(seed);
        let capacity = cases.pick(&CAPACITIES);
        let (mut inv, mut model) = (inventory(capacity), Stock::new(capacity));
        for _ in 0..64 {
            let (resource, amount) = (cases.pick(&RESOURCES), cases.pick(&AMOUNTS));
            if cases.below(5) < 3 {
                assert_eq!(
                    u64::from(inv.add(resource, amount)),
                    model.add(resource, amount)
                );
            } else {
                assert_eq!(
                    u64::from(inv.take(resource, amount)),
                    model.take(resource, amount)
                );
            }
            model.check(&inv);
        }
    }
    assert_eq!(Inventory::default(), Inventory::unbounded());
}

struct Depot {
    ledger: ReservationLedger,
    sites: [(SiteId, Inventory, Stock); 2],
    claims: BTreeMap<ReservationId, Reservation>,
    issued: Vec<ReservationId>,
}

impl Depot {
    fn new(cases: &mut Cases) -> Self {
        let mut site = |id| {
            let capacity = cases.pick(&CAPACITIES);
            (SiteId(id), inventory(capacity), Stock::new(capacity))
        };
        Self {
            ledger: ReservationLedger::default(),
            sites: [site(3), site(4)],
            claims: BTreeMap::new(),
            issued: Vec::new(),
        }
    }

    fn claimed(&self, site: SiteId, counts: impl Fn(&Reservation) -> bool) -> u64 {
        self.claims
            .values()
            .filter(|r| r.site == site && counts(r))
            .map(|r| u64::from(r.amount))
            .sum()
    }

    fn to_take(&self, at: usize, resource: ResourceId) -> u64 {
        let (site, _, model) = &self.sites[at];
        model
            .count(resource)
            .saturating_sub(self.claimed(*site, |r| {
                r.kind == ReservationKind::Take && r.resource == resource
            }))
    }

    fn to_put(&self, at: usize) -> u64 {
        let (site, _, model) = &self.sites[at];
        model
            .free()
            .saturating_sub(self.claimed(*site, |r| r.kind == ReservationKind::Put))
    }

    fn reserve(&mut self, cases: &mut Cases, kind: ReservationKind) {
        let (at, holder) = (usize::from(cases.below(2)), u64::from(cases.below(3)));
        let (resource, amount) = (cases.pick(&RESOURCES), cases.pick(&AMOUNTS));
        let (site, inv, _) = &self.sites[at];
        let site = *site;
        let (free, got) = match kind {
            ReservationKind::Take => (
                self.to_take(at, resource),
                self.ledger
                    .reserve_take(holder, site, inv, resource, amount),
            ),
            ReservationKind::Put => (
                self.to_put(at),
                self.ledger.reserve_put(holder, site, inv, resource, amount),
            ),
        };
        assert_eq!(got.is_some(), amount > 0 && u64::from(amount) <= free);
        let Some(id) = got else { return };
        assert!(
            self.issued.iter().all(|&old| old < id),
            "ids only ever grow"
        );
        self.issued.push(id);
        let claim = Reservation {
            id,
            holder,
            site,
            resource,
            amount,
            kind,
        };
        self.claims.insert(id, claim);
    }

    fn commit(&mut self, id: ReservationId) {
        let Some(claim) = self.claims.remove(&id) else {
            let before = self.sites[0].1.clone();
            assert_eq!(self.ledger.commit(id, &mut self.sites[0].1), 0);
            assert_eq!(self.sites[0].1, before);
            return;
        };
        let (_, inv, model) = &mut self.sites[usize::from(claim.site == SiteId(4))];
        let moved = match claim.kind {
            ReservationKind::Take => model.take(claim.resource, claim.amount),
            ReservationKind::Put => model.add(claim.resource, claim.amount),
        };
        assert_eq!(u64::from(self.ledger.commit(id, inv)), moved);
    }

    fn step(&mut self, cases: &mut Cases) {
        let id = if self.issued.is_empty() {
            ReservationId(77)
        } else {
            cases.pick(&self.issued)
        };
        match cases.below(10) {
            0..=2 => self.reserve(cases, ReservationKind::Take),
            3..=5 => self.reserve(cases, ReservationKind::Put),
            6 => self.commit(id),
            7 => assert_eq!(self.ledger.release(id), self.claims.remove(&id)),
            8 => {
                let holder = u64::from(cases.below(3));
                let before = self.claims.len();
                self.claims.retain(|_, r| r.holder != holder);
                let dropped = before - self.claims.len();
                assert_eq!(self.ledger.release_holder(holder), dropped);
            }
            _ => {
                let (resource, amount) = (cases.pick(&RESOURCES), cases.pick(&AMOUNTS));
                let (_, inv, model) = &mut self.sites[usize::from(cases.below(2))];
                let _ = inv.add(resource, amount);
                model.add(resource, amount);
            }
        }
    }

    fn check(&self) {
        assert_eq!(self.ledger.active_count(), self.claims.len());
        for (at, (site, inv, model)) in self.sites.iter().enumerate() {
            model.check(inv);
            assert_eq!(
                u64::from(self.ledger.free_to_put(*site, inv)),
                self.to_put(at)
            );
            for resource in RESOURCES {
                assert_eq!(
                    u64::from(self.ledger.available_to_take(*site, inv, resource)),
                    self.to_take(at, resource)
                );
            }
        }
    }
}

#[test]
fn a_ledger_agrees_with_its_model_after_every_claim_commit_and_release() {
    for seed in 0..96 {
        let mut cases = Cases::new(seed);
        let mut depot = Depot::new(&mut cases);
        for _ in 0..96 {
            depot.step(&mut cases);
            depot.check();
        }
    }
}

fn total(list: &[(ResourceId, u32)]) -> u64 {
    list.iter().map(|&(_, n)| u64::from(n)).sum()
}

fn some_recipe(cases: &mut Cases) -> Recipe {
    let mut list = |most| -> Vec<(ResourceId, u32)> {
        (0..cases.below(most))
            .map(|_| (cases.pick(&RESOURCES), u32::from(cases.below(4))))
            .collect()
    };
    let (inputs, outputs) = (list(4), list(3));
    Recipe {
        inputs,
        outputs,
        work_ticks: u32::from(cases.below(5)),
    }
}

#[test]
fn a_workstation_agrees_with_its_model_after_every_step() {
    let mut finished = 0;
    for seed in 0..256 {
        let mut cases = Cases::new(seed);
        let recipe = some_recipe(&mut cases);
        let mut station = Workstation::new(12, 8);
        let (mut input, mut output) = (Stock::new(Some(12)), Stock::new(Some(8)));
        let (mut work, mut completed) = (None::<u64>, 0_u64);
        for _ in 0..48 {
            let (resource, amount) = (cases.pick(&RESOURCES), u32::from(cases.below(5)));
            match cases.below(4) {
                0 => {
                    let _ = station.input.add(resource, amount);
                    input.add(resource, amount);
                }
                1 => {
                    let _ = station.output.add(resource, amount);
                    output.add(resource, amount);
                }
                _ => {
                    let _ = station.output.take(resource, amount);
                    output.take(resource, amount);
                }
            }
            let ready = RESOURCES.iter().all(|&r| {
                let need = recipe.inputs.iter().filter(|(have, _)| *have == r);
                input.count(r) >= need.map(|&(_, n)| u64::from(n)).sum::<u64>()
            });
            let fits = total(&recipe.outputs) <= output.free();
            if work.is_none() && ready && fits {
                for &(r, n) in &recipe.inputs {
                    input.take(r, n);
                }
                work = Some(0);
            }
            let granted = cases.pick(&[0, 1, 2, 7]);
            work = work.map(|done| done + u64::from(granted));
            let done = fits && work.is_some_and(|w| w >= u64::from(recipe.work_ticks.max(1)));
            if done {
                for &(r, n) in &recipe.outputs {
                    output.add(r, n);
                }
                work = None;
                completed += 1;
            }
            assert_eq!(station.step(&recipe, granted), done);
            input.check(&station.input);
            output.check(&station.output);
            assert_eq!(station.working, work.is_some());
            assert_eq!(u64::from(station.progress), work.unwrap_or(0));
            assert_eq!(station.completed, completed);
        }
        finished += completed;
    }
    assert!(
        finished > 500,
        "the cases finish many batches, not {finished}"
    );
}

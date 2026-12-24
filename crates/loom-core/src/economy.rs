#[cfg(kani)]
use crate::small_map::SmallMap as BTreeMap;
#[cfg(not(kani))]
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Game-blind identifier for a stackable resource type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ResourceId(pub u16);

/// Game-blind identifier for a storage or production site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SiteId(pub u32);

/// Unique identifier for a resource reservation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReservationId(pub u64);

/// Deterministic resource inventory with optional total-unit capacity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub(crate) stocks: BTreeMap<ResourceId, u32>,
    pub(crate) capacity: Option<u32>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self::unbounded()
    }
}

impl Inventory {
    #[must_use]
    pub const fn unbounded() -> Self {
        Self {
            stocks: BTreeMap::new(),
            capacity: None,
        }
    }

    #[must_use]
    pub const fn with_capacity(capacity: u32) -> Self {
        Self {
            stocks: BTreeMap::new(),
            capacity: Some(capacity),
        }
    }

    #[must_use]
    pub fn total(&self) -> u32 {
        self.stocks.values().copied().fold(0, u32::saturating_add)
    }

    #[must_use]
    pub fn count(&self, resource: ResourceId) -> u32 {
        self.stocks.get(&resource).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn free_space(&self) -> u32 {
        self.capacity
            .unwrap_or(u32::MAX)
            .saturating_sub(self.total())
    }

    /// Adds up to `amount` units, returning how many were actually stored.
    pub fn add(&mut self, resource: ResourceId, amount: u32) -> u32 {
        let accepted = amount.min(self.free_space());
        if accepted > 0 {
            let entry = self.stocks.entry(resource).or_insert(0);
            *entry = entry.saturating_add(accepted);
        }
        accepted
    }

    /// Removes up to `amount` units, returning how many were actually taken.
    pub fn take(&mut self, resource: ResourceId, amount: u32) -> u32 {
        let current = self.count(resource);
        let taken = current.min(amount);
        let remain = current - taken;
        if remain == 0 {
            self.stocks.remove(&resource);
        } else {
            self.stocks.insert(resource, remain);
        }
        taken
    }

    #[must_use]
    pub const fn stocks(&self) -> &BTreeMap<ResourceId, u32> {
        &self.stocks
    }
}

/// Direction of a reservation against a site's inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReservationKind {
    Take,
    Put,
}

/// One active claim held by a carrier or job against a site's inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reservation {
    pub id: ReservationId,
    pub holder: u64,
    pub site: SiteId,
    pub resource: ResourceId,
    pub amount: u32,
    pub kind: ReservationKind,
}

/// Atomic reservation ledger preventing double-claiming or storage overflow across concurrent workers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationLedger {
    next: u64,
    active: BTreeMap<ReservationId, Reservation>,
}

pub(crate) fn reserved<'a>(
    active: impl Iterator<Item = &'a Reservation>,
    counts: impl Fn(&Reservation) -> bool,
) -> u32 {
    active
        .filter(|r| counts(r))
        .map(|r| r.amount)
        .fold(0, u32::saturating_add)
}

pub(crate) const fn fits(amount: u32, free: u32) -> bool {
    amount > 0 && amount <= free
}

impl ReservationLedger {
    /// Units of `resource` at `site` not already claimed for pickup.
    #[must_use]
    pub fn available_to_take(&self, site: SiteId, inv: &Inventory, resource: ResourceId) -> u32 {
        let taking = |r: &Reservation| {
            r.site == site && r.resource == resource && r.kind == ReservationKind::Take
        };
        inv.count(resource)
            .saturating_sub(reserved(self.active.values(), taking))
    }

    /// Free slots at `site` not already claimed for incoming deliveries.
    #[must_use]
    pub fn free_to_put(&self, site: SiteId, inv: &Inventory) -> u32 {
        let putting = |r: &Reservation| r.site == site && r.kind == ReservationKind::Put;
        inv.free_space()
            .saturating_sub(reserved(self.active.values(), putting))
    }

    /// Reserves `amount` units for pickup if unreserved stock covers it.
    pub fn reserve_take(
        &mut self,
        holder: u64,
        site: SiteId,
        inv: &Inventory,
        resource: ResourceId,
        amount: u32,
    ) -> Option<ReservationId> {
        if !fits(amount, self.available_to_take(site, inv, resource)) {
            return None;
        }
        Some(self.insert(holder, site, resource, amount, ReservationKind::Take))
    }

    /// Reserves `amount` storage slots for delivery if unreserved capacity covers it.
    pub fn reserve_put(
        &mut self,
        holder: u64,
        site: SiteId,
        inv: &Inventory,
        resource: ResourceId,
        amount: u32,
    ) -> Option<ReservationId> {
        if !fits(amount, self.free_to_put(site, inv)) {
            return None;
        }
        Some(self.insert(holder, site, resource, amount, ReservationKind::Put))
    }

    /// Commits a reservation against `inv`, removing it from the ledger and returning moved units.
    pub fn commit(&mut self, id: ReservationId, inv: &mut Inventory) -> u32 {
        let Some(res) = self.active.remove(&id) else {
            return 0;
        };
        match res.kind {
            ReservationKind::Take => inv.take(res.resource, res.amount),
            ReservationKind::Put => inv.add(res.resource, res.amount),
        }
    }

    /// Cancels a reservation without touching inventory.
    pub fn release(&mut self, id: ReservationId) -> Option<Reservation> {
        self.active.remove(&id)
    }

    /// Releases every reservation held by `holder` (for example on abort or despawn).
    pub fn release_holder(&mut self, holder: u64) -> usize {
        let before = self.active.len();
        self.active.retain(|_, res| res.holder != holder);
        before.saturating_sub(self.active.len())
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    fn insert(
        &mut self,
        holder: u64,
        site: SiteId,
        resource: ResourceId,
        amount: u32,
        kind: ReservationKind,
    ) -> ReservationId {
        self.next = self.next.saturating_add(1);
        let id = ReservationId(self.next);
        self.active.insert(
            id,
            Reservation {
                id,
                holder,
                site,
                resource,
                amount,
                kind,
            },
        );
        id
    }
}

/// One deterministic crafting or processing recipe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub inputs: Vec<(ResourceId, u32)>,
    pub outputs: Vec<(ResourceId, u32)>,
    pub work_ticks: u32,
}

/// Stateful production station transforming inputs into outputs over ticks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workstation {
    pub input: Inventory,
    pub output: Inventory,
    pub progress: u32,
    pub working: bool,
    pub completed: u64,
}

impl Workstation {
    #[must_use]
    pub const fn new(input_cap: u32, output_cap: u32) -> Self {
        Self {
            input: Inventory::with_capacity(input_cap),
            output: Inventory::with_capacity(output_cap),
            progress: 0,
            working: false,
            completed: 0,
        }
    }

    /// Advances production by `work` units; returns true when a batch finishes.
    pub fn step(&mut self, recipe: &Recipe, work: u32) -> bool {
        let out_total = recipe
            .outputs
            .iter()
            .map(|(_, qty)| *qty)
            .fold(0_u32, u32::saturating_add);
        if !self.working {
            let mut needed: BTreeMap<ResourceId, u32> = BTreeMap::new();
            for &(res, qty) in &recipe.inputs {
                let slot = needed.entry(res).or_insert(0);
                *slot = slot.saturating_add(qty);
            }
            let ready = needed
                .iter()
                .all(|(&res, &qty)| self.input.count(res) >= qty);
            if !ready || self.output.free_space() < out_total {
                return false;
            }
            for &(res, qty) in &recipe.inputs {
                let _ = self.input.take(res, qty);
            }
            self.working = true;
            self.progress = 0;
        }
        self.progress = self.progress.saturating_add(work);
        if self.progress >= recipe.work_ticks.max(1) && self.output.free_space() >= out_total {
            for &(res, qty) in &recipe.outputs {
                let _ = self.output.add(res, qty);
            }
            self.working = false;
            self.progress = 0;
            self.completed = self.completed.saturating_add(1);
            return true;
        }
        false
    }
}

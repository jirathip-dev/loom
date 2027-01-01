use super::apart::crosses;
use super::find::Against;
use super::near::Who;
use super::press::Pair;
use super::strip::Strip;
use super::{Bound, Dabs, Press, Seam, Soft, SoftId, Thing};
use crate::world::{index, number};
use crate::{Kind, PieceId, World, sleep};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const TOUCHES: f64 = 1e-4;

/// Every soft piece of a world and what they touch.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Softs {
    pub each: Vec<Option<Soft>>,
    pub born: Vec<u32>,
    pub seams: Vec<Option<Seam>>,
    pub sewn: Vec<u32>,
    pub touching: Vec<Dabs>,
    pub pressed: Vec<Pair>,
    h: f32,
    #[serde(skip)]
    pub presses: Vec<Press>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tears: Vec<super::Tear>,
    /// The last number that torn cloths got here, if any did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torn: Option<u32>,
}

impl Softs {
    pub fn none(&self) -> bool {
        self.each.iter().all(Option::is_none)
    }

    pub fn sleeping(&self) -> usize {
        let each = self.each.iter().flatten();
        each.filter(|soft| soft.asleep()).count()
    }

    pub fn sleeps(&self, slot: u32) -> bool {
        let soft = self.each.get(index(slot)).and_then(Option::as_ref);
        soft.is_some_and(Soft::asleep)
    }

    pub fn name(&self, slot: usize) -> Option<SoftId> {
        self.each.get(slot)?.as_ref()?;
        Some(SoftId {
            slot: number(slot),
            born: self.born.get(slot).copied()?,
        })
    }

    fn bends(&self, slot: u32) -> bool {
        let own = self.each.get(index(slot)).and_then(Option::as_ref);
        own.is_some_and(|own| own.row().is_some())
    }

    /// Every bendy thing that bears on its like, or would come to on the way that `goes` has each of its places go, from where to how far. What stays where it is for that is no longer thought to go, so that nothing goes into it either.
    pub fn leaning(&self, goes: &BTreeMap<u32, [Vec<Vec3>; 2]>) -> BTreeSet<u32> {
        let strip = |slot: u32, stays: bool| {
            let mut own = self.each.get(index(slot))?.clone()?;
            let far = goes.get(&slot).map(|[at, far]| {
                own.at.clone_from(at);
                far
            });
            let far = far.filter(|_| !stays);
            let way = |on: &Bound, _: bool| far.map_or(Vec3::ZERO, |far| on.blend(far));
            Some(Strip::of(&own, own.row()?, &way))
        };
        let still = |slot: u32| {
            let far = goes.get(&slot).map(|[_, far]| far);
            far.is_none_or(|far| far.iter().all(|by| *by == Vec3::ZERO))
        };
        let pairs = self.touching.iter().filter_map(|dabs| match dabs.other {
            Against::Soft(slot) => Some(([slot, dabs.soft], dabs)),
            Against::Ground | Against::Piece(..) => None,
        });
        let pairs = pairs.filter(|(pair, _)| pair.iter().all(|slot| self.bends(*slot)));
        let pairs = pairs.filter(|(pair, _)| !pair.iter().all(|slot| still(*slot)));
        let mut left: Vec<([u32; 2], &Dabs)> = pairs.collect();
        let mut stays = BTreeSet::new();
        loop {
            let leans = |(pair, dabs): &([u32; 2], &Dabs)| {
                let mut loads = dabs.each.iter().flat_map(|dab| dab.loads);
                let [one, other] = pair.map(|slot| strip(slot, stays.contains(&slot)));
                let met = one.zip(other);
                loads.any(|load| load.pushed > 0.0)
                    || met.is_some_and(|(one, other)| {
                        !crosses([&one, &other], TOUCHES, &|_| None).is_empty()
                    })
            };
            let (lean, others): (Vec<_>, Vec<_>) = left.into_iter().partition(leans);
            if lean.is_empty() {
                return stays;
            }
            stays.extend(lean.into_iter().flat_map(|(pair, _)| pair));
            left = others;
        }
    }

    /// How the two of each pair of bendy things that are near each other lie, in the order in which they are kept.
    pub fn strips(&self, dt: f32) -> Vec<[Strip; 2]> {
        let strip = |slot: u32, far: f64| {
            let soft = self.each.get(index(slot)).and_then(Option::as_ref);
            let row = soft.and_then(|soft| Some((soft, soft.row()?)));
            row.map_or_else(Strip::default, |(soft, row)| {
                Strip::struck(soft, row, (&|_, _| Vec3::ZERO, far))
            })
        };
        let near = self.touching.iter().filter(|dabs| !dabs.idle && dabs.care);
        let each = near.map(|dabs| match dabs.other {
            Against::Soft(slot) => {
                let far = f64::from(dabs.coming * dt);
                [strip(slot, far), strip(dabs.soft, far)]
            }
            Against::Ground | Against::Piece(..) => [Strip::default(), Strip::default()],
        });
        each.collect()
    }

    /// Fits what is kept from the last step to one with parts of `h`, and gives how much of its wobble each soft piece keeps: its look ahead makes it heavier in a longer step, so at the same speed it would gain energy.
    pub fn refit(&mut self, h: f32) -> f32 {
        let before = std::mem::replace(&mut self.h, h);
        if before.to_bits() == h.to_bits() {
            return 1.0;
        }
        for dabs in &mut self.touching {
            dabs.refit(h);
        }
        for seam in self.seams.iter_mut().flatten() {
            seam.refit(h);
        }
        if before > 0.0 {
            (before / h).min(1.0)
        } else {
            1.0
        }
    }
}

impl World {
    /// Adds a soft piece, awake, and gives its name.
    pub fn add_soft(&mut self, mut soft: Soft) -> SoftId {
        soft.sane();
        let softs = &mut self.softs;
        let empty = softs.each.iter().position(Option::is_none);
        let slot = empty.unwrap_or(softs.each.len());
        if let Some(own) = softs.each.get_mut(slot) {
            *own = Some(soft);
        } else {
            softs.each.push(Some(soft));
            softs.born.push(0);
        }
        let id = SoftId {
            slot: number(slot),
            born: softs.born.get(slot).copied().unwrap_or(0),
        };
        self.number(&BTreeSet::from([id.into()]));
        id
    }

    /// Takes a soft piece out, with its seams, waking what leant on it.
    pub fn remove_soft(&mut self, id: SoftId) -> Option<Soft> {
        self.soft(id)?;
        self.rouse_thing(id.into());
        self.rouse_beside(id.into());
        self.cut_seams_of(id.into());
        let own = Against::Soft(id.slot);
        let softs = &mut self.softs;
        softs
            .touching
            .retain(|dabs| dabs.soft != id.slot && dabs.other != own);
        softs
            .pressed
            .retain(|(soft, other)| *soft != id.slot && *other != Some(id.into()));
        if let Some(born) = softs.born.get_mut(index(id.slot)) {
            *born = born.wrapping_add(1);
        }
        softs.each.get_mut(index(id.slot)).and_then(Option::take)
    }

    #[must_use]
    pub fn soft(&self, id: SoftId) -> Option<&Soft> {
        let slot = index(id.slot);
        (self.softs.born.get(slot) == Some(&id.born)).then_some(())?;
        self.softs.each.get(slot)?.as_ref()
    }

    /// The soft piece to change, awake from now on.
    pub fn soft_mut(&mut self, id: SoftId) -> Option<&mut Soft> {
        self.lend(id.into());
        self.woken_soft(id)
    }

    pub(crate) fn woken_soft(&mut self, id: SoftId) -> Option<&mut Soft> {
        self.rouse_thing(id.into());
        self.own_soft(id)
    }

    pub(crate) fn own_soft(&mut self, id: SoftId) -> Option<&mut Soft> {
        self.soft(id)?;
        self.softs.each.get_mut(index(id.slot))?.as_mut()
    }

    /// Every soft piece, in the order of their names.
    pub fn softs(&self) -> impl Iterator<Item = (SoftId, &Soft)> {
        let each = self.softs.each.iter().enumerate();
        each.filter_map(|(slot, soft)| Some((self.softs.name(slot)?, soft.as_ref()?)))
    }

    /// Leads a soft piece through the next step to where `pose` puts each place of its own space, and lets no place of it give more than `gives` metres from there. Call it each tick; one that is led no more goes free as it is. Nothing pushes a pose aside, and gravity does not pull on what is led, but for a cloth: what of it is not held falls, hangs and rests on things as if it were free, though no further than `gives` from its pose.
    pub fn lead(&mut self, id: SoftId, pose: &dyn Fn(Vec3) -> Vec3, gives: f32) {
        if let Some(soft) = self.woken_soft(id) {
            soft.lead(pose, gives);
        }
    }

    pub(crate) fn rouse_group(&mut self, group: u32) {
        sleep::wake(&mut self.pieces, group);
        for soft in self.softs.each.iter_mut().flatten() {
            if soft.asleep == Some(group) {
                soft.wake();
            }
        }
    }

    fn group(&self, thing: Thing) -> Option<u32> {
        match thing {
            Thing::Piece(id) => self.piece(id)?.asleep,
            Thing::Soft(id) => self.soft(id)?.asleep,
        }
    }

    pub(crate) fn rouse_thing(&mut self, thing: Thing) {
        if let Some(group) = self.group(thing) {
            self.rouse_group(group);
        }
    }

    pub(crate) fn rouse_beside(&mut self, thing: Thing) {
        let mut beside = Vec::new();
        for (soft, other) in &self.softs.pressed {
            let Some(soft) = self.softs.name(index(*soft)).map(Thing::Soft) else {
                continue;
            };
            if *other == Some(thing) {
                beside.push(soft);
            } else if soft == thing {
                beside.extend(*other);
            }
        }
        for [one, other] in self.softs.seams.iter().flatten().map(Seam::things) {
            if one == thing {
                beside.push(other);
            } else if other == thing {
                beside.push(one);
            }
        }
        for thing in beside {
            self.rouse_thing(thing);
        }
    }

    pub(crate) fn forget_soft_touch(&mut self, id: PieceId) {
        self.cut_seams_of(id.into());
        let own = |other: &Against| matches!(other, Against::Piece(slot, _) if *slot == id.slot);
        self.softs.touching.retain(|dabs| !own(&dabs.other));
        self.softs
            .pressed
            .retain(|(_, other)| *other != Some(id.into()));
    }

    fn stirs(&self, thing: Thing) -> bool {
        match thing {
            Thing::Piece(id) => self.piece(id).is_some_and(crate::Piece::stirs),
            Thing::Soft(id) => self.soft(id).is_some_and(Soft::stirs),
        }
    }

    pub(crate) fn ready_soft(&mut self, dt: f32) {
        self.softs.presses.clear();
        if self.softs.none() {
            return;
        }
        for slot in 0..self.softs.each.len() {
            let Some(soft) = self.softs.each.get_mut(slot).and_then(Option::as_mut) else {
                continue;
            };
            soft.follow(dt);
            let calmed = soft.calmed();
            soft.lie();
            let feels = soft.feels();
            let changed = std::mem::replace(&mut soft.felt, feels) != feels || soft.put;
            let calmed = calmed && soft.asleep();
            if let Some(id) = self.softs.name(slot).filter(|_| changed) {
                self.rouse_beside(id.into());
            }
            if let Some(id) = self.softs.name(slot).filter(|_| calmed) {
                self.rouse_thing(id.into());
            }
        }
        let seams: Vec<_> = self
            .softs
            .seams
            .iter()
            .flatten()
            .map(Seam::things)
            .collect();
        for [one, other] in seams {
            if self.stirs(one) {
                self.rouse_thing(other);
            }
            if self.stirs(other) {
                self.rouse_thing(one);
            }
        }
    }

    pub(crate) fn unbear_softs(&mut self) {
        for soft in self.softs.each.iter_mut().flatten() {
            soft.borne = Vec3::ZERO;
            if !std::mem::take(&mut soft.laden.told) {
                soft.laden.each.clear();
            }
        }
    }

    pub(crate) fn let_go_soft(&mut self) {
        self.softs.presses.clear();
        for soft in self.softs.each.iter_mut().flatten() {
            soft.hold_breath();
            if let Some(led) = &mut soft.led {
                led.asked = false;
                led.to.clone_from(&led.from);
            }
        }
    }

    fn stayed(&self, soft: u32, other: Option<Who>) -> bool {
        let stayed = |who: Who| match who {
            Who::Piece(slot) => self.at(slot).is_some_and(|piece| !piece.put),
            Who::Soft(slot) => {
                let soft = self.softs.each.get(slot).and_then(Option::as_ref);
                soft.is_some_and(|soft| !soft.put)
            }
        };
        stayed(Who::Soft(index(soft))) && other.is_none_or(stayed)
    }

    pub(crate) fn forget_moved(&mut self) -> Vec<Dabs> {
        let mut old = std::mem::take(&mut self.softs.touching);
        old.retain(|dabs| {
            let other = match dabs.other {
                Against::Ground => None,
                Against::Piece(slot, _) => Some(Who::Piece(index(slot))),
                Against::Soft(slot) => Some(Who::Soft(index(slot))),
            };
            self.stayed(dabs.soft, other)
        });
        let mut pressed = std::mem::take(&mut self.softs.pressed);
        pressed.retain(|(soft, other)| {
            let who = |other: &Thing| match other {
                Thing::Piece(id) => Who::Piece(index(id.slot)),
                Thing::Soft(id) => Who::Soft(index(id.slot)),
            };
            self.stayed(*soft, other.as_ref().map(who))
        });
        self.softs.pressed = pressed;
        old
    }

    pub(crate) fn soft_pairs(&self) -> Vec<([usize; 2], bool)> {
        let after = self.pieces.len();
        let slot = |thing: Thing| match thing {
            Thing::Piece(id) => index(id.slot),
            Thing::Soft(id) => after + index(id.slot),
        };
        let touching = self.softs.touching.iter().map(|dabs| {
            let other = match dabs.other {
                Against::Ground => usize::MAX,
                Against::Piece(slot, _) => index(slot),
                Against::Soft(slot) => after + index(slot),
            };
            let bears = dabs.each.iter().any(|dab| dab.live.spent > 0.0);
            ([other, after + index(dabs.soft)], bears)
        });
        let seams = self.softs.seams.iter().flatten();
        let seams = seams.map(|seam| (seam.things().map(slot), true));
        let softs = (after..).zip(&self.softs.each);
        let held = softs.filter(|(_, soft)| soft.as_ref().is_some_and(Soft::is_held));
        let held = held.map(|(slot, _)| ([usize::MAX, slot], true));
        let bedded = self.bedded.iter().filter(|own| self.is_bedded(own.0));
        let bedded = bedded.map(|(on, _)| ([usize::MAX, slot(*on)], true));
        let all = touching.chain(seams).chain(held);
        all.chain(bedded).collect()
    }

    pub(crate) fn lay(&mut self, id: SoftId) {
        if self.is_bedded(id.into())
            && let Some(own) = self.own_soft(id).filter(|own| own.free() && !own.asleep())
        {
            sleep::lay(own, index(id.slot));
        }
    }

    pub(crate) fn lies(&self, thing: Thing) -> bool {
        match thing {
            Thing::Piece(id) => {
                let own = self.piece(id);
                own.is_none_or(|own| own.asleep() || own.kind != Kind::Free)
            }
            Thing::Soft(id) => {
                let own = self.soft(id);
                own.is_none_or(|own| own.asleep() || !own.free())
            }
        }
    }
}

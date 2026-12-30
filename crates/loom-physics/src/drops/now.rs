use super::around::{Met, View};
use super::clock::{SURE, Time, short};
use super::fall::{Air, Next};
use super::gather::gather;
use super::one::One;
use super::rain::Rain;
use super::room::Room;
use super::trail::{Deed, Trail};
use super::view::Landing;
use super::{DRY, LOOKS, next};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const NEAR: f32 = 1e-3;
const BRIEF: f32 = 1e-5;

/// A step or the rest of one: how many seconds it takes, and how many before its end it is broken off. What happens until then is just what happens in the whole of it.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub h: f32,
    pub stop: f32,
}

/// The drops and the rain as they are at one time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    pub each: Vec<One>,
    pub rain: Vec<Rain>,
    pub named: u32,
    #[serde(with = "super::clock::bits")]
    pub looked: f64,
}

enum Event {
    Lands(usize, Met),
    Goes(usize),
    Comes(One),
}

#[derive(Default)]
struct Coming {
    order: BinaryHeap<(u32, bool, Reverse<usize>)>,
    each: Vec<Option<Event>>,
}

impl Coming {
    fn put(&mut self, left: f32, event: Event) {
        let left = left.max(0.0).to_bits();
        let goes = matches!(event, Event::Goes(_));
        self.order.push((left, goes, Reverse(self.each.len())));
        self.each.push(Some(event));
    }

    fn next(&mut self, at: usize, next: Option<(f32, Next)>) {
        if let Some((left, next)) = next {
            let event = match next {
                Next::Meets(met) => Event::Lands(at, met),
                Next::Goes => Event::Goes(at),
            };
            self.put(left, event);
        }
    }

    fn first(&mut self) -> Option<(f32, Event)> {
        let (left, _, Reverse(at)) = self.order.pop()?;
        let event = self.each.get_mut(at)?.take()?;
        Some((f32::from_bits(left), event))
    }
}

impl Now {
    /// Moves all on, and gives the landings in the order they happen, each with the seconds left then. All that drops did where they lie goes into `trail`.
    pub fn advance(&mut self, air: &Air, time: Time, trail: &mut Trail) -> Vec<Landing> {
        let [h, stop] = [time.h, time.stop].map(short);
        let span = Span { h, stop };
        let looks = self.looked <= 0.0;
        if looks {
            self.settle(&air.view(h), [air.rest(h), h], trail);
        }
        self.looked += (time.h - time.stop) * LOOKS;
        if self.looked > 1.0 - SURE {
            self.looked = 0.0;
        }
        let aside = gather(&mut self.each, (&air.view(h), h), (air, trail), looks);
        let mut room = Room::new(&self.each, air.most);
        let from: Vec<(One, Vec3)> = self.each.iter().copied().zip(aside).collect();
        let lies = |at: usize, stop: f32| {
            let one = from.get(at);
            one.is_some_and(|(one, aside)| air.lies(*one, *aside, Span { h, stop }))
        };
        let mut coming = Coming::default();
        for (at, (one, (_, aside))) in self.each.iter_mut().zip(&from).enumerate() {
            if one.radius > 0.0 {
                coming.next(at, air.moves(one, *aside, span, trail));
            }
        }
        for rain in &mut self.rain {
            for (one, left) in rain.pour(time) {
                coming.put(left, Event::Comes(one));
            }
        }
        let mut landings = Vec::new();
        while let Some((left, event)) = coming.first() {
            let span = Span { h: left, ..span };
            match event {
                Event::Lands(at, met) => {
                    let one = self.each.get(at).filter(|one| one.radius > 0.0);
                    let count = one.map_or(0, |one| air.sheds(one, &met));
                    let count = room.make(&mut self.each, count.into(), &|at| lies(at, left));
                    let count = u8::try_from(count).unwrap_or(u8::MAX);
                    let on = (&mut coming, &mut *trail);
                    landings.extend(self.land(air, (at, &met), (count, span), on));
                }
                Event::Goes(at) => {
                    let one = self.each.get_mut(at).filter(|one| one.radius > 0.0);
                    if let Some(one) = one {
                        one.radius = 0.0;
                        room.give();
                    }
                }
                Event::Comes(mut one) => {
                    one.name = next(&mut self.named);
                    if room.make(&mut self.each, 1, &|at| lies(at, left)) > 0 {
                        let next = air.moves(&mut one, Vec3::ZERO, span, trail);
                        coming.next(self.each.len(), next);
                        self.each.push(one);
                    }
                }
            }
        }
        self.leave(if air.dries > 0.0 { DRY } else { 0.0 });
        landings
    }

    fn leave(&mut self, least: f32) {
        self.each
            .retain(|one| one.radius > if one.bed.is_some() { least } else { 0.0 });
    }

    fn land(
        &mut self,
        air: &Air,
        (at, met): (usize, &Met),
        (count, span): (u8, Span),
        (coming, trail): (&mut Coming, &mut Trail),
    ) -> Option<Landing> {
        let mut one = self.each.get(at).copied().filter(|one| one.radius > 0.0)?;
        let mut named = || next(&mut self.named);
        let landed = air.land(&mut one, met, (count, span.h), (&mut named, trail));
        for mut new in landed.burst {
            coming.next(
                self.each.len(),
                air.moves(&mut new, Vec3::ZERO, span, trail),
            );
            self.each.push(new);
        }
        if span.h > BRIEF {
            let again = air.moves(&mut one, Vec3::ZERO, span, trail);
            coming.next(
                at,
                again.filter(|(left, next)| next.goes() || left + BRIEF < span.h),
            );
            if one.bed.is_some() {
                one.since = 0.0;
            }
        }
        if let Some(own) = self.each.get_mut(at) {
            *own = one;
        }
        Some(landed.landing)
    }

    /// Tells each drop that lies how fast what it lies on goes in a tick of `dt` seconds, which has just begun.
    pub fn ride(&mut self, view: &View, dt: f32) {
        for one in &mut self.each {
            if let Some(bed) = one.bed {
                let ride = view.speed(&bed, one.at());
                one.pull = (ride - one.ride) / dt;
                one.ride = ride;
            }
        }
    }

    /// Holds each drop that lies against what is there, so many seconds before the end of the tick and of the step.
    pub fn settle(&mut self, view: &View, [left, h]: [f32; 2], trail: &mut Trail) {
        for one in &mut self.each {
            let Some(bed) = one.bed else {
                continue;
            };
            let holds = view.holds(one.at(), &bed);
            one.asks |= holds != one.bed;
            if holds.is_some() {
                one.bed = holds;
                continue;
            }
            let eye = one.at() + (bed.out * NEAR).as_dvec3();
            if let Some(side) = view.lay(one.at(), eye, NEAR, &bed) {
                one.put(side.at);
                one.boards(side.bed(), view);
            } else {
                one.fall(view.free(one.at(), bed.out * one.radius), left);
                trail.tell(one.name, h, Deed::Leaves);
            }
        }
    }
}

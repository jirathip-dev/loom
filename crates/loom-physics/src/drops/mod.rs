mod around;
mod before;
mod clock;
mod facet;
mod fall;
mod floor;
mod form;
mod gather;
mod liquid;
mod motion;
mod now;
mod one;
mod path;
mod push;
mod rain;
mod rim;
mod room;
mod run;
mod shell;
mod sides;
mod solid;
mod swept;
#[cfg(test)]
mod tests;
mod trail;
mod tree;
mod view;

pub(crate) use around::{Around, Met, View};
pub(crate) use before::Before;
pub(crate) use clock::{SURE, bits, exact, short};
pub(crate) use facet::{front, near};
pub(crate) use floor::upright;
pub(crate) use form::off;
pub use liquid::Liquid;
pub(crate) use liquid::{Under, root};
pub(crate) use motion::Motion;
pub(crate) use one::{Bed, One, Side, Wet};
pub(crate) use path::{Flight, Path};
pub use rain::Rain;
pub(crate) use rain::SIZES;
pub(crate) use run::Rider;
pub(crate) use sides::Hung;
pub(crate) use trail::{Deed, Rest, Told};
pub(crate) use tree::Tree;
pub use view::{Bead, Frame, Landing};

use crate::puts::Places;
use crate::shape::{at_most, finite_or, held_in};
use crate::solve::FASTEST;
use crate::world::{LONGEST, NOTHING};
use crate::{Thing, World};
use clock::Time;
use fall::Air;
use glam::{Vec2, Vec3};
use now::Now;
use room::Room;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use trail::Trail;

const FINE: f64 = 240.0;
const ROUGH: f64 = 60.0;
const LOOKS: f64 = 60.0;
const DRY: f32 = 5e-5;
const EARTH: f32 = 9.81;
const CROWN: [u8; 2] = [12, 3];

/// Drops that fall, burst where they land, run down, gather and drip. The caller keeps it beside its `World` and saves it with that. It moves only when stepped, and the same calls give the same bits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Drops {
    pub liquid: Liquid,
    /// How fast the air goes, in metres a second.
    pub wind: Vec3,
    /// Where drops keep coming from.
    pub rain: Vec<Rain>,
    /// How much of its radius a drop that has landed loses a second, in metres. 0 keeps it for ever.
    pub dries: f32,
    /// How many seconds a drop may fall before it is gone. 0 lets it fall until it lands: set it where there is nothing under the drops, since one that falls gives way to none.
    pub falls: f32,
    /// The most drops there are at once. For a new one, that which has lain still for longest goes; if none lies, the new one does not come.
    pub most: u32,
    /// The smaller setting, for a live frame: a quarter as many steps, and fewer drops burst from one.
    pub rough: bool,
    each: Vec<One>,
    named: u32,
    #[serde(with = "clock::bits")]
    looked: f64,
    seen: u64,
    pull: f32,
    felt: Option<(Liquid, f32)>,
    #[serde(with = "clock::bits")]
    left: f64,
    #[serde(with = "clock::bits")]
    gone: f64,
    start: Option<Start>,
    #[serde(default)]
    before: Before,
    #[serde(default)]
    beds: Places,
    #[serde(skip)]
    landings: Vec<Landing>,
    #[serde(skip)]
    trail: Trail,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Start {
    now: Now,
    pace: f64,
}

impl Default for Drops {
    fn default() -> Self {
        Self {
            liquid: Liquid::default(),
            wind: Vec3::ZERO,
            rain: Vec::new(),
            dries: 2e-5,
            falls: 0.0,
            most: 50_000,
            rough: false,
            each: Vec::new(),
            named: 0,
            looked: 0.0,
            seen: 0,
            pull: EARTH,
            felt: None,
            left: 1.0,
            gone: 0.0,
            start: None,
            before: Before::default(),
            beds: Places::default(),
            landings: Vec::new(),
            trail: Trail::default(),
        }
    }
}

pub(crate) struct Shared<'a> {
    pub trail: Trail,
    pub before: &'a Before,
    pub liquid: Under,
}

fn next(named: &mut u32) -> u32 {
    let name = *named;
    *named = named.wrapping_add(1);
    name
}

impl Drops {
    /// Drops for a live frame: `rough`, no more than 2000 at once, and gone some seconds after they have come to lie.
    #[must_use]
    pub fn live() -> Self {
        Self {
            dries: 2.5e-4,
            most: 2000,
            rough: true,
            ..Self::default()
        }
    }

    /// Lets one drop go, as large as a ball of `radius`, and gives its number. None if a number is no good or there is no room.
    pub fn add(&mut self, at: Vec3, radius: f32, velocity: Vec3) -> Option<u32> {
        if !at.is_finite() || !radius.is_finite() || !velocity.is_finite() {
            return None;
        }
        self.part();
        if Room::new(&self.each, self.most).make(&mut self.each, 1, &|_| true) == 0 {
            return None;
        }
        self.each.retain(|one| one.radius > 0.0);
        let [least, most] = SIZES;
        let name = next(&mut self.named);
        let radius = radius.clamp(least, most);
        let at = held_in(at).as_dvec3();
        self.each
            .push(One::new(name, at, radius, at_most(velocity, FASTEST)));
        Some(name)
    }

    pub(crate) fn join(&mut self, at: Vec3, radius: f32, velocity: Vec3) -> bool {
        let room = usize::try_from(self.most).is_ok_and(|most| self.each.len() < most);
        room && self.add(at, radius, velocity).is_some()
    }

    /// Takes all drops away, those that lie as well. `rain` goes on.
    pub fn clear(&mut self) {
        self.part();
        self.each.clear();
        self.landings.clear();
        self.trail.clear();
    }

    /// Moves the drops on by `dt` seconds, at most a twentieth, past, onto and along with what is in `world`, over the same ground as `World::step` was given. Call it after that, with the same `dt`: a thing is taken to have gone evenly from where it was at the last call to where it is.
    pub fn step(&mut self, dt: f32, world: &World, ground: &dyn Fn(Vec2) -> f32) {
        let dt = finite_or(dt, 0.0).clamp(0.0, LONGEST);
        self.landings.clear();
        self.trail.clear();
        self.sane();
        if dt <= 0.0 {
            return;
        }
        self.lets_go(world);
        self.before.meet(world);
        let pace = if self.rough { ROUGH } else { FINE };
        let by = exact(dt) * pace;
        if self.each.is_empty() && self.rain.is_empty() {
            self.pause(by);
            self.before.note(world);
            return;
        }
        let mut before = std::mem::take(&mut self.before);
        before.follow(world, dt);
        let around = Around::new(world, ground, &before, dt);
        self.pull = world.pull().length();
        let mut air = self.air(world, &around, [dt, short(self.time(pace).stop)]);
        for one in &mut self.each {
            if let Wet::Comes(_, into) = one.wet {
                one.wet = Wet::Within(into);
            }
        }
        let (mut now, mut told) = self.begin(&air, pace);
        let mut end = self.time(pace).stop;
        self.gone += by;
        loop {
            let mut time = self.time(pace);
            let whole = self.whole();
            if whole {
                time.stop = 0.0;
            } else if self.gone > SURE {
                let still =
                    !around.moves && air.pools.is_empty() && now.each.iter().all(One::is_even);
                let start = |now| Start { now, pace };
                self.start = still.then(|| start(now.clone()));
            } else {
                break;
            }
            let mut trail = Trail::default();
            let landings = now.advance(&air, time, &mut trail);
            air.soak(&mut now.each, short(time.stop));
            self.tell((landings, trail), told, [short(end), dt]);
            if !whole {
                break;
            }
            told = f32::INFINITY;
            end += 1.0 / pace;
            air.end = short(end);
        }
        self.keep(now);
        self.beds = world.noted(&self.on());
        before.note(world);
        self.before = before;
    }

    fn on(&self) -> BTreeSet<Thing> {
        self.each.iter().filter_map(|one| one.bed?.on).collect()
    }

    fn lets_go(&mut self, world: &World) {
        let beds = std::mem::take(&mut self.beds);
        let mut gone = self.on();
        gone.retain(|on| !world.stays(*on, &beds));
        if gone.is_empty() {
            return;
        }
        self.seen = !self.seen;
        for bed in self.each.iter_mut().filter_map(|one| one.bed.as_mut()) {
            if bed.on.is_some_and(|on| gone.contains(&on)) {
                bed.on = Some(NOTHING.into());
            }
        }
    }

    fn air<'a>(&self, world: &'a World, around: &'a Around<'a>, [dt, end]: [f32; 2]) -> Air<'a> {
        Air {
            around,
            pools: world.pools(),
            liquid: Under::new(self.liquid, self.pull),
            gravity: world.pull(),
            wind: self.wind,
            dries: self.dries,
            falls: exact(self.falls),
            most: self.most,
            crown: if self.rough { CROWN[1] } else { CROWN[0] },
            dt,
            end,
        }
    }

    fn tell(&mut self, (landings, trail): (Vec<Landing>, Trail), told: f32, [end, dt]: [f32; 2]) {
        self.trail.follow(trail, told, [end, dt]);
        let new = landings.into_iter().filter(|own| own.after < told);
        self.landings.extend(new.map(|own| Landing {
            after: (end - own.after).clamp(0.0, dt),
            ..own
        }));
    }

    fn keep(&mut self, now: Now) {
        self.rain = now.rain;
        (self.each, self.named, self.looked) = (now.each, now.named, now.looked);
    }

    fn begin(&mut self, air: &Air, pace: f64) -> (Now, f32) {
        let felt = Some((self.liquid, self.pull));
        let other = std::mem::replace(&mut self.felt, felt) != felt;
        let start = self.start.take().filter(|_| !other);
        if let Some(start) = start.filter(|start| self.goes_on(start, air, pace)) {
            return (start.now, short(self.time(pace).stop));
        }
        self.part();
        (self.mend(air, other), f32::INFINITY)
    }

    fn pause(&mut self, by: f64) {
        self.part();
        self.looked = 0.0;
        self.gone += by;
        while self.whole() {}
        self.part();
    }

    fn time(&self, pace: f64) -> Time {
        Time {
            h: self.left / pace,
            stop: (self.left - self.gone) / pace,
        }
    }

    fn whole(&mut self) -> bool {
        let over = self.gone >= self.left - SURE;
        if over {
            self.gone -= self.left;
            self.left = 1.0;
        }
        over
    }

    fn part(&mut self) {
        self.start = None;
        if self.gone > SURE {
            self.left -= self.gone;
            self.gone = 0.0;
        }
    }

    fn goes_on(&self, start: &Start, air: &Air, pace: f64) -> bool {
        let fits = usize::try_from(self.most).is_ok_and(|most| self.each.len() <= most);
        let same = start.pace.to_bits() == pace.to_bits() && air.around.mark() == self.seen;
        let same = same && fits;
        let mut now = start.now.clone();
        same && {
            now.advance(air, self.time(pace), &mut Trail::default());
            now.each == self.each && now.rain == self.rain
        }
    }

    fn mend(&mut self, air: &Air, other: bool) -> Now {
        Room::new(&self.each, self.most).trim(&mut self.each);
        let mut now = Now {
            each: std::mem::take(&mut self.each),
            rain: std::mem::take(&mut self.rain),
            named: self.named,
            looked: self.looked,
        };
        let view = &air.around.view(0.0);
        now.ride(view, air.dt);
        let seen = air.around.mark();
        if seen != self.seen {
            self.seen = seen;
            let mut trail = Trail::default();
            now.settle(view, [air.dt; 2], &mut trail);
            self.trail.follow(trail, f32::INFINITY, [air.dt; 2]);
        }
        for one in now.each.iter_mut().filter(|_| other) {
            one.asks = true;
        }
        now
    }

    fn sane(&mut self) {
        self.liquid = self.liquid.sound();
        self.wind = at_most(self.wind, FASTEST);
        self.dries = finite_or(self.dries, 0.0).clamp(0.0, 1.0);
        self.falls = finite_or(self.falls, 0.0).max(0.0);
        self.rain.iter_mut().for_each(Rain::sane);
    }

    /// Every drop as it is at the end of the last step, in the order they came.
    pub fn beads(&self) -> impl Iterator<Item = Bead> {
        let liquid = Under::new(self.liquid.sound(), self.pull);
        self.each.iter().map(move |one| Bead::of(one, &liquid))
    }

    /// The drops that landed in the last step, for sounds and for what gets wet, in the order they did.
    #[must_use]
    pub fn landings(&self) -> &[Landing] {
        &self.landings
    }

    /// Pushes what the drops of the last step landed on, if it is light enough to stir: a leaf, a corner of a cloth or a feather, and no crate. What is too heavy is not even woken. Call it after `step`, or not at all, and once. Every drop that lies on what was pushed goes on with it.
    pub fn push(&mut self, world: &mut World) {
        push::push(&self.landings, &mut self.each, &self.before, world);
    }

    pub(crate) fn leave(&mut self, takes: &mut dyn FnMut(&One) -> bool) {
        let mut gone = false;
        for one in &mut self.each {
            if takes(one) {
                one.radius = 0.0;
                gone = true;
            }
        }
        if gone {
            self.part();
            self.each.retain(|one| one.radius > 0.0);
        }
    }

    pub(crate) fn share(&mut self, takes: &mut dyn FnMut(&mut [One], &Shared) -> bool) {
        let shared = Shared {
            trail: std::mem::take(&mut self.trail),
            before: &self.before,
            liquid: Under::new(self.liquid.sound(), self.pull),
        };
        if takes(&mut self.each, &shared) {
            self.part();
            self.each.retain(|one| one.radius > 0.0);
        }
    }

    /// The drops and landings of the last step as plain values: save one beside each frame of a film, and draw the film from those.
    #[must_use]
    pub fn frame(&self) -> Frame {
        Frame {
            beads: self.beads().collect(),
            landings: self.landings.clone(),
        }
    }
}

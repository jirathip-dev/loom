mod flow;
mod grid;
mod lain;
mod matter;
mod plane;
mod strain;
#[cfg(test)]
mod tests;
mod told;

pub use matter::Matter;
pub use told::{Load, Mould};

use crate::drops::{Around, Before, exact, short};
use crate::shape::{FURTHEST, at_most, finite_or, held_in};
use crate::solve::FASTEST;
use crate::water::{Forces, Goers, Skin, beside, count, filled, skin};
use crate::world::LONGEST;
use crate::{Part, Thing, World};
use flow::{Crumb, Flow, Sizes, found, is_second};
use glam::{DVec3, Vec2, Vec3};
use grid::Shares;
use lain::Lain;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use strain::Bearing;

const FINE: f32 = 0.01;
const COARSE: f32 = 0.016;
const FINEST: f32 = 1e-3;
const COARSEST: f32 = 0.1;
const LUMP: f32 = 2e-3;
const BED: f32 = 0.03;
const SWIFT: f32 = 0.4;
const MOST: f64 = 1024.0;
const BESIDE: f32 = 0.05;
const ASIDE: f32 = 8.0;
const WIDE: f32 = 200.0;
const CREEPS: f32 = 0.01;
const SWAYS: f32 = 0.1;
const TREMBLES: f32 = 0.3;
const PATIENCE: f32 = 0.1;
const EAGER: f32 = 0.3;
const SPRINGS: f32 = 2.0;

/// Thick matter that keeps a dent, such as snow, mud or dough: a lump, or a bed under the feet, and no field. It bears a little, gives way under more, and stays as it was left. It slows and marks what comes into it, and is marked by that. The caller keeps it beside its `World` and saves it with that. It moves only when stepped, and the same calls give the same bits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thick {
    pub matter: Matter,
    /// The most there is at once, in cubic metres: no more than that is filled in. A step takes as long as there is matter in it, if any of that moves.
    pub most: f32,
    grain: f32,
    from: Vec3,
    each: Vec<Crumb>,
    forces: Forces,
    before: Before,
    loads: Vec<Load>,
    still: f32,
    lain: Vec<Lain>,
    felt: (Vec3, Matter),
}

fn is_still(squares: impl Iterator<Item = f32>, [whole, most]: [f32; 2]) -> bool {
    let start = [0.0_f32; 3];
    let [count, sum, fastest] = squares.fold(start, |[count, sum, fastest], own| {
        [count + 1.0, sum + own, fastest.max(own)]
    });
    sum <= whole * whole * count && fastest <= most * most
}

fn known(lain: &[Lain], on: Thing) -> bool {
    lain.binary_search_by_key(&on, |own| own.on).is_ok()
}

impl Thick {
    /// None yet, for a film if it is as fine as 0.01: `grain` is how far apart the places are that it is followed by, in metres. What is narrower than two of those is not seen as it is, and the finer it is, the deeper a thing sinks in. Half of that is sixteen times as much work for as much matter.
    #[must_use]
    pub fn new(matter: Matter, grain: f32) -> Self {
        Self {
            matter,
            most: BED,
            grain: finite_or(grain, FINE).clamp(FINEST, COARSEST),
            from: Vec3::ZERO,
            each: Vec::new(),
            forces: Vec::new(),
            before: Before::default(),
            loads: Vec::new(),
            still: 0.0,
            lain: Vec::new(),
            felt: (Vec3::ZERO, matter),
        }
    }

    /// Matter for a live frame: no more than 2 litres of it, 0.016 fine.
    #[must_use]
    pub fn live(matter: Matter) -> Self {
        Self {
            most: LUMP,
            ..Self::new(matter, COARSE)
        }
    }

    /// Fills a form in the world with matter that goes at `velocity`, wherever there is nothing else and none of it yet, and gives how many cubic metres came: less than the form holds where something stands in it, or where that would be more than `most`.
    pub fn fill(
        &mut self,
        form: impl Into<Part>,
        velocity: Vec3,
        world: &World,
        ground: &dyn Fn(Vec2) -> f32,
    ) -> f32 {
        let form = form.into();
        if self.each.is_empty() && form.at.is_finite() {
            self.from = held_in(form.at).round();
        }
        let most = f64::from(finite_or(self.most, 0.0).max(0.0));
        let most = count(most / self.whole() + 0.01);
        let mut before = Before::default();
        before.follow_those(world, 0.0, &|_| true);
        let around = Around::new(world, ground, &before, 0.0);
        let others = self.each.iter().map(|own| own.at);
        let size = (self.grain, most.saturating_sub(self.each.len()), self.from);
        let new = filled(form, size, &around.view(1.0), others);
        let velocity = at_most(velocity, FASTEST);
        let was = self.volume();
        let new = new.into_iter().map(|at| Crumb::new(at, velocity));
        self.each.extend(new);
        self.wake();
        self.volume() - was
    }

    fn whole(&self) -> f64 {
        let grain = f64::from(self.grain);
        grain * grain * grain
    }

    /// Takes all of it away, and wakes what lay on it in the `world` it was stepped in.
    pub fn clear(&mut self, world: &mut World) {
        for (on, _) in std::mem::take(&mut self.forces) {
            world.rouse_thing(on);
        }
        self.each.clear();
        self.loads.clear();
        self.before = Before::default();
        self.wake();
    }

    /// Has it worked out again though it lies still, as when the ground under it has changed.
    pub const fn wake(&mut self) {
        self.still = 0.0;
    }

    /// Whether it lies still and costs next to nothing until something comes to it.
    #[must_use]
    pub fn asleep(&self) -> bool {
        self.still >= PATIENCE
    }

    /// How many cubic metres there were before any of it was packed.
    #[must_use]
    pub fn volume(&self) -> f32 {
        let whole = self.whole();
        short(self.each.iter().fold(0.0, |all, _| all + whole))
    }

    /// How fine it is, in metres.
    #[must_use]
    pub const fn grain(&self) -> f32 {
        self.grain
    }

    /// Moves the matter on by `dt` seconds, at most a twentieth, and pushes what it meets in `world`, over the same ground as `World::step` was given. Call it after that, with the same `dt`: a thing is taken to have gone evenly from where it was at the last call to where it is, and is put where the matter lets it be. What it pushed goes on being pushed as hard through the next step of the world.
    pub fn step(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32) {
        let dt = finite_or(dt, 0.0).clamp(0.0, LONGEST);
        if dt <= 0.0 {
            return;
        }
        self.sane();
        world.number_all();
        let stays = |on: Thing| self.before.stayed(on, world);
        self.forces.retain(|own| stays(own.0));
        self.each.iter_mut().for_each(|own| own.parts(&stays));
        self.before.meet(world);
        let felt = (world.pull(), self.matter);
        if self.felt != felt {
            self.felt = felt;
            self.wake();
        }
        if !self.each.is_empty() && self.sleeps_on(dt, world) {
            let lain = &self.lain;
            self.before.note_but(world, &|on| known(lain, on));
            return;
        }
        if !self.each.is_empty() {
            self.tick(dt, world, ground);
        }
        self.before.note(world);
    }

    fn sane(&mut self) {
        self.matter = self.matter.sound();
        let all = self.each.iter().map(|own| own.at.as_dvec3());
        let [sum, count] = all.fold([DVec3::ZERO; 2], |[sum, count], at| {
            [sum + at, count + DVec3::ONE]
        });
        let middle = (sum / count.max(DVec3::ONE)).as_vec3();
        if middle.length() > ASIDE {
            let by = middle.round();
            self.from += by;
            for own in &mut self.each {
                own.at -= by;
            }
        }
    }

    fn is_calm(&self, world: &World, near: &BTreeSet<Thing>, dt: f32) -> bool {
        near.iter().all(|on| match on {
            Thing::Piece(id) => world.piece(*id).is_none_or(|own| {
                let goes = self.before.motion(*id, own, dt);
                own.asleep() || goes.is_none_or(|goes| goes.most(own.reach) <= CREEPS * dt)
            }),
            Thing::Soft(id) => world.soft(*id).is_none_or(|own| {
                let was = self.before.was(*id, own, dt);
                let goes = was.iter().zip(&own.at);
                let goes = goes.map(|(was, at)| was.distance_squared(*at) / (dt * dt));
                own.asleep() || is_still(goes, [SWAYS, TREMBLES])
            }),
        })
    }

    fn bounds(&self, gains: f32, dt: f32) -> [f32; 2] {
        let speeds = self.each.iter().map(|own| own.velocity.length());
        let own = speeds.fold(0.0, f32::max) + gains;
        [own, own * dt + BESIDE + flow::REACH * self.grain]
    }

    fn near(&self, world: &World, dt: f32) -> (BTreeSet<Thing>, [f32; 2]) {
        let falls = world.pull().length() * dt;
        let mut fast = 0.0;
        loop {
            let [_, round] = self.bounds(falls + SPRINGS * fast, dt);
            let ends = self.each.iter().map(|own| self.from + own.at);
            let (near, faster) = beside(world, &self.before, (ends, round), dt);
            if faster <= fast {
                return (near, [self.bounds(falls, dt)[0], fast]);
            }
            fast = faster;
        }
    }

    fn sleeps_on(&mut self, dt: f32, world: &mut World) -> bool {
        if !self.asleep() {
            return false;
        }
        let stays = |own: &Lain| own.stays(world, dt);
        let (near, _) = self.near(world, dt);
        let lies = near.iter().all(|on| known(&self.lain, *on)) && self.lain.iter().all(stays);
        if lies {
            world.bears(&self.forces);
        } else {
            self.wake();
        }
        lies
    }

    fn tick(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32) {
        let (near, [own, fast]) = self.near(world, dt);
        let steps = self.steps(dt, own.max(fast));
        self.flow(world, ground, (&near, fast), (dt, steps));
        world.beds(&self.forces);
        self.settle(world, &near, dt);
    }

    fn steps(&self, dt: f32, swift: f32) -> f64 {
        let own = f64::from(self.matter.paces(self.grain));
        let swift = f64::from(swift / (SWIFT * self.grain));
        (exact(dt) * own.max(swift) - 1e-3).ceil().clamp(1.0, MOST)
    }

    fn flow(
        &mut self,
        world: &mut World,
        ground: &dyn Fn(Vec2) -> f32,
        (near, fast): (&BTreeSet<Thing>, f32),
        (dt, steps): (f32, f64),
    ) {
        let h = short(exact(dt) / steps);
        let grain = self.grain;
        let of = Sizes {
            from: self.from.as_dvec3(),
            grain,
            h,
            gravity: world.pull(),
            bearing: Bearing::new(self.matter, [grain, h]),
            fast,
        };
        let (mass, wide) = (of.mass(), of.wide());
        self.each
            .sort_by_cached_key(|own| Shares::new(own.at, wide).key);
        let mut before = std::mem::take(&mut self.before);
        let counts = |own: Thing| near.contains(&own);
        let known = (&before, &self.forces);
        let mut goers = Goers::new(world, known, [dt, mass, grain, h, h], &counts);
        goers.lean(world, dt);
        let mut flow = Flow::new(of, self.each.len());
        let mut step = 0.0;
        while step < steps {
            let shares = [short(step / steps), short((step + 1.0) / steps)];
            step += 1.0;
            if flow.is_due() {
                goers.stand_by(shares[0], world);
                let around = found(world, ground, (&mut before, h), near);
                flow.look(&mut self.each, &around, world, &mut goers);
                goers.goes_on(shares);
                goers.meet(&around, world);
            } else {
                if is_second(step) && goers.any_soft() {
                    goers.stand_by(shares[0], world);
                }
                goers.goes_on(shares);
            }
            flow.go(&mut self.each, &mut goers);
        }
        goers.stand_by(1.0, world);
        self.loads = flow.told(&self.each, &goers, (world, dt));
        self.before = before;
        goers.end(short(steps), dt, world, &mut self.forces);
    }

    fn settle(&mut self, world: &mut World, near: &BTreeSet<Thing>, dt: f32) {
        let from = self.from;
        self.each.retain(|own| {
            let far = (from + own.at).abs().max_element();
            own.at.length() <= WIDE && far <= FURTHEST
        });
        let bedded = |on: &Thing| matches!(on, Thing::Soft(_)) && world.is_bedded(*on);
        let rests = near.iter().all(|on| world.lies(*on) || bedded(on));
        let stirred = near.iter().any(bedded);
        let most = if stirred { TREMBLES } else { CREEPS };
        let goes = self.each.iter().map(|own| own.velocity.length_squared());
        if rests && is_still(goes, [CREEPS, most]) && self.is_calm(world, near, dt) {
            self.still += if stirred { dt * EAGER } else { dt };
        } else {
            self.wake();
        }
        if self.asleep() {
            self.each.iter_mut().for_each(Crumb::stop);
            for on in near {
                if let Thing::Soft(id) = on {
                    world.lay(*id);
                }
            }
            let (near, _) = self.near(world, LONGEST);
            let each = near.into_iter().filter_map(|on| Lain::new(on, world));
            self.lain = each.collect();
        }
    }

    /// Every place on the outside of things that it touched in the last step, and how hard it pressed there: for what gets dirty, and for sounds.
    #[must_use]
    pub fn loads(&self) -> &[Load] {
        &self.loads
    }

    /// The outside of the matter as it is now, to draw it. It is made when asked for.
    #[must_use]
    pub fn skin(&self) -> Skin {
        let places = self.each.iter().map(|own| own.at);
        skin(&places.collect::<Vec<_>>(), self.grain, self.from)
    }

    /// The outside of the matter and what it touched in the last step as plain values: save one beside each frame of a film, and draw the film from those.
    #[must_use]
    pub fn frame(&self) -> Mould {
        Mould {
            skin: self.skin(),
            loads: self.loads.clone(),
        }
    }
}

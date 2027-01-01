use super::goer::Goer;
use super::goers::Goers;
use crate::shape::at_most;
use crate::solve::FASTEST;
use crate::{Piece, PieceId, Soft, SoftId, Thing, World};
use glam::Vec3;

const STIRS: f32 = 0.01;
const SHIFTS: f32 = 2.0;
const LIFTS: f32 = 0.5;
/// How many times as much faster as by falling alone a thing gets in a step in which it hits nothing.
pub const EASES: f32 = 2.0;
const ROCKS: f32 = 0.2;
const LOSES: f32 = 6.0;
const MOST: f32 = 4.0;
const TURNS: f32 = 200.0;

/// How hard the water is taken to push each thing in the next step of the world, in their order: in newtons and in newton metres about its middle, with how hard it did push in the last one after that, or in newtons on each place of a soft one.
pub type Forces = Vec<(Thing, Vec<Vec3>)>;

pub fn force_on(forces: &Forces, on: Thing) -> Option<&Vec<Vec3>> {
    let at = forces.binary_search_by_key(&on, |own| own.0).ok()?;
    Some(&forces.get(at)?.1)
}

fn lasting(now: Vec3, was: Vec3) -> Vec3 {
    let [new, old] = [now, was].map(Vec3::length_squared);
    if now.dot(was) <= 0.0 {
        return Vec3::ZERO;
    }
    let least = if new < old { now } else { was };
    let way = if new < old { was } else { now };
    way * (least.dot(way) / way.length_squared()).clamp(0.0, 1.0)
}

fn pushed(speed: Vec3, by: Vec3, most: f32) -> Vec3 {
    if by == Vec3::ZERO {
        speed
    } else {
        at_most(speed + by, most.max(speed.length()))
    }
}

fn goes_on(after: Vec3, [goes, fast]: [Vec3; 2], eases: f32) -> (Vec3, Vec3) {
    let hit = after - goes;
    let hit = hit - at_most(hit, eases);
    if hit.dot(goes) >= 0.0 || fast == Vec3::ZERO {
        (after, fast)
    } else if hit.dot(goes + fast) >= 0.0 {
        (after - hit, fast)
    } else {
        let way = hit.normalize_or_zero();
        (after, fast - way * fast.dot(way).max(0.0))
    }
}

fn bear(piece: &mut Piece, force: &[Vec3]) {
    if let [push, turn, ..] = force {
        piece.bear([*push, *turn]);
    }
}

fn borne(soft: &Soft, force: Vec3, pull: Vec3) -> Vec3 {
    let square = pull.length_squared();
    if square > 0.0 {
        pull * (force.dot(pull) / (soft.mass() * square)).clamp(-1.0, 0.0)
    } else {
        Vec3::ZERO
    }
}

fn lifted(push: Vec3, mass: f32, pull: Vec3) -> f32 {
    let weighs = mass * pull.length_squared();
    if weighs > 0.0 {
        -push.dot(pull) / weighs
    } else {
        0.0
    }
}

struct Pushed<'a> {
    was: Option<&'a Vec<Vec3>>,
    now: Vec<Vec3>,
    dt: f32,
    lies: bool,
}

impl Pushed<'_> {
    fn same(&self) -> Vec<Vec3> {
        self.was.cloned().unwrap_or_default()
    }

    fn on_piece(&self, most: f32, reach: f32) -> Vec<Vec3> {
        let [push, turn] = self.now.as_slice() else {
            return self.same();
        };
        let old = |at: usize| self.was.and_then(|own| own.get(at)).copied();
        let [one, two] = [old(2), old(3)].map(Option::unwrap_or_default);
        let goes = at_most(lasting(*push, one), most);
        let turns = at_most(lasting(*turn, two), most * reach);
        vec![goes, turns, *push, *turn]
    }

    fn sleeps(&self, [was, now]: [Vec3; 2], pull: Vec3) -> bool {
        let by = (now - was).length();
        let square = pull.length_squared();
        let [was, now] = [was, now].map(|own| -own.dot(pull));
        let holds = was > 0.0 && now > LIFTS * was;
        by * self.dt < STIRS || self.lies && holds && by * by < square * SHIFTS
    }

    fn rocks(&self, piece: &mut Piece, pull: Vec3) {
        let push = self.now.first().copied().unwrap_or_default();
        let share = lifted(push, piece.mass(), pull).clamp(0.0, 1.0);
        let fast = piece.velocity.length() + piece.spin.length() * piece.reach;
        if fast < ROCKS {
            let keeps = 1.0 / (1.0 + self.dt * LOSES * share);
            piece.velocity *= keeps;
            piece.spin *= keeps;
        }
    }

    fn leave_piece(&self, id: PieceId, goer: &Goer, world: &mut World) -> Vec<Vec3> {
        let pull = world.pull();
        let gravity = pull.length();
        let eases = EASES * gravity * self.dt;
        let Some(piece) = world.own(id).filter(|own| own.mass() > 0.0) else {
            return Vec::new();
        };
        let force = self.on_piece(piece.mass() * gravity * MOST, piece.reach);
        if piece.asleep() {
            let raw = |of: &[Vec3]| of.get(2).copied().unwrap_or_default();
            let old = self.was.map_or(Vec3::ZERO, |own| raw(own));
            let each = [old, raw(&force)].map(|own| own / piece.mass());
            if self.sleeps(each, pull) {
                let same = self.same();
                piece.let_go();
                bear(piece, &same);
                return same;
            }
            world.wake(id);
        }
        let Some(piece) = world.own(id) else {
            return Vec::new();
        };
        if let [goes, turns] = goer.fast.as_slice() {
            let was = goer.goes.first().copied().unwrap_or_default();
            let (from, by) = goes_on(piece.velocity, [was, *goes], eases);
            if from != piece.velocity {
                piece.spin = goer.spins(self.dt).unwrap_or(piece.spin);
            }
            piece.velocity = pushed(from, by, FASTEST);
            piece.spin = pushed(piece.spin, *turns, TURNS);
            if self.lies {
                self.rocks(piece, pull);
            }
        }
        bear(piece, &force);
        force
    }

    fn laden(&self, soft: &Soft, pull: Vec3) -> Vec<f32> {
        let square = pull.length_squared();
        if !self.lies || square <= 0.0 || soft.web().is_none() {
            return Vec::new();
        }
        let each = self.now.iter().map(|push| push.dot(pull) / square);
        let whole: f32 = each.clone().sum();
        let down: f32 = each.clone().map(|own| own.max(0.0)).sum();
        if whole <= 0.0 {
            return Vec::new();
        }
        each.map(|own| own.max(0.0) * (whole / down)).collect()
    }

    fn leave_soft(&self, id: SoftId, goer: &Goer, world: &mut World) -> Vec<Vec3> {
        let pull = world.pull();
        let Some(soft) = world.own_soft(id) else {
            return Vec::new();
        };
        let force: Vec3 = self.now.iter().sum();
        let borne = borne(soft, force, pull);
        let laden = self.laden(soft, pull);
        let each = laden.iter().copied().chain(std::iter::repeat(0.0));
        let each = soft.masses().iter().zip(each);
        let force: Vec<Vec3> = each
            .map(|(mass, laden)| borne * *mass + pull * laden)
            .collect();
        if soft.asleep() {
            let zero = Vec3::ZERO;
            let old = self
                .was
                .into_iter()
                .flatten()
                .chain(std::iter::repeat(&zero));
            let mut each = force.iter().zip(old).zip(soft.masses());
            if each.all(|((new, old), mass)| self.sleeps([*old / *mass, *new / *mass], pull)) {
                return self.same();
            }
            let _ = world.woken_soft(id);
        }
        let Some(soft) = world.own_soft(id) else {
            return Vec::new();
        };
        soft.borne += borne;
        let eases = EASES * pull.length() * self.dt;
        let more = goer.off.iter().zip(&goer.pushed);
        for ((speed, own), (off, push)) in soft
            .speeds
            .iter_mut()
            .zip(goer.goes.iter().zip(&goer.fast))
            .zip(more)
        {
            let (from, fast) = goes_on(*speed, [*own.0, *own.1], eases);
            *speed = pushed(from, fast, FASTEST);
            if self.lies && *push != Vec3::ZERO {
                *speed = at_most(*speed, (*own.0 + *off / self.dt).length());
            }
        }
        soft.lade(laden);
        force
    }
}

impl Goers {
    /// Leaves all where they came to and as fast as they are by then, and tells how hard the water pushed each in so many steps. That is how hard it goes on to push them all through the next step of the world.
    pub fn end(self, steps: f32, dt: f32, world: &mut World, forces: &mut Forces) {
        let of = self.mass * self.grain / (self.h * self.h * steps);
        let was = std::mem::take(forces);
        let mut each = self.each;
        each.iter_mut().for_each(Goer::settles);
        let leaning = world
            .softs
            .leaning(&each.iter().filter_map(Goer::shifts).collect());
        for mut goer in each {
            let shifts = goer.off.clone();
            if matches!(goer.on, Thing::Soft(id) if leaning.contains(&id.slot)) {
                goer.off.fill(Vec3::ZERO);
            }
            goer.stand(1.0, world);
            goer.off = shifts;
            let push = goer.pushed.iter().map(|push| *push * of);
            let pushed = Pushed {
                was: force_on(&was, goer.on),
                now: push.collect(),
                dt,
                lies: self.lies,
            };
            let force = match goer.on {
                Thing::Piece(id) => pushed.leave_piece(id, &goer, world),
                Thing::Soft(id) => pushed.leave_soft(id, &goer, world),
            };
            if force.iter().any(|own| *own != Vec3::ZERO) {
                forces.push((goer.on, force));
            }
        }
    }
}

impl World {
    pub(crate) fn bears(&mut self, forces: &Forces) {
        let pull = self.pull();
        for (on, force) in forces {
            match on {
                Thing::Piece(id) => {
                    if let Some(piece) = self.own(*id).filter(|own| !own.asleep()) {
                        bear(piece, force);
                    }
                }
                Thing::Soft(id) => {
                    if let Some(soft) = self.own_soft(*id).filter(|own| !own.asleep()) {
                        soft.borne += borne(soft, force.iter().sum(), pull);
                        soft.laden.told = true;
                    }
                }
            }
        }
        self.beds(forces);
    }

    pub(crate) fn beds(&mut self, forces: &Forces) {
        let pull = self.pull();
        let share = |(on, force): &(Thing, Vec<Vec3>)| {
            let (all, mass) = match on {
                Thing::Piece(id) => (*force.get(2)?, self.piece(*id)?.mass()),
                Thing::Soft(id) => (force.iter().sum::<Vec3>(), self.soft(*id)?.mass()),
            };
            Some((*on, lifted(all, mass, pull)))
        };
        let shares: Vec<_> = forces.iter().filter_map(share).collect();
        self.bedded.extend(shares);
    }

    pub(crate) fn is_bedded(&self, thing: Thing) -> bool {
        let own = self.bedded.iter().filter(|own| own.0 == thing);
        own.map(|own| own.1).sum::<f32>() > LIFTS
    }
}

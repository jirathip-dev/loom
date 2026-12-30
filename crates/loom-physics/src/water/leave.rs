use super::goer::Goer;
use super::goers::Goers;
use crate::shape::at_most;
use crate::solve::FASTEST;
use crate::{PieceId, SoftId, Thing, World};
use glam::Vec3;

const STIRS: f32 = 0.01;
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

struct Pushed<'a> {
    was: Option<&'a Vec<Vec3>>,
    now: Vec<Vec3>,
    dt: f32,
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

    fn leave_piece(&self, id: PieceId, goer: &Goer, world: &mut World) -> Vec<Vec3> {
        let gravity = world.pull().length();
        let Some(piece) = world.own(id).filter(|own| own.mass() > 0.0) else {
            return Vec::new();
        };
        let force = self.on_piece(piece.mass() * gravity * MOST, piece.reach);
        if piece.asleep() {
            let raw = |of: &[Vec3]| of.get(2).copied().unwrap_or_default();
            let old = self.was.map_or(Vec3::ZERO, |own| raw(own));
            if (raw(&force) - old).length() * self.dt < STIRS * piece.mass() {
                return self.same();
            }
            world.wake(id);
        }
        let Some(piece) = world.own(id) else {
            return Vec::new();
        };
        if let [goes, turns] = goer.fast.as_slice() {
            piece.velocity = pushed(piece.velocity, *goes, FASTEST);
            piece.spin = pushed(piece.spin, *turns, TURNS);
        }
        if let [push, turn, ..] = force.as_slice() {
            piece.bear([*push, *turn]);
        }
        force
    }

    fn leave_soft(&self, id: SoftId, goer: &Goer, world: &mut World) -> Vec<Vec3> {
        let pull = world.pull();
        let square = pull.length_squared();
        let Some(soft) = world.own_soft(id) else {
            return Vec::new();
        };
        let force: Vec3 = self.now.iter().sum();
        let borne = if square > 0.0 {
            pull * (force.dot(pull) / (soft.mass() * square)).clamp(-1.0, 0.0)
        } else {
            Vec3::ZERO
        };
        let force: Vec<Vec3> = soft.masses().iter().map(|mass| borne * *mass).collect();
        if soft.asleep() {
            let zero = Vec3::ZERO;
            let old = self
                .was
                .into_iter()
                .flatten()
                .chain(std::iter::repeat(&zero));
            let each = force.iter().zip(old).zip(soft.masses());
            let stirs = each.map(|((new, old), mass)| (*new - *old).length() * self.dt / mass);
            if stirs.fold(0.0, f32::max) < STIRS {
                return self.same();
            }
            let _ = world.soft_mut(id);
        }
        let Some(soft) = world.own_soft(id) else {
            return Vec::new();
        };
        soft.borne = borne;
        for (speed, fast) in soft.speeds.iter_mut().zip(&goer.fast) {
            *speed = pushed(*speed, *fast, FASTEST);
        }
        force
    }
}

impl Goers {
    /// Leaves all where they came to and as fast as they are by then, and tells how hard the water pushed each in so many steps. That is how hard it goes on to push them all through the next step of the world.
    pub fn end(self, steps: f32, dt: f32, world: &mut World, forces: &mut Forces) {
        let of = self.mass * self.grain / (self.h * self.h * steps);
        let was = std::mem::take(forces);
        for goer in self.each {
            goer.stand(1.0, world);
            let push = goer.pushed.iter().map(|push| *push * of);
            let pushed = Pushed {
                was: force_on(&was, goer.on),
                now: push.collect(),
                dt,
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

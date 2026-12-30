use super::dense::NEAREST;
use super::goers::{Goers, Grip};
use crate::Thing;
use glam::Vec3;
use std::ops::Range;

/// The outside of something beside a grain, as a plane, in grains.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub on: Option<Thing>,
    pub out: Vec3,
    /// How far along `out` the plane is by the end of the step.
    pub level: f32,
    /// How far it goes in the step.
    pub goes: Vec3,
    /// How much of it is no other wall as well.
    pub counts: f32,
    /// How much nearer to full a grain gets for each grain it goes towards it.
    pub steep: f32,
    /// How far a thing that gives way may yet be pushed by being in the grain's way: no further than the two come at each other. If they were too near each other before, only the grain makes room.
    pub feels: f32,
    /// Where it takes hold of a thing that may give way.
    pub grip: Option<Grip>,
    /// How much work it did on its grain in the step, for a grain that weighs one, in grains a step: if it gives way, by no more than it felt.
    pub work: f32,
}

impl Wall {
    pub fn off(&self, at: Vec3) -> f32 {
        at.dot(self.out) - self.level
    }
}

/// What stands beside each grain.
#[derive(Default)]
pub struct Walls {
    each: Vec<Wall>,
    ends: Vec<usize>,
    gives: bool,
}

impl Walls {
    /// Adds those of the next grain, each with how far off it is.
    pub fn add(&mut self, walls: &mut Vec<(f32, Wall)>) {
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        let from = self.each.len();
        for (_, mut wall) in walls.drain(..) {
            let own = self.each.get(from..).unwrap_or_default().iter();
            let counts = own.map(|own| 1.0 - own.out.dot(wall.out).max(0.0));
            wall.counts = counts.product();
            self.gives |= wall.grip.is_some();
            self.each.push(wall);
        }
        self.ends.push(self.each.len());
    }

    fn range(&self, i: usize) -> Range<usize> {
        let end = |i: usize| self.ends.get(i).copied().unwrap_or(0);
        i.checked_sub(1).map_or(0, end)..end(i)
    }

    pub fn of(&mut self, i: usize) -> &mut [Wall] {
        let range = self.range(i);
        self.each.get_mut(range).unwrap_or_default()
    }

    pub fn beside(&self, i: usize) -> &[Wall] {
        self.each.get(self.range(i)).unwrap_or_default()
    }

    fn push(
        &mut self,
        at: &mut [Vec3],
        goers: &mut Goers,
        asks: impl Fn(usize, &Wall, Vec3) -> f32,
        feels: impl Fn(&Wall, f32) -> f32,
    ) {
        if self.gives {
            for (i, at) in at.iter().enumerate() {
                for wall in self.beside(i) {
                    if let Some(grip) = &wall.grip {
                        let ask = asks(i, wall, *at);
                        if ask != 0.0 {
                            goers.ask(grip, wall.out, feels(wall, ask));
                        }
                    }
                }
            }
            goers.share();
        }
        for (i, at) in at.iter_mut().enumerate() {
            for wall in self.of(i) {
                let gave = wall.grip.map_or(0.0, |grip| goers.gave(&grip, wall.out));
                let ask = asks(i, wall, *at);
                wall.level += gave;
                if ask == 0.0 {
                    wall.goes += wall.out * gave;
                    continue;
                }
                *at += wall.out * (ask + gave);
                let mut felt = ask + gave;
                if let Some(grip) = &wall.grip {
                    felt = feels(wall, ask) + gave;
                    wall.feels -= felt.max(0.0);
                    goers.pushed(grip, wall.out * felt);
                }
                wall.work += felt * (wall.out.dot(wall.goes) + 0.5 * gave);
                wall.goes += wall.out * gave;
            }
        }
    }

    /// Lets each grain that is pressed by `by` push itself off the walls beside it.
    pub fn press(&mut self, at: &mut [Vec3], by: &[f32], goers: &mut Goers) {
        let by = |i: usize| by.get(i).copied().unwrap_or(0.0);
        self.push(at, goers, |i, wall, _| wall.steep * by(i), |_, ask| ask);
    }

    /// Holds each grain off the walls beside it.
    pub fn hold(&mut self, at: &mut [Vec3], goers: &mut Goers) {
        let asks = |_, wall: &Wall, at| (NEAREST - wall.off(at)).max(0.0);
        self.push(at, goers, asks, |wall, ask| ask.min(wall.feels.max(0.0)));
    }

    /// Whether a wall is between two grains: each is behind one of the other's, and those two face away from each other.
    pub fn part(&self, [i, j]: [usize; 2], at: &[Vec3]) -> bool {
        let (own, off) = (self.beside(i), self.beside(j));
        if own.is_empty() || off.is_empty() {
            return false;
        }
        let (Some(one), Some(other)) = (at.get(i), at.get(j)) else {
            return true;
        };
        let mut behind = own.iter().filter(|wall| wall.off(*other) < 0.0);
        behind.any(|wall| {
            let faces = |own: &Wall| own.out.dot(wall.out) < 0.0;
            off.iter().any(|own| faces(own) && own.off(*one) < 0.0)
        })
    }
}

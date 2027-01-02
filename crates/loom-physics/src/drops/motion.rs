use crate::turn::Turn;
use glam::{DQuat, DVec3, Quat, Vec3};
use std::f32::consts::TAU;

const LITTLE: f32 = 1e-3;

/// How a hard piece goes from one place to another in a tick, at one speed and turning evenly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    from: (DVec3, Quat),
    to: (DVec3, Quat),
    turns: Vec3,
}

fn whole(by: Vec3, about: Vec3) -> Vec3 {
    let ways = [about * LITTLE, by].into_iter();
    let way = ways.max_by(|a, b| a.length().total_cmp(&b.length()));
    let way = way.unwrap_or(by).normalize_or_zero();
    by + way * (((about - by).dot(way) / TAU).round() * TAU)
}

impl Motion {
    /// None if it stays where it is. It turned by `about` as much as that says: the two ends alone do not tell how often it went round, nor which way.
    pub fn new(from: (Vec3, Quat), to: (Vec3, Quat), about: Vec3) -> Option<Self> {
        let by = to.1 * from.1.inverse();
        let by = if by.w < 0.0 { -by } else { by };
        let by = by.unit().to_scaled_axis();
        let turns = whole(by, about);
        (from != to || turns != by).then(|| Self {
            from: (from.0.as_dvec3(), from.1),
            to: (to.0.as_dvec3(), to.1),
            turns,
        })
    }

    /// How far round it goes in the whole tick, about an axis that is as long.
    pub const fn turns(&self) -> Vec3 {
        self.turns
    }

    /// Where its middle is and how it is turned after a share of the tick: just where it was told to be at either end.
    pub fn at(&self, when: f32) -> (DVec3, Quat) {
        if when <= 0.0 {
            return self.from;
        }
        if when >= 1.0 {
            return self.to;
        }
        let turn = Quat::from_scaled_axis(self.turns * when) * self.from.1;
        let at = self.from.0.lerp(self.to.0, when.into());
        (at, turn.unit())
    }

    /// How far a place of it that is at `at` then would go in the whole tick.
    pub fn speed(&self, at: DVec3, when: f32) -> Vec3 {
        let off = (at - self.at(when).0).as_vec3();
        (self.to.0 - self.from.0).as_vec3() + self.turns.cross(off)
    }

    /// How far any place of it goes in the whole tick at the most, if none is further than `reach` from its middle.
    pub fn most(&self, reach: f32) -> f32 {
        (self.to.0 - self.from.0).as_vec3().length() + self.turns.length() * reach
    }

    /// How much its speed changes in the whole tick at a place of it that is at `at` then, by turning alone.
    pub fn leans(&self, at: DVec3, when: f32) -> Vec3 {
        let off = (at - self.at(when).0).as_vec3();
        self.turns.cross(self.turns.cross(off))
    }

    /// The most that turning adds to its speed in the share `by` of the tick, seen from `at`, which goes `past` it in that time.
    pub fn bends(&self, (at, when): (DVec3, f32), past: Vec3, by: f32) -> f32 {
        let off = (at - self.at(when).0).as_vec3();
        let turns = self.turns.length() * by;
        turns * (2.0 * past.length() + turns * off.length())
    }

    /// Where a place of it that is at `at` after one share of the tick is after another, and how it has turned since.
    pub fn carries(&self, at: DVec3, [from, to]: [f32; 2]) -> (DVec3, Quat) {
        let [(was, before), (now, after)] = [from, to].map(|when| self.at(when));
        let turn = after.as_dquat() * before.as_dquat().inverse();
        (now + turn * (at - was), DQuat::normalize(turn).as_quat())
    }
}

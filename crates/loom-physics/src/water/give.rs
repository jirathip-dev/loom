use super::dense::REACH;
use super::near::Pairs;
use super::told::{LOUD, facing};
use super::{Mote, Splash, Touch, Water};
use crate::Drops;
use crate::drops::{SIZES, Wet, root, short};
use crate::shape::finite_or;
use glam::{Vec2, Vec3};
use std::collections::BTreeSet;
use std::f32::consts::{PI, TAU};

const ROUND: f32 = 0.8;
const GOLDEN: f32 = 0.381_966;
const EVEN: f32 = 0.754_878;
const SPARE: f32 = 1e-3;

/// How many whole ones there are in so many, and no more than 134 million.
pub fn count(of: f64) -> usize {
    let mut all = 0_u32;
    for bit in (0..27).rev() {
        let next = all | 1 << bit;
        if f64::from(next) <= of {
            all = next;
        }
    }
    usize::try_from(all).unwrap_or(0)
}

fn spread(count: usize) -> impl Iterator<Item = Vec3> {
    let share = 1.0 / short((0..count).fold(0.0, |all, _| all + 1.0));
    let mut own = 0.5;
    (0..count).map(move |_| {
        let high = 1.0 - 2.0 * own * share;
        let wide = (1.0 - high * high).max(0.0).sqrt();
        let way = Vec2::from_angle(TAU * GOLDEN * own) * wide;
        let far = if count > 1 {
            root((own * EVEN).fract(), 3.0)
        } else {
            0.0
        };
        own += 1.0;
        Vec3::new(way.x, high, way.y) * far
    })
}

impl Water {
    fn whole(&self) -> f32 {
        self.grain * self.grain * self.grain
    }

    pub(crate) fn share(&mut self, takes: &mut dyn FnMut(&Touch, f32) -> f32) {
        let whole = self.whole();
        let mut gone = BTreeSet::new();
        let mut left = self.volume();
        let by = std::mem::take(&mut self.told.by);
        for (touch, by) in self.told.touches.iter().zip(by) {
            let most = whole.min(left);
            if most <= 0.0 {
                break;
            }
            let took = takes(touch, most).clamp(0.0, most);
            left -= took;
            self.owes += took;
            if self.owes >= whole && by.is_some_and(|by| gone.insert(by)) {
                self.owes -= whole;
            }
        }
        if left <= 0.0 {
            self.each.clear();
            self.owes = 0.0;
        } else {
            self.lose(&gone);
        }
    }

    pub(super) fn lose(&mut self, gone: &BTreeSet<usize>) {
        if gone.is_empty() {
            return;
        }
        let mut at = 0..;
        self.each
            .retain(|_| at.next().is_none_or(|at| !gone.contains(&at)));
        for own in &mut self.told.by {
            let stays = own.filter(|at| !gone.contains(at));
            *own = stays.map(|at| at - gone.range(..at).count());
        }
    }

    /// Lets the water and the drops beside it become each other: a drop that comes into the water becomes part of it and splashes, which `splashes` tells from then on, and what was thrown off so far that it is all by itself becomes a drop as large, which bursts, runs and dries as any. Nothing is lost by that. Call it once a step, after `Drops::step`, which comes after `Water::step`, and after `Wetness::step` if there is one. A drop stays one while there is no room for more water, and water stays water while there is no room for more drops.
    pub fn mix(&mut self, drops: &mut Drops) {
        self.drink(drops);
        self.shed(drops);
    }

    fn drink(&mut self, drops: &mut Drops) {
        let Some(pool) = self.pool.clone().filter(|_| !self.each.is_empty()) else {
            return;
        };
        let whole = self.whole();
        let most = finite_or(self.most, 0.0).max(0.0) + whole * SPARE;
        let mut all = self.volume();
        let (from, density) = (self.from.as_dvec3(), self.liquid.density);
        drops.leave(&mut |one| {
            let (after, into) = match one.wet {
                Wet::Dry => return false,
                Wet::Comes(after, into) => (Some(after), into),
                Wet::Within(into) => (None, into),
            };
            if into != pool.name {
                return false;
            }
            let (radius, comes) = (one.radius, one.volume());
            let up = one.bed.map_or(Vec3::ZERO, |bed| bed.out * radius);
            let at = one.at() + up.as_dvec3();
            let Some([way, flows]) = pool.face(at, radius).filter(|_| all + comes <= most) else {
                return false;
            };
            let velocity = one.velocity + one.ride;
            let new = count((f64::from(comes) - f64::from(self.owes)) / f64::from(whole));
            all += comes;
            self.owes -= comes;
            let middle = (at - from).as_vec3();
            for off in spread(new) {
                let mut own = Mote::new(middle + off * (radius * ROUND), velocity);
                (own.calm, own.fell) = (true, true);
                self.each.push(own);
                self.owes += whole;
            }
            let past = velocity - flows;
            let normal = facing(way, past);
            let speed = -past.dot(normal);
            if let Some(after) = after.filter(|_| speed >= LOUD) {
                self.told.splashes.push(Splash {
                    on: None,
                    water: true,
                    at: (at - (normal * radius).as_dvec3()).as_vec3(),
                    normal,
                    radius,
                    speed,
                    slide: (past + normal * speed).length(),
                    impulse: comes * density * speed,
                    after,
                });
            }
            true
        });
        let splashes = &mut self.told.splashes;
        splashes.sort_by(|a, b| a.after.total_cmp(&b.after));
    }

    fn shed(&mut self, drops: &mut Drops) {
        let whole = self.whole();
        let radius = root(whole * 3.0 / (4.0 * PI), 3.0);
        if radius > SIZES[1] || self.each.is_empty() {
            return;
        }
        let places: Vec<Vec3> = self.each.iter().map(|own| own.at / self.grain).collect();
        let mut alone = vec![true; places.len()];
        for (i, beside) in Pairs::new(&places, REACH, |_| true).each() {
            for j in beside.iter().chain(beside.first().map(|_| &i)) {
                if let Some(alone) = alone.get_mut(*j) {
                    *alone = false;
                }
            }
        }
        let mut gone = BTreeSet::new();
        let touches: BTreeSet<usize> = self.told.by.iter().flatten().copied().collect();
        let count = self.each.len();
        for ((i, mote), alone) in self.each.iter_mut().enumerate().zip(alone) {
            let waits = alone && touches.contains(&i) && !mote.waits;
            mote.waits = waits;
            if !alone || waits || mote.age <= 0.0 {
                continue;
            }
            let last = gone.len() + 1 == count;
            let holds = if last { whole - self.owes } else { whole };
            let radius = root((holds * 3.0 / (4.0 * PI)).max(0.0), 3.0);
            if drops.join(self.from + mote.at, radius, mote.velocity) {
                gone.insert(i);
                if last {
                    self.owes = 0.0;
                }
            }
        }
        self.lose(&gone);
    }
}

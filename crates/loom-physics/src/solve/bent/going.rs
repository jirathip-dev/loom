use super::{Bent, FASTEST, FASTEST_TURN, Place, even};
use crate::soft::Sail;
use crate::solve::link::{between, skew, turn_by};
use crate::solve::six::{Both, NONE};
use crate::world::number;
use glam::{DMat3, DQuat, DVec3, Vec3};

const TRIES: u8 = 8;

fn at_most(of: DVec3, most: f64) -> DVec3 {
    if of.is_finite() {
        of.clamp_length_max(most)
    } else {
        DVec3::ZERO
    }
}

fn outward(speed: DVec3, off: DVec3) -> DVec3 {
    let way = off.normalize_or_zero();
    way * speed.dot(way).max(0.0)
}

fn furthest(off: Both<DVec3>, room: &DVec3, lies: DQuat) -> f64 {
    let turn = turn_by(off.turns);
    let sides = [-1.0, 1.0];
    let corners = sides.into_iter().flat_map(|x| {
        let along = sides.into_iter().map(move |y| (x, y));
        along.flat_map(|(x, y)| sides.map(|z| DVec3::new(x, y, z)))
    });
    let each = corners.map(|corner| {
        let arm = lies * (corner * *room);
        (off.goes + turn * arm - arm).length()
    });
    each.fold(0.0, f64::max)
}

fn keeps(off: Both<DVec3>, room: &DVec3, lies: DQuat, gives: f64) -> f64 {
    if off.goes.length() + off.turns.length() * room.length() <= gives {
        return 1.0;
    }
    let mut kept = 1.0;
    for _ in 0..TRIES {
        let off = Both {
            goes: off.goes * kept,
            turns: off.turns * kept,
        };
        let far = furthest(off, room, lies);
        if far <= gives {
            return kept;
        }
        kept *= gives / far;
    }
    kept
}

fn nearer(
    own: &Place,
    goal: &Place,
    (sail, room): (&Sail, &Vec3),
    gives: f64,
) -> Option<(Place, Both<DVec3>)> {
    let lies = goal.turn * sail.lies.as_dquat();
    let off = Both {
        goes: own.at - goal.at,
        turns: between(goal.turn, own.turn),
    };
    let kept = keeps(off, &room.as_dvec3(), lies, gives);
    let to = Place {
        at: goal.at + off.goes * kept,
        turn: (turn_by(off.turns * kept) * goal.turn).normalize(),
        speed: own.speed,
    };
    (kept < 1.0).then_some((to, off))
}

impl Bent<'_> {
    fn calm(&self) -> Vec<Both<DVec3>> {
        if !self.goals.is_empty() {
            return self.goals.iter().map(|goal| goal.from.speed).collect();
        }
        if !self.free() {
            return vec![NONE; self.places.len()];
        }
        let each = || self.places.iter().zip(&self.weights);
        let whole: f64 = each().map(|(_, weight)| weight.goes).sum();
        let mean = |of: &dyn Fn(&Place) -> DVec3| {
            each()
                .map(|(own, weight)| of(own) * weight.goes)
                .sum::<DVec3>()
                / whole
        };
        let (middle, goes) = (mean(&|own| own.at), mean(&|own| own.speed.goes));
        let mut spins = DVec3::ZERO;
        let mut hard = DMat3::ZERO;
        for (own, weight) in each() {
            let arm = own.at - middle;
            spins += arm.cross(own.speed.goes - goes) * weight.goes;
            spins += own.speed.turns * weight.turns;
            let by = skew(arm);
            hard = hard - by * by * weight.goes + even(weight.turns);
        }
        let turns = hard.inverse() * spins;
        let calm = |own: &Place| Both {
            goes: goes + turns.cross(own.at - middle),
            turns,
        };
        self.places.iter().map(calm).collect()
    }

    pub(super) fn dull(&mut self, kept: f64) {
        let calm = self.calm();
        for (own, calm) in self.places.iter_mut().zip(calm) {
            let wobble = own.speed - calm;
            own.speed.goes = calm.goes + wobble.goes * kept;
            own.speed.turns = calm.turns + wobble.turns * kept;
        }
    }

    pub(super) fn hold_back(&mut self, h: f64) {
        let most = [f64::from(FASTEST), f64::from(FASTEST_TURN) / h];
        let share = |calm: &Both<DVec3>, own: &Both<DVec3>| {
            let by = *own - *calm;
            let each = [(calm.goes, by.goes), (calm.turns, by.turns)];
            let each = each.into_iter().zip(most).map(|((calm, by), most)| {
                (most - calm.length()).max(0.0) / by.length().max(f64::MIN_POSITIVE)
            });
            each.fold(1.0, f64::min)
        };
        let fast = |of: &Both<DVec3>| share(&NONE, of);
        let free = |held: &[bool], at: usize| held.get(at) == Some(&false);
        let fine = |(at, own): (usize, &Place)| !free(&self.held, at) || fast(&own.speed) >= 1.0;
        if self.places.iter().enumerate().all(fine) {
            return;
        }
        let mut calm = self.calm();
        let whole = calm.iter().map(fast).fold(1.0, f64::min);
        for own in &mut calm {
            *own = Both {
                goes: own.goes * whole,
                turns: own.turns * whole,
            };
        }
        let each = self.places.iter().zip(&calm);
        let kept = each
            .map(|(own, calm)| share(calm, &own.speed))
            .fold(1.0, f64::min);
        for ((own, calm), held) in self.places.iter_mut().zip(calm).zip(&self.held) {
            if !held {
                let by = own.speed - calm;
                own.speed = calm
                    + Both {
                        goes: at_most(by.goes * kept, most[0]),
                        turns: at_most(by.turns * kept, most[1]),
                    };
            }
        }
    }

    pub(super) fn lay(&mut self, h: f64) {
        let on: Vec<Place> = self.places.iter().map(|own| own.on(h)).collect();
        let pairs = self.places.iter().zip(self.places.iter().skip(1));
        let turned = on.iter().zip(on.iter().skip(1));
        let mut off = DVec3::ZERO;
        let mut offs = vec![off];
        for ((tie, (one, next)), (to, after)) in self.ties.iter().zip(pairs).zip(turned) {
            let turn = |from: &Place, to: &Place, arm: DVec3| {
                let arms = [from.turn * arm, to.turn * arm];
                arms[1] - arms[0] - from.speed.turns.cross(arms[0]) * h
            };
            off += turn(one, to, tie.arms[0]) - turn(next, after, tie.arms[1]);
            offs.push(off);
        }
        self.settle(&mut offs);
        for ((own, on), off) in self.places.iter_mut().zip(on).zip(offs) {
            *own = Place {
                at: on.at + off,
                ..on
            };
        }
    }

    fn settle(&self, offs: &mut [DVec3]) {
        let held = self.held.iter().zip(offs.iter()).enumerate();
        let held = held.filter(|(_, (held, _))| **held);
        let held: Vec<(usize, DVec3)> = held.map(|(at, (_, off))| (at, *off)).collect();
        let whole: f64 = self.weights.iter().map(|weight| weight.goes).sum();
        let each = offs.iter().zip(&self.weights);
        let mean = each.map(|(off, weight)| *off * weight.goes).sum::<DVec3>() / whole;
        for (at, off) in offs.iter_mut().enumerate() {
            let before = held.iter().rev().find(|(place, _)| *place <= at);
            let after = held.iter().find(|(place, _)| *place >= at);
            *off -= match (before, after) {
                (Some((from, one)), Some((to, other))) if to > from => {
                    let [part, all] = [at - from, to - from].map(|of| f64::from(number(of)));
                    one.lerp(*other, part / all)
                }
                (Some((_, one)), _) | (None, Some((_, one))) => *one,
                (None, None) => mean,
            };
        }
    }

    pub(super) fn keep_near(&mut self, h: f64, ahead: f64) {
        let gives = self.gives();
        let Some(row) = self.soft.row() else {
            return;
        };
        let rooms = row.sails.iter().zip(&row.rooms);
        let each = self.places.iter_mut().zip(&self.goals).zip(rooms);
        for (((own, goal), room), held) in each.zip(&self.held) {
            let goal = goal.at(ahead);
            if let Some((to, _)) = nearer(&own.on(h), &goal, room, gives).filter(|_| !held) {
                own.speed = Both {
                    goes: (to.at - own.at) / h,
                    turns: between(own.turn, to.turn) / h,
                };
            }
        }
    }

    fn gives(&self) -> f64 {
        f64::from(self.soft.led.as_ref().map_or(0.0, |led| led.gives))
    }

    pub(super) fn stop(&mut self) {
        let gives = self.gives();
        let Some(row) = self.soft.row() else {
            return;
        };
        let rooms = row.sails.iter().zip(&row.rooms);
        let each = self.places.iter_mut().zip(&self.goals).zip(rooms);
        for ((own, goal), room) in each {
            let goal = goal.at(self.passed);
            let Some((to, off)) = nearer(own, &goal, room, gives) else {
                continue;
            };
            let past = own.speed - goal.speed;
            (own.at, own.turn) = (to.at, to.turn);
            own.speed.goes -= outward(past.goes, off.goes);
            own.speed.turns -= outward(past.turns, off.turns);
        }
    }
}

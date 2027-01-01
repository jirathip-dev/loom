use super::{Bent, FASTEST, FASTEST_TURN, Place, even};
use crate::soft::Sail;
use crate::solve::link::{between, skew, turn_by};
use crate::solve::six::{Both, NONE};
use crate::world::number;
use glam::{DMat3, DQuat, DVec3, Vec3};

const TRIES: u8 = 8;
const SPINS: f64 = 2.0;
const HALVES: u16 = 12;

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

/// How much further one place may go off its pose, and from its middle to the corners of what goes along with it, of which none may go further.
pub struct Leash {
    pub left: f64,
    pub arms: [DVec3; 8],
}

const CORNERS: [DVec3; 8] = [
    DVec3::new(-1.0, -1.0, -1.0),
    DVec3::new(-1.0, -1.0, 1.0),
    DVec3::new(-1.0, 1.0, -1.0),
    DVec3::new(-1.0, 1.0, 1.0),
    DVec3::new(1.0, -1.0, -1.0),
    DVec3::new(1.0, -1.0, 1.0),
    DVec3::new(1.0, 1.0, -1.0),
    DVec3::new(1.0, 1.0, 1.0),
];

fn furthest(off: Both<DVec3>, room: &DVec3, lies: DQuat) -> f64 {
    let turn = turn_by(off.turns);
    let each = CORNERS.map(|corner| {
        let arm = lies * (corner * *room);
        (off.goes + turn * arm - arm).length()
    });
    each.into_iter().fold(0.0, f64::max)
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

fn unturned(off: Both<DVec3>, room: &DVec3, lies: DQuat, gives: f64) -> [f64; 2] {
    let goes = (gives / off.goes.length().max(f64::MIN_POSITIVE)).min(1.0);
    let turns = (1..=HALVES).fold(0.0, |kept, half| {
        let more = kept + f64::from(1_u16 << half).recip();
        let off = Both {
            goes: off.goes * goes,
            turns: off.turns * more,
        };
        if furthest(off, room, lies) <= gives {
            more
        } else {
            kept
        }
    });
    [goes, turns]
}

fn nearer(
    own: &Place,
    goal: &Place,
    (sail, room): (&Sail, &Vec3),
    (gives, leans): (f64, bool),
) -> Option<(Place, Both<DVec3>)> {
    let lies = goal.turn * sail.lies.as_dquat();
    let off = Both {
        goes: own.at - goal.at,
        turns: between(goal.turn, own.turn),
    };
    let kept = keeps(off, &room.as_dvec3(), lies, gives);
    if kept >= 1.0 {
        return None;
    }
    let [goes, turns] = if leans {
        unturned(off, &room.as_dvec3(), lies, gives)
    } else {
        [kept; 2]
    };
    let to = Place {
        at: goal.at + off.goes * goes,
        turn: (turn_by(off.turns * turns) * goal.turn).normalize(),
        speed: own.speed,
    };
    Some((to, off))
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
        let turns = f64::from(FASTEST_TURN) * if self.struck { SPINS } else { 1.0 };
        let most = [f64::from(FASTEST), turns / h];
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

    pub(super) fn onward(&mut self, h: f64) {
        self.passed = self.ahead;
        self.hold_back(h);
        self.lay(h);
        for ((own, goal), held) in self.places.iter_mut().zip(&self.goals).zip(&self.held) {
            if *held {
                *own = goal.at(self.passed);
            }
        }
        self.loose.clone_from(&self.places);
        if !self.goals.is_empty() {
            self.stop();
        }
    }

    fn lay(&mut self, h: f64) {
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
        let gives = (self.gives(), self.leans);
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

    pub(super) fn leashed(&self) -> Vec<Leash> {
        let gives = self.gives();
        let row = self.soft.row();
        let rooms = row
            .into_iter()
            .flat_map(|row| row.sails.iter().zip(&row.rooms));
        let each = self.places.iter().zip(&self.goals).zip(rooms);
        let each = each.map(|((own, goal), (sail, room))| {
            let goal = goal.at(self.passed);
            let (lies, room) = (goal.turn * sail.lies.as_dquat(), room.as_dvec3());
            let off = Both {
                goes: own.at - goal.at,
                turns: between(goal.turn, own.turn),
            };
            if self.leans {
                return Leash {
                    left: (gives - off.goes.length()).max(0.0),
                    arms: [DVec3::ZERO; 8],
                };
            }
            let turn = turn_by(off.turns);
            Leash {
                left: (gives - furthest(off, &room, lies)).max(0.0),
                arms: CORNERS.map(|corner| turn * (lies * (corner * room))),
            }
        });
        each.collect()
    }

    fn gives(&self) -> f64 {
        f64::from(self.soft.led.as_ref().map_or(0.0, |led| led.gives))
    }

    fn stop(&mut self) {
        let gives = (self.gives(), self.leans);
        let Some(row) = self.soft.row() else {
            return;
        };
        let rooms = row.sails.iter().zip(&row.rooms);
        self.stopped = vec![false; self.places.len()];
        let each = self.places.iter_mut().zip(&self.goals).zip(rooms);
        let each = each.zip(&self.held).zip(&mut self.stopped);
        for ((((own, goal), room), held), stopped) in each {
            let goal = goal.at(self.passed);
            let to = nearer(own, &goal, room, gives).filter(|_| !held);
            let Some((to, off)) = to else {
                continue;
            };
            *stopped = true;
            let past = own.speed - goal.speed;
            (own.at, own.turn) = (to.at, to.turn);
            own.speed.goes -= outward(past.goes, off.goes);
            own.speed.turns -= outward(past.turns, off.turns);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{furthest, keeps, nearer, unturned};
    use crate::soft::Sail;
    use crate::solve::link::{Place, between, turn_by};
    use crate::solve::six::{Both, NONE};
    use glam::{DQuat, DVec3, Quat, Vec3};

    const ROOM: DVec3 = DVec3::new(0.03, 0.02, 0.01);
    const GIVES: f64 = 0.06;

    fn off(goes: f64, turns: f64) -> Both<DVec3> {
        Both {
            goes: DVec3::Z * goes,
            turns: DVec3::X * turns,
        }
    }

    #[test]
    fn what_leans_turns_back_before_it_goes_back_and_goes_no_further_than_it_may() {
        for (far, turned, goes) in [
            (0.045, 1.5, 1.0),
            (0.059, 1.5, 1.0),
            (0.03, 3.0, 1.0),
            (0.12, 0.5, 0.5),
            (0.0, 9.0, 1.0),
        ] {
            let off = off(far, turned);
            let kept = unturned(off, &ROOM, DQuat::IDENTITY, GIVES);
            assert!((kept[0] - goes).abs() < 1e-12, "{far} {turned}: {kept:?}");
            let at = |turns: f64| {
                let own = Both {
                    goes: off.goes * kept[0],
                    turns: off.turns * turns,
                };
                furthest(own, &ROOM, DQuat::IDENTITY)
            };
            assert!(at(kept[1]) <= GIVES + 1e-12, "{far} {turned}: {kept:?}");
            let more = kept[1] + 1.0 / 2048.0;
            assert!(more > 1.0 || at(more) > GIVES, "{far} {turned}: {kept:?}");
        }
    }

    #[test]
    fn only_what_leans_stays_as_far_off_its_pose_as_it_was() {
        let sail = Sail {
            lies: Quat::IDENTITY,
            broad: 0.0,
            edge: 0.0,
        };
        let goal = Place {
            at: DVec3::ONE,
            turn: DQuat::IDENTITY,
            speed: NONE,
        };
        let off = off(0.05, 1.0);
        let own = Place {
            at: goal.at + off.goes,
            turn: turn_by(off.turns),
            speed: NONE,
        };
        let room = ROOM.as_vec3();
        let to = |leans: bool| {
            nearer(&own, &goal, (&sail, &room), (GIVES, leans))
                .unwrap()
                .0
        };
        let kept = keeps(off, &ROOM, DQuat::IDENTITY, GIVES);
        assert!(kept < 0.99);
        let [even, leant] = [false, true].map(to);
        assert!((even.at - goal.at).distance(off.goes * kept) < 1e-9);
        assert!(between(goal.turn, even.turn).distance(off.turns * kept) < 1e-6);
        assert!(leant.at.distance(own.at) < 1e-12);
        assert!(between(goal.turn, leant.turn).length() < kept);
        let near = (GIVES * 2.0, true);
        assert!(nearer(&own, &goal, (&sail, &Vec3::ZERO), near).is_none());
    }
}

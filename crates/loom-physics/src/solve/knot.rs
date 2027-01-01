use super::Step;
use super::bent::Bends;
use super::hold::{Hold, Pushed, Speeds};
use super::lean::leaning;
use super::side::{Bodies, Side, bends};
use crate::soft::{Against, Cross, Dab, Dabs, Load, SWIFT, Strip, crosses};
use crate::world::index;
use glam::{DVec3, Vec3};
use std::collections::BTreeMap;

const SWEEPS: u16 = 200;
const MOST: u16 = 600;
const LOOKS: u8 = 6;
const LEVEL: f64 = 1e-4;
const MARGIN: f64 = 0.004;
const MISS: f64 = 5e-5;
const NEARS: f64 = 0.5;
const RUBS: f64 = 0.5;

type Name = [u32; 2];

/// Two bendy things that are near each other: where they meet is looked for anew in each part of a step, along the way that they are about to go, and all of it is solved together.
pub struct Knot<'a> {
    dabs: &'a mut Dabs,
    sides: [Side; 2],
    holds: Vec<Hold>,
    told: BTreeMap<Name, Dab>,
    left: u16,
    leant: bool,
    cut: u8,
}

fn short(of: f64) -> f32 {
    DVec3::splat(of).as_vec3().x
}

fn swift(far: f32) -> bool {
    far > SWIFT
}

fn level(change: f64) -> bool {
    (0.0..LEVEL).contains(&change)
}

impl<'a> Knot<'a> {
    pub fn new(dabs: &'a mut Dabs, [one, other]: [Strip; 2]) -> Option<Self> {
        let Against::Soft(first) = dabs.other else {
            return None;
        };
        let sides = [
            Side::new(index(first), one),
            Side::new(index(dabs.soft), other),
        ];
        let mut bore = dabs.each.iter().flat_map(|dab| dab.loads);
        let leant = bore.any(|load| load.bore.is_some_and(|bore| bore != Vec3::ZERO));
        Some(Self {
            dabs,
            sides,
            leant,
            holds: Vec::new(),
            told: BTreeMap::new(),
            left: MOST,
            cut: 1,
        })
    }

    pub fn slots(&self) -> [usize; 2] {
        self.sides.each_ref().map(|side| side.slot)
    }

    /// How fast the two come together.
    pub fn coming(&self) -> f32 {
        self.dabs.coming
    }

    /// Cuts each part of a step in so many for this one: what is pushed is kept as for a whole one.
    pub fn cut(&mut self, parts: u8) {
        self.cut = parts;
    }

    pub fn both(&self) -> [Against; 2] {
        [self.dabs.other, Against::Soft(self.dabs.soft)]
    }

    pub fn tie(&mut self, bodies: &mut Bodies, dt: f32) {
        let struck = swift(self.dabs.coming * dt);
        for side in &mut self.sides {
            let body = bodies.get_mut(side.slot).and_then(Option::as_mut);
            if let Some(body) = body.and_then(|body| body.bends_mut()) {
                body.tie(struck);
                let each = side.strip.ribs.iter();
                let rims = each.map(|rib| rib.on.each_ref().map(|on| body.held_by(on)));
                side.rims = rims.collect();
            }
        }
    }

    fn before(&self) -> BTreeMap<Name, (DVec3, [Pushed; 3])> {
        let each = self.dabs.each.iter().map(|dab| {
            let share = 1.0 / f64::from(self.cut);
            let loads = dab.loads.map(|load| Pushed {
                out: f64::from(load.pushed) * share,
                aside: load.dragged.as_dvec3() * share,
            });
            (dab.names(), (dab.normal.as_dvec3(), loads))
        });
        each.collect()
    }

    fn known(&self) -> BTreeMap<Name, (DVec3, [Pushed; 3])> {
        let each = self.holds.iter();
        each.map(|own| (own.cross.names, own.known())).collect()
    }

    fn look(
        &mut self,
        bodies: &mut Bodies,
        known: &BTreeMap<Name, (DVec3, [Pushed; 3])>,
    ) -> Vec<Cross> {
        for side in &mut self.sides {
            side.lay(bodies);
        }
        let [one, other] = &self.sides;
        let side = |name: Name| known.get(&name).map(|own| own.0);
        crosses([&one.strip, &other.strip], MARGIN, &side)
    }

    fn hold(&self, cross: Cross, bodies: &Bodies) -> Hold {
        Hold::new(cross, self.sides.each_ref(), bodies)
    }

    fn lean(&self, bodies: &mut Bodies, h: f64) -> bool {
        let mut anew = false;
        let leans = leaning(&self.holds, &self.speeds(bodies), h);
        for (side, leans) in self.sides.iter().zip(leans) {
            let body = bodies.get_mut(side.slot).and_then(Option::as_mut);
            let body = body.and_then(|body| body.bends_mut());
            if let Some((body, places)) = body.zip(leans) {
                anew |= body.lean(&places);
            }
        }
        anew
    }

    /// Looks for where they meet, starting from what was pushed there before.
    pub fn warm(&mut self, bodies: &mut Bodies) {
        let known = if self.told.is_empty() {
            self.before()
        } else {
            self.known()
        };
        let found = self.look(bodies, &known).into_iter();
        self.holds = found.map(|cross| self.hold(cross, bodies)).collect();
        self.left = MOST;
        let mut speeds = self.speeds(bodies);
        for hold in &mut self.holds {
            let before = known.get(&hold.cross.names).map(|own| own.1);
            hold.warm(before, &mut speeds);
        }
        self.tell(bodies, &speeds);
    }

    fn speeds(&self, bodies: &Bodies) -> Speeds {
        self.sides.each_ref().map(|side| side.speeds(bodies))
    }

    fn tell(&self, bodies: &mut Bodies, speeds: &Speeds) {
        for (side, speeds) in self.sides.iter().zip(speeds) {
            let body = bodies.get_mut(side.slot).and_then(Option::as_mut);
            if let Some(body) = body.and_then(|body| body.bends_mut()) {
                body.go_as(speeds);
            }
        }
    }

    fn settle(&mut self, speeds: &mut Speeds, on: (f64, bool)) -> f64 {
        let friction = f64::from(self.dabs.friction) * RUBS;
        let mut most = 0.0_f64;
        for _ in 0..SWEEPS.min(self.left) {
            self.left -= 1;
            for hold in &mut self.holds {
                hold.solve(speeds, friction, on);
            }
            let back = self.holds.iter_mut().rev();
            let change = back.map(|hold| hold.solve(speeds, friction, on));
            let change = change.fold(0.0, f64::max);
            most = most.max(change);
            if level(change) {
                break;
            }
        }
        most
    }

    /// Solves all of it, and looks again whether what they now do makes them meet elsewhere, unless all that is asked is to take `back` out what pushed them out of each other. Gives the most that it changed the speed of any.
    pub fn solve(&mut self, bodies: &mut Bodies, h: f64, back: bool) -> f64 {
        let h = h / f64::from(self.cut);
        let mut most = 0.0_f64;
        let mut speeds = self.speeds(bodies);
        let mut last = f64::INFINITY;
        for _ in 0..LOOKS {
            let change = self.settle(&mut speeds, (h, back));
            most = most.max(change);
            self.tell(bodies, &speeds);
            if !back || level(change) || self.left == 0 {
                break;
            }
            let (more, off) = self.more(bodies, &speeds, h);
            last = if self.lean(bodies, h) {
                self.again(bodies);
                speeds = self.speeds(bodies);
                f64::INFINITY
            } else if more || (MISS..=last * NEARS).contains(&off) {
                off
            } else {
                break;
            };
        }
        most
    }

    fn leash(&mut self, bodies: &Bodies) {
        for side in &mut self.sides {
            let body = bends(bodies, side.slot);
            side.leashes = body.map_or_else(Vec::new, Bends::leashes);
        }
    }

    fn again(&mut self, bodies: &Bodies) {
        self.left = MOST;
        self.leash(bodies);
        for hold in &mut self.holds {
            hold.answer(self.sides.each_ref(), bodies);
            hold.measure(self.sides.each_ref(), bodies);
        }
    }

    fn more(&mut self, bodies: &mut Bodies, speeds: &Speeds, h: f64) -> (bool, f64) {
        let known = self.known();
        let found = self.look(bodies, &known).into_iter();
        let new = found.filter(|cross| !known.contains_key(&cross.names));
        let new: Vec<Hold> = new.map(|cross| self.hold(cross, bodies)).collect();
        let more = !new.is_empty();
        self.holds.extend(new);
        let mut off = 0.0_f64;
        for hold in &mut self.holds {
            let normal = hold.cross.normal;
            for ((tip, side), speeds) in hold.tips.iter_mut().zip(&self.sides).zip(speeds) {
                let (miss, ends) = side.missed(tip, speeds, h);
                let moved = ends
                    .zip(tip.ends)
                    .map(|([now, _], [before, _])| now - before);
                let moved = moved.map_or(0.0, |moved| moved.dot(normal).abs());
                off = off.max((miss - tip.miss).dot(normal).abs().max(moved));
                (tip.miss, tip.ends) = (miss, ends);
            }
        }
        (more, off)
    }

    /// Looks how far apart they are where they meet, now that they have moved.
    pub fn go(&mut self, bodies: &Bodies) {
        self.left = MOST;
        self.leash(bodies);
        for hold in &mut self.holds {
            hold.measure(self.sides.each_ref(), bodies);
            for pull in &mut hold.pulls {
                pull.keep();
            }
        }
    }

    /// Whether the two are within reach of each other in this part of a step, or bore on each other of late.
    pub fn is_near(&self) -> bool {
        self.leant || !self.holds.is_empty()
    }

    /// Counts what was pushed in this part of a step.
    pub fn bear(&mut self, bodies: &Bodies) {
        for dab in self.told.values_mut() {
            dab.loads = dab.loads.map(|load| Load {
                bore: load.bore,
                ..Load::default()
            });
        }
        let [one, other] = &self.sides;
        for hold in &self.holds {
            let normal = hold.cross.normal;
            let [from, to] = hold.ends([one, other], bodies);
            let own = self.told.entry(hold.cross.names).or_insert_with(|| {
                let mut each = self.dabs.each.iter();
                let old = each.find(|dab| dab.names() == hold.cross.names);
                let mut dab = Dab::named(hold.cross.names);
                dab.loads = old.map_or(dab.loads, |old| old.loads);
                dab.live.coming = short(hold.coming);
                dab.live.slides = hold.slides.as_vec3();
                dab
            });
            for (load, pull) in own.loads.iter_mut().zip(&hold.pulls) {
                load.pushed = short(pull.now.out);
                load.dragged = pull.now.aside.as_vec3();
            }
            own.ends = [from, to].map(DVec3::as_vec3);
            own.normal = normal.as_vec3();
            own.gap = short((to - from).dot(normal));
            let [here, there] = &hold.tips;
            own.on = [one.grip(here, bodies), other.grip(there, bodies)];
            let pushed: f64 = hold.pulls.iter().map(|pull| pull.now.out).sum();
            own.live.met += ((from + to) * 0.5 * pushed).as_vec3();
            own.live.spent += short(pushed);
        }
    }

    pub fn end(self, step: &Step) {
        let whole = f32::from(self.cut);
        let each = self.told.into_values().map(|mut dab| {
            for load in &mut dab.loads {
                load.pushed *= whole;
                load.dragged *= whole;
            }
            dab
        });
        self.dabs.each = each.collect();
        self.dabs.remember(step);
    }
}

#[cfg(test)]
mod tests {
    use super::{Bodies, Knot, MISS, MOST, swift};
    use crate::soft::{Against, Dab, Dabs, SWIFT, Strip};
    use crate::solve::Step;
    use crate::solve::bent::Bent;
    use crate::solve::six::Both;
    use crate::{Quat, Slice, Soft, Vec3};
    use glam::DVec3;

    const H: f64 = 1.0 / 240.0;
    const THICK: f32 = 0.004;
    const SPIN: Vec3 = Vec3::new(9.0, 0.0, 0.0);

    fn strap(gap: Option<f32>, speed: Vec3, spin: Vec3) -> Soft {
        let turn = Quat::from_rotation_z(gap.map_or(0.0, |_| 1.4));
        let far = Vec3::Z * gap.map_or(0.0, |gap| gap + THICK);
        let ends = [-0.15, 0.15].map(|up| Slice {
            at: turn * (Vec3::Y * up) + far,
            wide: 0.05,
            thick: THICK,
        });
        let mut soft = Soft::bendy(ends, turn * Vec3::X, 300.0, 6);
        for (own, at) in soft.speeds.iter_mut().zip(&soft.at) {
            *own = speed + spin.cross(*at - far);
        }
        soft
    }

    fn dabs(coming: f32) -> Dabs {
        Dabs {
            soft: 1,
            other: Against::Soft(0),
            friction: 0.0,
            each: Vec::new(),
            coming,
            care: false,
            idle: false,
        }
    }

    fn with(both: &mut [Soft; 2], act: impl FnOnce(&mut Knot, &mut Bodies)) -> Dabs {
        led(both, dabs(0.0), act)
    }

    fn led(both: &mut [Soft; 2], mut dabs: Dabs, act: impl FnOnce(&mut Knot, &mut Bodies)) -> Dabs {
        let step = Step {
            h: 1.0 / 240.0,
            count: 1,
            gravity: Vec3::ZERO,
        };
        let strips = both.each_ref();
        let strips = strips.map(|soft| Strip::of(soft, soft.row().unwrap(), &|_, _| Vec3::ZERO));
        let bodies = both.iter_mut().map(|soft| {
            let own: Box<dyn super::super::Body> = Box::new(Bent::new(soft, &step).unwrap());
            Some(own)
        });
        let mut bodies: Vec<_> = bodies.collect();
        let mut knot = Knot::new(&mut dabs, strips).unwrap();
        knot.tie(&mut bodies, step.dt());
        for body in bodies.iter_mut().flatten() {
            body.fall(&step, 0.0);
        }
        knot.warm(&mut bodies);
        act(&mut knot, &mut bodies);
        knot.go(&bodies);
        knot.bear(&bodies);
        knot.end(&step);
        dabs
    }

    fn missed(knot: &Knot) -> f64 {
        let tips = knot.holds.iter().flat_map(|hold| &hold.tips);
        tips.map(|tip| tip.miss.length()).fold(0.0, f64::max)
    }

    fn coming(fast: f32, spin: [f32; 2], gap: f32) -> [Soft; 2] {
        let spin = Vec3::new(spin[0], spin[1], 0.0);
        [
            strap(None, Vec3::ZERO, SPIN),
            strap(Some(gap), Vec3::NEG_Z * fast, spin),
        ]
    }

    #[test]
    fn it_tries_out_where_they_go_until_that_is_what_it_thought() {
        for (fast, spin, gap) in [
            (2.0, [3.0, 9.0], 0.0),
            (9.0, [3.0, 9.0], 0.0),
            (9.0, [60.0, 9.0], 0.01),
        ] {
            let dabs = with(&mut coming(fast, spin, gap), |knot, bodies| {
                assert!(knot.solve(bodies, H, true) > 0.1);
                assert!(missed(knot) > MISS, "{}", missed(knot));
                let mut speeds = knot.speeds(bodies);
                let change = knot.settle(&mut speeds, (H, true));
                assert!(change < 0.004, "{fast} {spin:?}: {change}");
                let speeds = knot.speeds(bodies);
                knot.more(bodies, &speeds, H);
                assert_eq!(knot.more(bodies, &speeds, H), (false, 0.0));
                for body in bodies.iter_mut().flatten() {
                    body.go(1.0 / 240.0);
                }
            });
            for dab in &dabs.each {
                let gap = (dab.ends[1] - dab.ends[0]).dot(dab.normal);
                assert!((dab.gap - gap).abs() < 1e-6, "{} {gap}", dab.gap);
                let pushed: f32 = dab.loads.iter().map(|load| load.pushed).sum();
                let met = dab.ends[0].midpoint(dab.ends[1]) * pushed;
                assert!(
                    dab.live.met.distance(met) < 1e-6 && (dab.live.spent - pushed).abs() < 1e-6
                );
            }
            assert!(dabs.each.iter().any(|dab| dab.live.spent > 0.0));
        }
    }

    #[test]
    fn what_was_pushed_is_known_in_the_next_part_and_each_place_keeps_what_it_bore() {
        let mut both = coming(2.0, [0.0; 2], 0.0);
        let bore = |own: &Dab| {
            let [over, bead] = own.names();
            Vec3::X * f32::from(u8::try_from((over + bead * 3) % 251).unwrap())
        };
        let mut before = with(&mut both.clone(), |_, _| {});
        for dab in &mut before.each {
            dab.loads[1].bore = Some(bore(dab));
        }
        let dabs = led(&mut both, before, |knot, bodies| {
            knot.solve(bodies, H, true);
            knot.left = 3;
            knot.go(bodies);
            assert_eq!(knot.left, MOST);
            assert!(knot.holds.iter().any(|hold| hold.pulls[0].now.out > 0.0));
            for pull in knot.holds.iter().flat_map(|hold| &hold.pulls) {
                assert_eq!(pull.before, pull.now);
            }
            knot.bear(bodies);
        });
        let late = |own: &Dab| own.loads[1].bore.unwrap() / bore(own).x.max(1.0);
        let first = late(&dabs.each[1]).x;
        assert!(first > 0.1 && first < 1.0, "{first}");
        for dab in &dabs.each[1..] {
            assert!((late(dab).x - first).abs() < 1e-4, "{:?}", dab.names());
        }
    }

    #[test]
    fn it_finds_where_they_meet_only_once_they_go_as_they_are_pushed_and_gives_up_in_time() {
        with(&mut coming(20.0, [0.0; 2], 0.005), |knot, bodies| {
            let before = knot.holds.len();
            knot.solve(bodies, H, true);
            assert!(knot.holds.len() > before);
        });
        with(&mut coming(20.0, [60.0, 90.0], 0.0), |knot, bodies| {
            knot.solve(bodies, H, true);
            assert!(knot.left > MOST / 3, "{}", knot.left);
        });
    }

    #[test]
    fn it_tries_nothing_where_nothing_is_changed_or_none_may_be_tried() {
        for (speed, back, left) in [(0.5, true, MOST), (-2.0, false, MOST), (-2.0, true, 1)] {
            with(&mut coming(-speed, [9.0, 0.0], 0.0), |knot, bodies| {
                knot.left = left;
                let change = knot.solve(bodies, H, back);
                assert_eq!(change > 0.0, speed < 0.0);
                assert!(missed(knot) == 0.0, "{speed} {back} {left}");
            });
        }
    }

    #[test]
    fn what_was_pushed_is_kept_as_for_a_whole_part_of_a_step_and_begun_from_for_one_of_its_own() {
        for cut in [1, 4] {
            let mut ends = Vec::new();
            let dabs = with(&mut coming(2.0, [0.0; 2], 0.0), |knot, bodies| {
                knot.cut = cut;
                knot.solve(bodies, H, true);
                ends = knot.known().into_values().map(|own| own.1).collect();
            });
            assert!(ends.iter().any(|own| own[0].out > 0.0));
            let mut each = dabs.clone();
            let strips = [Strip::default(), Strip::default()];
            let mut knot = Knot::new(&mut each, strips).unwrap();
            knot.cut = cut;
            let begun: Vec<_> = knot.before().into_values().map(|own| own.1).collect();
            assert_eq!(begun.len(), ends.len());
            for ((dab, own), begun) in dabs.each.iter().zip(&ends).zip(begun) {
                for ((load, own), begun) in dab.loads.iter().zip(own).zip(begun) {
                    let whole = own.out * f64::from(cut);
                    assert!((f64::from(load.pushed) - whole).abs() <= whole * 1e-6);
                    assert!((begun.out - own.out).abs() <= own.out * 1e-6);
                    assert!(begun.aside.distance(own.aside) < 1e-9);
                }
            }
        }
    }

    #[test]
    fn only_what_is_within_reach_or_bore_of_late_is_near() {
        for (gap, bore, near) in [
            (0.0, None, true),
            (0.5, None, false),
            (0.5, Some(Vec3::ZERO), false),
            (0.5, Some(Vec3::Z), true),
            (0.0, Some(Vec3::Z), true),
        ] {
            let mut before = dabs(0.0);
            let mut dab = Dab::named([1, 2]);
            dab.loads[1].bore = bore;
            before.each.push(dab);
            led(&mut coming(0.0, [0.0; 2], gap), before, |knot, _| {
                assert_eq!(knot.is_near(), near, "{gap} {bore:?}");
            });
        }
    }

    #[test]
    fn only_what_is_met_by_what_comes_from_far_in_a_step_may_turn_twice_as_fast() {
        assert!(!swift(SWIFT) && swift(SWIFT * 1.001));
        let most = SWIFT * 240.0;
        for (fast, turned) in [(most * 0.5, 0.6), (most * 0.99, 0.6), (most * 1.5, 0.9)] {
            let mut both = coming(0.0, [0.0; 2], 0.5);
            led(&mut both, dabs(fast), |_, bodies| {
                let body = bodies[0].as_mut().unwrap();
                let own = body.bends_mut().unwrap();
                let spins = Both {
                    goes: DVec3::ZERO,
                    turns: DVec3::Y * (0.9 / H),
                };
                let count = own.speeds().len();
                own.go_as(&vec![spins; count]);
                body.flush();
                for own in body.bends().unwrap().speeds() {
                    let told = own.turns.length() * H;
                    assert!((told - turned).abs() < 1e-3, "{fast}: {told}");
                }
            });
        }
    }
}

use super::bent::{Bends, Leash, Part};
use super::body::Body;
use super::hold::FIRM;
use super::six::Both;
use crate::soft::{Grip, On, Strip};
use glam::{DMat3, DVec3};

const STOPS: f64 = 1e-6;

pub type Bodies<'a> = [Option<Box<dyn Body + 'a>>];

/// One of the two in a knot: its slot, how it lies, and what moves each end of each cut across it.
pub struct Side {
    pub slot: usize,
    pub strip: Strip,
    pub rims: Vec<[[Part; 2]; 2]>,
    pub leashes: Vec<Leash>,
    stops: Vec<[DVec3; 2]>,
}

/// Where a hold is on one of the two: what of it is pushed there, how far its outside is from its middle, and how all of it and the place itself go for a push.
pub struct Tip {
    pub on: On,
    pub parts: [Part; 2],
    pub roll: DVec3,
    pub gives: Vec<Both<DMat3>>,
    pub own: DMat3,
    /// How far it comes to be from where its speed alone takes it, as it turns and as its pose stops it.
    pub miss: DVec3,
    /// How far it goes in all and how much of its way that took from it, if its pose stops it.
    pub ends: Option<[DVec3; 2]>,
}

fn mixed(rims: [&[[Part; 2]; 2]; 2], on: On) -> [Part; 2] {
    let first = rims[0][0][0].place;
    let mut all = [first, first + 1].map(|place| Part {
        place,
        ..Part::NONE
    });
    let cuts = rims.into_iter().zip([1.0 - on.along, on.along]);
    for ((cut, along), aside) in cuts.zip(on.asides) {
        for (end, aside) in cut.iter().zip([1.0 - aside, aside]) {
            for part in end {
                if let Some(own) = all.iter_mut().find(|own| own.place == part.place) {
                    own.share += part.share * along * aside;
                    own.off += part.off * along * aside;
                }
            }
        }
    }
    all
}

pub fn bends<'b>(bodies: &'b Bodies, slot: usize) -> Option<&'b dyn Bends> {
    bodies.get(slot)?.as_ref()?.bends()
}

impl Side {
    pub fn new(slot: usize, strip: Strip) -> Self {
        Self {
            slot,
            strip,
            rims: Vec::new(),
            leashes: Vec::new(),
            stops: Vec::new(),
        }
    }

    pub fn body<'b>(&self, bodies: &'b Bodies) -> Option<&'b dyn Bends> {
        bends(bodies, self.slot)
    }

    /// Looks where all of it lies and where it is about to go.
    pub fn lay(&mut self, bodies: &mut Bodies) {
        let own = bodies.get_mut(self.slot).and_then(Option::as_mut);
        let Some(body) = own.and_then(|body| body.bends_mut()) else {
            return;
        };
        self.leashes = body.leashes();
        for (rib, rim) in self.strip.ribs.iter_mut().zip(&self.rims) {
            rib.ends = rim.each_ref().map(|parts| body.at(parts));
        }
        body.leap();
        for (rib, rim) in self.strip.ribs.iter_mut().zip(&self.rims) {
            let [here, there] = rib.ends;
            let [one, other] = rim.each_ref().map(|parts| body.at(parts));
            rib.goes = [one - here, other - there];
        }
        self.strip.refine();
        let stops = self.rims.iter().map(|rim| {
            let stop = |parts: &[Part; 2]| body.at(parts) - body.loose_at(parts);
            rim.each_ref().map(stop)
        });
        self.stops = stops.collect();
        body.back();
    }

    pub fn tip(&self, on: On, out: DVec3, bodies: &Bodies) -> Tip {
        let [one, next] = on.cuts.map(|cut| self.rims.get(cut));
        let rims = one.zip(next);
        let mut tip = Tip {
            on,
            parts: rims.map_or([Part::NONE; 2], |(one, next)| mixed([one, next], on)),
            roll: out * on.thick,
            gives: Vec::new(),
            own: DMat3::ZERO,
            miss: DVec3::ZERO,
            ends: None,
        };
        if let Some(body) = self.body(bodies) {
            body.arm(&mut tip.parts, tip.roll);
            (tip.gives, tip.own) = body.answer(&tip.parts);
        }
        tip
    }

    pub fn speeds(&self, bodies: &Bodies) -> Vec<Both<DVec3>> {
        let body = self.body(bodies);
        body.map_or_else(Vec::new, Bends::speeds)
    }

    /// How much further it can go that `way` at a tip when it is pushed there, until its pose stops one of the places that carry it: nowhere if no push moves it.
    pub fn leeway(&self, tip: &Tip, way: DVec3) -> f64 {
        let own = way.dot(tip.own * way);
        if own <= FIRM {
            return 0.0;
        }
        let each = tip.parts.iter().filter_map(|part| {
            let (leash, gives) = (self.leashes.get(part.place)?, tip.gives.get(part.place)?);
            let (goes, turns) = (gives.goes * way, gives.turns * way);
            let speeds = leash.arms.iter().map(|arm| [goes, turns.cross(*arm)]);
            let speeds = speeds.map(|both| both.into_iter().sum::<DVec3>().length());
            let fastest = speeds.fold(0.0, f64::max);
            Some(leash.left / fastest * own)
        });
        each.fold(f64::INFINITY, f64::min)
    }

    /// How far a tip comes to be from where these `speeds` take it in `h` by themselves, and what its pose does to it if that stops it.
    pub fn missed(&self, tip: &Tip, speeds: &[Both<DVec3>], h: f64) -> (DVec3, Option<[DVec3; 2]>) {
        let (goes, stop) = (
            self.strip.by(tip.on),
            tip.on.blend(&|cut| self.stops.get(cut).copied()),
        );
        let miss = goes - stop - tip.speed(speeds) * h;
        (miss, (stop.length() > STOPS).then_some([goes, stop]))
    }

    /// Where the outside of it is at a tip.
    pub fn at(&self, tip: &Tip, bodies: &Bodies) -> DVec3 {
        let body = self.body(bodies);
        let at = body.map_or_else(|| self.strip.at(tip.on), |body| body.at(&tip.parts));
        at + tip.roll
    }

    pub fn grip(&self, tip: &Tip, bodies: &Bodies) -> Grip {
        let body = self.body(bodies);
        body.map_or(Grip::default(), |body| body.grip(&tip.parts, tip.roll))
    }
}

impl Tip {
    pub fn speed(&self, speeds: &[Both<DVec3>]) -> DVec3 {
        let each = self.parts.iter().filter_map(|part| {
            let own = speeds.get(part.place)?;
            Some(own.goes * part.share + own.turns.cross(part.arm))
        });
        each.sum()
    }

    pub fn push(&self, push: DVec3, speeds: &mut [Both<DVec3>]) {
        for (own, gives) in speeds.iter_mut().zip(&self.gives) {
            own.goes += gives.goes * push;
            own.turns += gives.turns * push;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bodies, STOPS, Side, bends, mixed};
    use crate::soft::{Grip, On, Strip};
    use crate::solve::Step;
    use crate::solve::bent::{Bent, Part};
    use crate::{Quat, Slice, Soft, Vec3};
    use glam::DVec3;
    use std::collections::BTreeSet;

    const H: f32 = 1.0 / 240.0;

    fn step(count: u8) -> Step {
        Step {
            h: H,
            count,
            gravity: Vec3::ZERO,
        }
    }

    fn strap(gives: f32, led: bool) -> Soft {
        let ends = [0.0, 0.3].map(|up| Slice {
            at: Vec3::Y * up,
            wide: 0.05,
            thick: 0.004,
        });
        let mut soft = Soft::bendy(ends, Vec3::X, 300.0, 6).held(Vec3::ZERO);
        if led {
            let turn = Quat::from_rotation_x(0.02);
            soft.lead(&|at| turn * at + Vec3::Z * 0.001, gives);
        }
        soft
    }

    fn with(soft: &mut Soft, act: impl FnOnce(&mut Side, &mut Bodies)) {
        let step = step(if soft.rough { 4 } else { 1 });
        let strip = Strip::of(soft, soft.row().unwrap(), &|_, _| Vec3::ZERO);
        let mut bodies: Vec<Option<Box<dyn super::Body>>> = vec![None];
        bodies.push(Some(Box::new(Bent::new(soft, &step).unwrap())));
        let mut side = Side::new(1, strip);
        let body = bodies[1].as_mut().unwrap().bends_mut().unwrap();
        body.tie(false);
        let each = side.strip.ribs.iter();
        let rims = each.map(|rib| rib.on.each_ref().map(|on| body.held_by(on)));
        side.rims = rims.collect();
        bodies[1].as_mut().unwrap().fall(&step, 0.0);
        act(&mut side, &mut bodies);
    }

    fn on(cut: usize) -> On {
        On {
            cuts: [cut * 4, cut * 4 + 4],
            along: 0.3,
            asides: [0.8, 0.9],
            thick: 0.002,
        }
    }

    #[test]
    fn it_knows_how_many_places_of_it_are_pushed() {
        with(&mut strap(0.05, false), |_, bodies| {
            let body = bodies[1].as_mut().unwrap();
            for count in 0..3 {
                assert_eq!(body.hooks(), count);
                assert_eq!(body.hook(Grip::default()), count);
            }
        });
    }

    #[test]
    fn it_looks_where_all_of_it_goes_and_then_that_is_where_it_goes() {
        for led in [false, true] {
            with(&mut strap(0.05, led), |side, bodies| {
                let mut speeds = side.speeds(bodies);
                for (own, far) in speeds.iter_mut().zip(0_u8..) {
                    own.goes.x += 0.3 * f64::from(far);
                    own.turns.z -= 9.0 * f64::from(far);
                }
                let body = bodies[1].as_mut().unwrap();
                body.bends_mut().unwrap().go_as(&speeds);
                side.lay(bodies);
                let ends = |side: &Side| -> Vec<DVec3> {
                    let ribs = side.strip.ribs.iter();
                    ribs.flat_map(|rib| rib.ends).collect()
                };
                let (from, goes) = (ends(side), side.strip.ribs.iter());
                let goes: Vec<DVec3> = goes.flat_map(|rib| rib.goes).collect();
                side.lay(bodies);
                assert_eq!(ends(side), from, "it only looked");
                bodies[1].as_mut().unwrap().go(H);
                side.lay(bodies);
                let most = goes.iter().map(|own| own.length()).fold(0.0, f64::max);
                assert!(most > 1e-3, "{most}");
                for ((from, goes), to) in from.iter().zip(goes).zip(ends(side)) {
                    assert!((*from + goes).distance(to) < 1e-12);
                }
            });
        }
    }

    #[test]
    fn a_push_makes_a_place_as_much_faster_as_it_says_and_the_way_that_it_goes() {
        with(&mut strap(0.05, true), |side, bodies| {
            side.lay(bodies);
            for (cut, out) in [(1, DVec3::Z), (4, DVec3::X), (7, DVec3::new(0.0, 0.6, 0.8))] {
                let tip = side.tip(on(cut), out, bodies);
                let outside = side.strip.at(on(cut)) + out * 0.002;
                assert!(side.at(&tip, bodies).distance(outside) < 1e-9);
                let mut speeds = side.speeds(bodies);
                let (before, push) = (tip.speed(&speeds), out * 1e-3);
                tip.push(push, &mut speeds);
                let by = tip.speed(&speeds) - before;
                assert!(by.distance(tip.own * push) < 1e-9, "{cut}: {by}");
                assert!(by.dot(push) > 0.0, "{cut}: {by}");
                assert!(speeds[0].goes == DVec3::ZERO || cut > 0);
                let share: f64 = tip.parts.iter().map(|part| part.share).sum();
                assert!((share - 1.0).abs() < 1e-6, "{cut}: {share}");
                let grip = side.grip(&tip, bodies);
                assert_eq!(grip.roll, (out * 0.002).as_vec3());
            }
        });
        let mut soft = strap(0.05, true);
        let copy = soft.clone();
        with(&mut soft, |side, bodies| {
            side.lay(bodies);
            let tip = side.tip(on(5), DVec3::Z, bodies);
            let grip = side.grip(&tip, bodies);
            let told = copy.at(&grip.on).as_dvec3() + grip.roll.as_dvec3();
            assert!(told.distance(side.at(&tip, bodies)) < 1e-6);
        });
    }

    #[test]
    fn a_rough_one_goes_each_part_of_a_step_by_itself_once_another_is_near() {
        let mut soft = strap(0.05, false);
        soft.rough = true;
        soft.speeds.fill(Vec3::X);
        with(&mut soft, |side, bodies| {
            side.lay(bodies);
            let goes = side.strip.by(on(7)).x;
            assert!(goes < f64::from(H) && goes > f64::from(H) * 0.2, "{goes}");
        });
    }

    #[test]
    fn where_it_is_held_no_push_moves_it_so_it_goes_no_way_there() {
        with(&mut strap(0.05, true), |side, bodies| {
            side.lay(bodies);
            side.leashes = bodies[1].as_ref().unwrap().bends().unwrap().leashes();
            for along in [0.0, 1e-9] {
                let held = On { along, ..on(0) };
                let tip = side.tip(held, DVec3::Z, bodies);
                assert_eq!(side.leeway(&tip, DVec3::Z), 0.0, "{along}");
            }
            let tip = side.tip(on(5), DVec3::Z, bodies);
            let far = side.leeway(&tip, DVec3::Z);
            assert!(far.is_finite() && far > 0.0, "{far}");
        });
    }

    #[test]
    fn what_its_pose_stops_is_told_apart_from_what_only_turns_as_it_goes() {
        for (fast, stopped) in [(0.0, false), (9.0, true)] {
            with(&mut strap(0.004, true), |side, bodies| {
                let mut speeds = side.speeds(bodies);
                for own in speeds.iter_mut().skip(1) {
                    own.goes.z += fast;
                }
                let body = bodies[1].as_mut().unwrap();
                body.bends_mut().unwrap().go_as(&speeds);
                side.lay(bodies);
                let tip = side.tip(on(6), DVec3::Z, bodies);
                let h = f64::from(H);
                let (miss, ends) = side.missed(&tip, &speeds, h);
                assert_eq!(ends.is_some(), stopped, "{fast}: {ends:?}");
                assert!(miss.length() < 1e-3, "{fast}: {miss}");
                let [goes, stop] = ends.unwrap_or([side.strip.by(tip.on), DVec3::ZERO]);
                assert!((tip.speed(&speeds) * h + miss + stop).distance(goes) < 1e-12);
                assert!(!stopped || stop.z < -0.01, "{stop}");
                for (least, told) in [(1.0, false), (1.01, true)] {
                    side.stops.fill([DVec3::X * STOPS * least; 2]);
                    let (_, ends) = side.missed(&tip, &speeds, h);
                    assert_eq!(ends.is_some(), told, "{least}");
                }
            });
        }
    }

    #[test]
    fn what_leans_on_its_pose_goes_for_a_push_but_turns_no_more_for_it() {
        for fast in [0.0, 9.0] {
            with(&mut strap(0.004, true), |side, bodies| {
                let mut speeds = side.speeds(bodies);
                for own in speeds.iter_mut().skip(1) {
                    (own.goes.z, own.turns) = (own.goes.z + fast, DVec3::Z * fast);
                }
                bodies[1]
                    .as_mut()
                    .unwrap()
                    .bends_mut()
                    .unwrap()
                    .go_as(&speeds);
                side.lay(bodies);
                let turns = |bodies: &Bodies| {
                    let gives = side.tip(on(6), DVec3::Z, bodies).gives;
                    let each = gives.iter().map(|own| (own.turns * DVec3::Z).length());
                    each.fold(0.0, f64::max)
                };
                let before = turns(bodies);
                let body = bodies[1].as_mut().unwrap().bends_mut().unwrap();
                assert_eq!(body.lean(&BTreeSet::new()), fast > 0.0, "{fast}");
                assert!(
                    !body.lean(&BTreeSet::new()),
                    "{fast}: it was told of already"
                );
                let spins = body.speeds().into_iter().map(|own| own.turns.z.abs());
                assert!(spins.fold(0.0, f64::max) < 1.0, "{fast}");
                let after = turns(bodies);
                assert!(before > 1.0, "{before}");
                assert_eq!(after < before * 1e-3, fast > 0.0, "{before} {after}");
                let tip = side.tip(on(6), DVec3::Z, bodies);
                assert!(DVec3::Z.dot(tip.own * DVec3::Z) > 1.0, "{}", tip.own);
            });
        }
    }

    #[test]
    fn what_leans_may_go_as_far_as_if_it_had_turned_back_already() {
        let mut soft = strap(0.03, true);
        for turn in &mut soft.row_mut().unwrap().turns[1..] {
            *turn = Quat::from_rotation_x(0.5) * *turn;
        }
        with(&mut soft, |side, bodies| {
            let told = |side: &mut Side, bodies: &mut Bodies| {
                side.lay(bodies);
                let tip = side.tip(on(5), DVec3::Z, bodies);
                let places = tip.parts.map(|part| part.place);
                let turns = places.map(|at| (tip.gives[at].turns * DVec3::Z).length());
                let far = side.leeway(&tip, DVec3::Z);
                (BTreeSet::from(places), turns[0].max(turns[1]), far)
            };
            let (places, turned, near) = told(side, bodies);
            let body = bodies[1].as_mut().unwrap().bends_mut().unwrap();
            assert!(body.lean(&places) && !body.lean(&places));
            let (_, turns, far) = told(side, bodies);
            assert!(turned > 1.0 && turns < turned * 1e-3, "{turned} {turns}");
            assert!(far > near + 0.005 && far < 0.045, "{near} {far}");
        });
    }

    #[test]
    fn a_place_goes_on_until_its_pose_stops_it_and_no_further() {
        for (share, stopped) in [(0.9, false), (1.3, true)] {
            with(&mut strap(0.004, true), |side, bodies| {
                side.lay(bodies);
                let tip = side.tip(on(6), DVec3::NEG_Z, bodies);
                let far = side.leeway(&tip, DVec3::NEG_Z);
                assert!(far > 1e-4 && far < 0.01, "{far}");
                let gives = DVec3::NEG_Z.dot(tip.own * DVec3::NEG_Z);
                let mut speeds = vec![
                    super::Both {
                        goes: DVec3::ZERO,
                        turns: DVec3::ZERO
                    };
                    7
                ];
                let h = f64::from(H);
                tip.push(DVec3::NEG_Z * (far * share / gives / h), &mut speeds);
                bodies[1]
                    .as_mut()
                    .unwrap()
                    .bends_mut()
                    .unwrap()
                    .go_as(&speeds);
                let from = side.at(&tip, bodies);
                side.lay(bodies);
                let goes = side.strip.by(on(6)).dot(DVec3::NEG_Z);
                assert!(from.is_finite());
                assert_eq!(goes < far * share * 0.97, stopped, "{goes} of {far}");
            });
        }
        with(&mut strap(0.004, false), |side, bodies| {
            side.lay(bodies);
            let tip = side.tip(on(6), DVec3::Z, bodies);
            assert_eq!(side.leeway(&tip, DVec3::Z), f64::INFINITY);
            let body = side.body(bodies).unwrap();
            assert_eq!(body.posed(&tip.parts), None);
        });
    }

    #[test]
    fn its_pose_goes_at_a_point_as_fast_as_it_was_led() {
        with(&mut strap(0.05, true), |side, bodies| {
            side.lay(bodies);
            let tip = side.tip(on(6), DVec3::Z, bodies);
            let speed = side.body(bodies).unwrap().posed(&tip.parts).unwrap();
            let high = side.strip.at(on(6)).y;
            let wanted = (0.001 + 0.02 * high) / f64::from(H);
            assert!((speed.z - wanted).abs() < wanted * 0.01, "{speed}");
        });
        let mut soft = strap(0.05, false);
        let turn = Quat::from_rotation_y(0.02);
        soft.lead(&|at| turn * at, 0.05);
        with(&mut soft, |side, bodies| {
            side.lay(bodies);
            let tip = side.tip(on(6), DVec3::Z, bodies);
            let speed = side.body(bodies).unwrap().posed(&tip.parts).unwrap();
            let wanted = side.strip.at(on(6)).x * -0.02 / f64::from(H);
            assert!(wanted.abs() > 0.05, "{wanted}");
            assert!((speed.z - wanted).abs() < 0.001, "{speed} {wanted}");
        });
    }

    #[test]
    fn a_point_between_two_cuts_is_held_by_what_holds_these() {
        let part = |place: usize, share: f64| Part {
            place,
            share,
            off: DVec3::X * share,
            ..Part::NONE
        };
        let cut = |place: usize| [[part(place, 0.25), part(place + 1, 0.75)]; 2];
        let told = mixed([&cut(3), &[[part(3, 0.0), part(4, 1.0)]; 2]], on(0));
        assert_eq!(told.map(|own| own.place), [3, 4]);
        assert!((told[0].share - 0.7 * 0.25).abs() < 1e-12);
        assert!((told[1].share - (0.7 * 0.75 + 0.3)).abs() < 1e-12);
        assert!((told[1].off.x - told[1].share).abs() < 1e-12);
        assert!(bends(&[None], 0).is_none() && bends(&[], 0).is_none());
    }
}

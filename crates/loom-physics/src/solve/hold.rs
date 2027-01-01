use super::dab::{PUSH_OUT, SLOP};
use super::side::{Bodies, Side, Tip};
use super::six::Both;
use crate::soft::Cross;
use glam::{DMat3, DVec3};

const CUSHION: f64 = 0.003;
const SLOWS: f64 = 0.015;
const BACK: f64 = 0.2;
const EASES: f64 = 3.0;
/// What a push of a newton second makes less fast than this, in metres a second, is not moved by it: next to a place that is held, what is left is no more than what rounding leaves.
pub const FIRM: f64 = 1e-6;

pub type Speeds = [Vec<Both<DVec3>>; 2];

/// How far apart the two are, or one of them and how far the pose of the other lets that go, and how fast such a pose goes.
#[derive(Clone, Copy)]
pub struct Line {
    pub gap: f64,
    pub posed: [Option<DVec3>; 2],
}

/// What was pushed and dragged there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pushed {
    pub out: f64,
    pub aside: DVec3,
}

/// A line with what it does now and what it did in the part of a step before, which says how much it may drag in this one.
#[derive(Default)]
pub struct Pull {
    pub line: Option<Line>,
    pub now: Pushed,
    pub before: Pushed,
}

/// A place where the two hold each other off.
pub struct Hold {
    pub cross: Cross,
    pub tips: [Tip; 2],
    pub pulls: [Pull; 3],
    pub slides: DVec3,
    pub coming: f64,
}

fn over(of: f64) -> f64 {
    if of > FIRM { 1.0 / of } else { 0.0 }
}

fn aside(of: DVec3, normal: DVec3) -> DVec3 {
    of - normal * of.dot(normal)
}

impl Line {
    fn parting(&self, tips: &[Tip; 2], speeds: &Speeds) -> DVec3 {
        let ([one, other], [own, next]) = (tips, speeds);
        let [here, there] = self.posed;
        let here = here.unwrap_or_else(|| one.speed(own));
        there.unwrap_or_else(|| other.speed(next)) - here
    }

    fn part(&self, tips: &[Tip; 2], push: DVec3, speeds: &mut Speeds) {
        let each = tips.iter().zip(speeds).zip(self.posed);
        for (((tip, speeds), posed), push) in each.zip([-push, push]) {
            if posed.is_none() {
                tip.push(push, speeds);
            }
        }
    }

    fn miss(&self, tips: &[Tip; 2]) -> DVec3 {
        let [one, other] = tips;
        let held = self.posed.iter().any(Option::is_some);
        let stop = |tip: &Tip| {
            tip.ends
                .filter(|_| held)
                .map_or(DVec3::ZERO, |[_, stop]| stop)
        };
        let own =
            |tip: &Tip, posed: Option<DVec3>| posed.map_or(tip.miss + stop(tip), |_| DVec3::ZERO);
        own(other, self.posed[1]) - own(one, self.posed[0])
    }

    fn stopped(self, tips: &[Tip; 2], (gap, h): (f64, f64)) -> Self {
        let each = tips.iter().zip(self.posed);
        let mut ends = each.filter_map(|(tip, posed)| posed.and(tip.ends));
        let Some([goes, _]) = ends.next() else {
            return self;
        };
        Self {
            gap,
            posed: self.posed.map(|posed| posed.map(|_| goes / h)),
        }
    }

    fn gives(&self, tips: &[Tip; 2]) -> DMat3 {
        let each = tips.iter().zip(self.posed);
        let each = each.filter(|(_, posed)| posed.is_none());
        each.fold(DMat3::ZERO, |sum, (tip, _)| sum + tip.own)
    }
}

impl Pushed {
    pub fn all(self, normal: DVec3) -> DVec3 {
        normal * self.out + self.aside
    }
}

fn bias(gap: f64, slop: f64, (h, back): (f64, bool)) -> f64 {
    let nears = gap.clamp(0.0, CUSHION) / SLOWS.max(h) + (gap - CUSHION).max(0.0) / h;
    let deep = if back { (gap + slop).min(0.0) } else { 0.0 };
    nears + (deep * BACK / h).max(-f64::from(PUSH_OUT))
}

impl Pull {
    pub fn keep(&mut self) {
        self.before = self.now;
    }

    fn drag(
        &mut self,
        line: &Line,
        tips: &[Tip; 2],
        normal: DVec3,
        speeds: &mut Speeds,
        friction: f64,
    ) {
        let most = friction * self.before.out;
        let own = line.gives(tips);
        let eases = EASES * (own.x_axis.x + own.y_axis.y + own.z_axis.z) / 3.0;
        let slides = aside(line.parting(tips, speeds), normal);
        let slides = slides + (self.now.aside - self.before.aside) * eases;
        let way = slides.normalize_or_zero();
        let to = self.now.aside - slides * over(way.dot(own * way) + eases);
        let to = to.clamp_length_max(most);
        if to != self.now.aside {
            line.part(tips, to - self.now.aside, speeds);
            self.now.aside = to;
        }
    }
}

impl Hold {
    pub fn new(cross: Cross, [one, other]: [&Side; 2], bodies: &Bodies) -> Self {
        let [here, there] = cross.on;
        let tips = [
            one.tip(here, cross.normal, bodies),
            other.tip(there, -cross.normal, bodies),
        ];
        let mut hold = Self {
            cross,
            tips,
            pulls: Default::default(),
            slides: DVec3::ZERO,
            coming: 0.0,
        };
        hold.measure([one, other], bodies);
        let own = [one, other].map(|side| side.speeds(bodies));
        let lines = hold.pulls.iter().filter_map(|pull| pull.line);
        let speeds = lines.map(|line| line.parting(&hold.tips, &own));
        let closes = |speed: &DVec3| -speed.dot(cross.normal);
        let speed = speeds.max_by(|a, b| closes(a).total_cmp(&closes(b)));
        let speed = speed.unwrap_or(DVec3::ZERO);
        hold.coming = closes(&speed);
        hold.slides = aside(speed, cross.normal);
        hold
    }

    pub fn ends(&self, [one, other]: [&Side; 2], bodies: &Bodies) -> [DVec3; 2] {
        let [here, there] = &self.tips;
        [one.at(here, bodies), other.at(there, bodies)]
    }

    /// Asks anew how each of the two goes for a push.
    pub fn answer(&mut self, sides: [&Side; 2], bodies: &Bodies) {
        for (tip, side) in self.tips.iter_mut().zip(sides) {
            if let Some(body) = side.body(bodies) {
                (tip.gives, tip.own) = body.answer(&tip.parts);
            }
        }
    }

    pub fn measure(&mut self, sides: [&Side; 2], bodies: &Bodies) {
        let normal = self.cross.normal;
        let [from, to] = self.ends(sides, bodies);
        let gap = (to - from).dot(normal);
        let [one, other] = sides;
        let [here, there] = &self.tips;
        let posed = |side: &Side, tip: &Tip| {
            let speed = side.body(bodies)?.posed(&tip.parts)?;
            Some((gap + side.leeway(tip, normal), speed))
        };
        let one = posed(one, here).map(|(gap, speed)| Line {
            gap,
            posed: [Some(speed), None],
        });
        let other = posed(other, there).map(|(gap, speed)| Line {
            gap,
            posed: [None, Some(speed)],
        });
        let free = Line {
            gap,
            posed: [None; 2],
        };
        for (pull, line) in self.pulls.iter_mut().zip([Some(free), one, other]) {
            pull.line = line;
        }
    }

    pub fn slop(&self) -> f64 {
        let [one, other] = self.cross.on;
        f64::from(SLOP).min((one.thick + other.thick) * 0.25)
    }

    /// Starts from what was pushed there in the part of a step before.
    pub fn warm(&mut self, before: Option<[Pushed; 3]>, speeds: &mut Speeds) {
        let normal = self.cross.normal;
        for (pull, before) in self.pulls.iter_mut().zip(before.unwrap_or_default()) {
            let Some(line) = pull.line else { continue };
            pull.now = Pushed {
                out: before.out,
                aside: aside(before.aside, normal),
            };
            pull.keep();
            line.part(&self.tips, pull.now.all(normal), speeds);
        }
    }

    pub fn solve(&mut self, speeds: &mut Speeds, friction: f64, on: (f64, bool)) -> f64 {
        let (normal, slop) = (self.cross.normal, self.slop());
        let tips = &self.tips;
        let mut change = 0.0_f64;
        let apart = self.pulls[0].line.map_or(0.0, |line| line.gap);
        for pull in &mut self.pulls {
            let Some(line) = pull.line else { continue };
            let line = if on.1 {
                line.stopped(tips, (apart, on.0))
            } else {
                line
            };
            pull.drag(&line, tips, normal, speeds, friction);
            let gives = normal.dot(line.gives(tips) * normal);
            if gives <= FIRM {
                continue;
            }
            let miss = if on.1 {
                line.miss(tips).dot(normal) / on.0
            } else {
                0.0
            };
            let speed = line.parting(tips, speeds).dot(normal) + bias(line.gap, slop, on) + miss;
            let was = pull.now.out;
            let most = if line.gap > 0.0 && !on.1 {
                was
            } else {
                f64::MAX
            };
            let by = (was - speed / gives).clamp(0.0, most) - was;
            line.part(tips, normal * by, speeds);
            pull.now.out = was + by;
            change = change.max(by.abs() * gives);
        }
        change
    }

    pub fn known(&self) -> (DVec3, [Pushed; 3]) {
        (
            self.cross.normal,
            self.pulls.each_ref().map(|pull| pull.now),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{BACK, Both, CUSHION, FIRM, Hold, Line, Pull, Pushed, SLOWS, Speeds, bias, over};
    use crate::soft::{Cross, On};
    use crate::solve::bent::Part;
    use crate::solve::dab::{PUSH_OUT, SLOP};
    use crate::solve::side::Tip;
    use glam::{DMat3, DVec3};

    const H: f64 = 1.0 / 240.0;
    const LIGHT: [f64; 2] = [0.5, 2.0];

    fn hold(lines: &[Line]) -> Hold {
        let tip = |light: f64| {
            let own = DMat3::from_diagonal(DVec3::splat(light));
            Tip {
                on: On {
                    thick: 0.01,
                    ..On::default()
                },
                parts: [
                    Part {
                        share: 1.0,
                        ..Part::NONE
                    },
                    Part::NONE,
                ],
                roll: DVec3::ZERO,
                gives: vec![Both {
                    goes: own,
                    turns: DMat3::ZERO,
                }],
                own,
                miss: DVec3::ZERO,
                ends: None,
            }
        };
        let mut hold = Hold {
            cross: Cross {
                names: [0, 0],
                on: [On::default(); 2],
                normal: DVec3::Y,
                gap: 0.0,
            },
            tips: LIGHT.map(tip),
            pulls: <[Pull; 3]>::default(),
            slides: DVec3::ZERO,
            coming: 0.0,
        };
        for (pull, line) in hold.pulls.iter_mut().zip(lines) {
            pull.line = Some(*line);
        }
        hold
    }

    fn line(gap: f64, posed: [Option<DVec3>; 2]) -> Line {
        Line { gap, posed }
    }

    fn at(speeds: [DVec3; 2]) -> Speeds {
        let own = |goes| Both {
            goes,
            turns: DVec3::ZERO,
        };
        speeds.map(|goes| vec![own(goes)])
    }

    fn momentum(speeds: &Speeds) -> DVec3 {
        speeds[0][0].goes / LIGHT[0] + speeds[1][0].goes / LIGHT[1]
    }

    fn settled(hold: &mut Hold, speeds: &mut Speeds, friction: f64, back: bool) {
        for _ in 0..200 {
            for _ in 0..20 {
                hold.solve(speeds, friction, (H, back));
            }
            hold.pulls.iter_mut().for_each(Pull::keep);
        }
        assert!(hold.solve(speeds, friction, (H, back)) < 1e-9);
    }

    #[test]
    fn what_is_near_slows_down_and_what_is_in_each_other_parts_by_and_by() {
        for (gap, back, wanted) in [
            (CUSHION * 0.5, true, CUSHION * 0.5 / SLOWS),
            (CUSHION * 0.5, false, CUSHION * 0.5 / SLOWS),
            (CUSHION + 0.01, true, CUSHION / SLOWS + 0.01 / H),
            (0.0, true, 0.0),
            (-0.0005, true, 0.0),
            (-0.003, true, -0.002 * BACK / H),
            (-0.003, false, 0.0),
            (-9.0, true, -f64::from(PUSH_OUT)),
        ] {
            let told = bias(gap, 0.001, (H, back));
            assert!((told - wanted).abs() < 1e-9, "{gap} {back}: {told}");
        }
        assert!((bias(0.001, 0.001, (0.1, true)) - 0.01).abs() < 1e-12);
    }

    #[test]
    fn two_that_come_together_stop_and_keep_their_momentum() {
        let from = [DVec3::Y * 2.0, DVec3::new(0.0, -1.0, 0.0)];
        let mut hold = hold(&[line(0.0, [None; 2])]);
        let mut speeds = at(from);
        let whole = momentum(&speeds);
        settled(&mut hold, &mut speeds, 0.0, true);
        assert!((speeds[0][0].goes - speeds[1][0].goes).length() < 1e-9);
        assert!(momentum(&speeds).distance(whole) < 1e-9);
        assert!((hold.pulls[0].now.out - 1.2).abs() < 1e-9);
        assert_eq!(hold.known().0, DVec3::Y);
        assert_eq!(hold.known().1[0], hold.pulls[0].now);
    }

    #[test]
    fn two_that_part_are_let_go_and_a_push_over_a_gap_does_not_grow_once_they_moved() {
        let mut own = hold(&[line(0.0, [None; 2])]);
        let mut speeds = at([DVec3::NEG_Y, DVec3::Y]);
        settled(&mut own, &mut speeds, 1.0, true);
        assert_eq!(speeds[0][0].goes, DVec3::NEG_Y);
        for (gap, back, pushed) in [
            (0.001, false, false),
            (0.001, true, true),
            (0.0, false, true),
        ] {
            let mut own = hold(&[line(gap, [None; 2])]);
            let mut speeds = at([DVec3::Y, DVec3::NEG_Y]);
            own.solve(&mut speeds, 0.0, (H, back));
            assert_eq!(own.pulls[0].now.out > 0.0, pushed);
        }
    }

    #[test]
    fn they_drag_each_other_until_they_go_as_one_or_as_hard_as_friction_lets_them() {
        for (slide, friction, sticks) in [(0.2, 0.5, true), (9.0, 0.5, false), (0.2, 0.0, false)] {
            let from = [DVec3::Y + DVec3::X * slide, DVec3::NEG_Y];
            let mut hold = hold(&[line(0.0, [None; 2])]);
            let mut speeds = at(from);
            let whole = momentum(&speeds);
            settled(&mut hold, &mut speeds, friction, true);
            let own = hold.pulls[0].now;
            let left = speeds[0][0].goes.x - speeds[1][0].goes.x;
            assert!(momentum(&speeds).distance(whole) < 1e-9);
            assert_eq!(left.abs() < 1e-9, sticks, "{slide} {friction}: {left}");
            let most = friction * own.out;
            if sticks {
                assert!(own.aside.length() < most);
            } else {
                assert!((own.aside.length() - most).abs() < 1e-9 && left > 0.0);
            }
            assert!(own.aside.x >= 0.0 && own.aside.y.abs() < 1e-12);
        }
    }

    #[test]
    fn a_drag_goes_a_quarter_of_the_way_to_what_would_stop_them_and_what_is_thin_may_sink_in_less()
    {
        let mut hold = hold(&[line(0.0, [None; 2])]);
        let mut speeds = at([DVec3::X, DVec3::ZERO]);
        hold.pulls[0].before.out = 9.0;
        hold.solve(&mut speeds, 1.0, (H, true));
        let whole = 1.0 / (LIGHT[0] + LIGHT[1]);
        assert!((hold.pulls[0].now.aside.x - whole * 0.25).abs() < 1e-12);
        for (thick, wanted) in [
            ([5e-4, 0.0], 1.25e-4),
            ([5e-4, 3e-4], 2e-4),
            ([0.1, 0.1], f64::from(SLOP)),
        ] {
            hold.cross.on = thick.map(|thick| On {
                thick,
                ..On::default()
            });
            assert!((hold.slop() - wanted).abs() < 1e-12);
        }
    }

    #[test]
    fn what_hardly_gives_is_not_moved() {
        for (gives, wanted) in [(FIRM, 0.0), (FIRM * 2.0, 0.5 / FIRM), (4.0, 0.25)] {
            assert!((over(gives) - wanted).abs() <= wanted * 1e-12, "{gives}");
        }
    }

    #[test]
    fn a_pose_is_pushed_by_nothing_and_takes_the_other_along() {
        let up = Some(DVec3::Y * 3.0);
        for (posed, wanted) in [([up, None], [0.0, 3.0]), ([None, up], [0.0, 0.0])] {
            let mut hold = hold(&[line(0.0, posed)]);
            let mut speeds = at([DVec3::ZERO; 2]);
            settled(&mut hold, &mut speeds, 0.0, true);
            let told = [0, 1].map(|own| speeds[own][0].goes.y);
            assert!(
                told.iter()
                    .zip(wanted)
                    .all(|(told, own)| (told - own).abs() < 1e-9)
            );
        }
        let down = Some(DVec3::NEG_Y * 3.0);
        let mut hold = hold(&[line(0.0, [None, down])]);
        let mut speeds = at([DVec3::ZERO; 2]);
        settled(&mut hold, &mut speeds, 0.0, true);
        assert!((speeds[0][0].goes.y + 3.0).abs() < 1e-9 && speeds[1][0].goes == DVec3::ZERO);
    }

    #[test]
    fn what_comes_to_be_elsewhere_than_its_speed_says_is_stopped_for_where_it_comes_to_be() {
        for (own, miss, posed, wanted) in [
            (0, 0.001, [None; 2], -0.001),
            (1, 0.001, [None; 2], 0.001),
            (1, 0.001, [None, Some(DVec3::ZERO)], 0.0),
            (0, 0.001, [Some(DVec3::ZERO), None], 0.0),
        ] {
            let mut hold = hold(&[line(0.0, posed)]);
            hold.tips[own].miss = DVec3::Y * miss;
            let mut speeds = at([DVec3::Y * 0.5, DVec3::NEG_Y * 0.5]);
            settled(&mut hold, &mut speeds, 0.0, true);
            let line = hold.pulls[0].line.unwrap();
            let parting = line.parting(&hold.tips, &speeds).y;
            assert!((parting * H + wanted).abs() < 1e-9, "{own}: {parting}");
        }
    }

    #[test]
    fn what_no_push_moves_is_not_pushed_however_far_its_pose_lets_the_other_go() {
        for gap in [0.0, -0.01, f64::INFINITY] {
            for (own, light) in [(0, 0.0), (1, 0.0), (0, FIRM * 1e-9), (1, FIRM * 0.9)] {
                let mut posed = [Some(DVec3::Y * (1.0 - 2.0 * [1.0, 0.0][own])); 2];
                posed[own] = None;
                let mut hold = hold(&[line(gap, posed)]);
                hold.tips[own].own = DMat3::from_diagonal(DVec3::splat(light));
                let from = [DVec3::Y, DVec3::NEG_Y];
                let mut speeds = at(from);
                for back in [true, false] {
                    assert!(hold.solve(&mut speeds, 0.5, (H, back)) <= 0.0);
                    assert_eq!(hold.pulls[0].now, Pushed::default(), "{gap} {light}");
                }
                assert_eq!([0, 1].map(|own| speeds[own][0].goes), from);
            }
        }
    }

    #[test]
    fn one_that_its_pose_stops_is_held_to_where_it_comes_to_be_and_not_to_where_it_may_go() {
        let goes = DVec3::Y * 0.002;
        for (own, posed) in [
            (0, [Some(DVec3::Y * 9.0), None]),
            (1, [None, Some(DVec3::Y * 9.0)]),
        ] {
            let mut hold = hold(&[line(0.0, [None; 2]), line(0.05, posed)]);
            hold.tips[own].ends = Some([goes, DVec3::NEG_Y]);
            for (back, wanted) in [(true, goes.y / H), (false, 9.0)] {
                let own = hold.pulls[1].line.unwrap();
                let own = if back {
                    own.stopped(&hold.tips, (0.001, H))
                } else {
                    own
                };
                let told = own.posed.into_iter().flatten().next().unwrap();
                assert!((told.y - wanted).abs() < 1e-9, "{told}");
                assert!((own.gap - if back { 0.001 } else { 0.05 }).abs() < 1e-12);
            }
            let other = &mut hold.tips[1 - own];
            other.ends = Some([DVec3::ZERO, DVec3::Y * 0.003]);
            let line = |at: usize| hold.pulls[at].line.unwrap().miss(&hold.tips).y.abs();
            assert!((line(1) - 0.003).abs() < 1e-12 && line(0) == 0.0);
        }
    }

    #[test]
    fn it_starts_from_what_was_pushed_before_along_the_way_it_has_now() {
        let mut hold = hold(&[line(0.0, [None; 2])]);
        let mut speeds = at([DVec3::ZERO; 2]);
        let before = Pushed {
            out: 0.4,
            aside: DVec3::new(0.1, 0.7, 0.0),
        };
        hold.warm(Some([before; 3]), &mut speeds);
        let push = DVec3::new(0.1, 0.4, 0.0);
        assert!(speeds[0][0].goes.distance(push * -LIGHT[0]) < 1e-12);
        assert!(speeds[1][0].goes.distance(push * LIGHT[1]) < 1e-12);
        assert_eq!(hold.pulls[0].before, hold.pulls[0].now);
        assert_eq!(hold.pulls[1].now, Pushed::default());
    }
}

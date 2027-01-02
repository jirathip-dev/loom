use super::pace::{Pace, of_late};
use super::{Motion, Motions, Soft, Step};
use crate::Surface;
use crate::meet::Spot;
use crate::turn::Turn;
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SLOP: f32 = 0.001;
const DEEPEST: f32 = 0.01;
const PUSH_OUT: f32 = 3.0;
const DAMPING: f32 = 10.0;
const BOUNCES: f32 = 0.6;
const SAME: f32 = 0.03;
const FACING: f32 = 0.9;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Point {
    pub at: Vec3,
    pub normal: Vec3,
    pub gap: f32,
    own: Vec3,
    pushed: f32,
    dragged: Vec3,
    bore: Option<Vec3>,
    #[serde(skip)]
    live: Live,
}

impl Point {
    fn sound(&self) -> bool {
        let force = self.bore.unwrap_or(Vec3::ZERO);
        let all = [self.at, self.normal, self.own, self.dragged, force];
        all.iter().all(|v| v.is_finite()) && self.gap.is_finite() && self.pushed.is_finite()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Live {
    arms: [Vec3; 2],
    local: [Vec3; 2],
    rest: f32,
    mass: f32,
    aside: [Vec3; 2],
    aside_mass: [f32; 2],
    ends: [Vec3; 2],
    rolls: [Vec3; 2],
    coming: f32,
    most: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Touching {
    pub key: [u32; 4],
    pub points: Vec<Point>,
    pub heard: bool,
    rolled: Vec3,
    twisted: Option<Vec3>,
    friction: f32,
    bounce: f32,
    rolling: f32,
    pace: Pace,
    #[serde(skip)]
    pair: [usize; 2],
    #[serde(skip)]
    soft: Option<Soft>,
    #[serde(skip)]
    taken: Option<f32>,
}

pub fn over(give: f32) -> f32 {
    if give > 0.0 { 1.0 / give } else { 0.0 }
}

impl Live {
    fn turn(&mut self, a: &Motion, b: &Motion) {
        let [one, other] = self.local;
        self.arms = [
            a.turn.turns(one) + self.rolls[0],
            b.turn.turns(other) + self.rolls[1],
        ];
    }

    fn gap(&self, normal: Vec3, a: &Motion, b: &Motion) -> f32 {
        let off = b.at + self.arms[1] - a.at - self.arms[0];
        self.rest + off.dot(normal)
    }

    fn weigh(&mut self, normal: Vec3, a: &Motion, b: &Motion) {
        let [one, other] = self.arms;
        let [u, v] = self.aside;
        [self.mass, self.aside_mass[0], self.aside_mass[1]] =
            [normal, u, v].map(|way| over(a.give(one, way) + b.give(other, way)));
    }
}

fn grip(a: &Motion, b: &Motion) -> Mat3 {
    let turning = a.ease + b.ease;
    if turning.determinant() > 0.0 {
        turning.inverse()
    } else {
        Mat3::ZERO
    }
}

impl Touching {
    pub fn new(key: [u32; 4], [a, b]: [Surface; 2], radius: f32) -> Self {
        Self {
            key,
            points: Vec::new(),
            heard: false,
            rolled: Vec3::ZERO,
            twisted: None,
            friction: (a.friction * b.friction).sqrt(),
            bounce: a.bounce.max(b.bounce),
            rolling: a.rolling.max(b.rolling) * radius,
            pace: Pace::default(),
            pair: [usize::MAX; 2],
            soft: None,
            taken: None,
        }
    }

    pub fn meet(&mut self, spots: Vec<Spot>, middle: Vec3, before: Option<&Self>) {
        let mut old = before.map_or(Vec::new(), |before| before.points.clone());
        if let Some(before) = before {
            self.heard = before.heard;
            (self.rolled, self.twisted) = (before.rolled, before.twisted);
            self.pace = before.pace;
        }
        let point = |spot: Spot| {
            let own = spot.at - spot.until[0] - middle;
            let far = |point: &Point| point.own.distance_squared(own);
            let faces = |point: &&Point| point.normal.dot(spot.normal) > FACING;
            let nearest = (0..old.len())
                .filter_map(|at| Some((far(old.get(at).filter(faces)?), at)))
                .filter(|(far, _)| *far < SAME * SAME)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let same = nearest.map(|(_, at)| old.swap_remove(at));
            Point {
                at: spot.at,
                normal: spot.normal,
                gap: spot.gap,
                own,
                pushed: same.map_or(0.0, |point| point.pushed),
                dragged: same.map_or(Vec3::ZERO, |point| point.dragged),
                bore: same.and_then(|point| point.bore),
                live: Live {
                    ends: spot.ends(),
                    rolls: spot.rolls,
                    ..Live::default()
                },
            }
        };
        self.points = spots.into_iter().map(point).collect();
    }

    pub fn between(&mut self, pair: [usize; 2]) {
        self.pair = pair;
    }

    pub const fn pair(&self) -> [usize; 2] {
        self.pair
    }

    pub fn hardest(&self) -> Option<(Vec3, f32, f32)> {
        let hard = |point: &&Point| point.live.most > 0.0;
        self.points
            .iter()
            .filter(hard)
            .max_by(|a, b| a.live.coming.total_cmp(&b.live.coming))
            .map(|point| (point.at, point.live.coming, point.live.most))
    }

    fn fit(&mut self, step: &Step) {
        if !self.pace.change(step) {
            return;
        }
        self.rolled = self.twisted.unwrap_or(Vec3::ZERO) * step.h;
        for point in &mut self.points {
            let impulse = point.bore.unwrap_or(Vec3::ZERO) * step.h;
            point.pushed = impulse.dot(point.normal).max(0.0);
            point.dragged = impulse - point.normal * impulse.dot(point.normal);
        }
    }

    pub(super) fn remember(&mut self, step: &Step) {
        self.twisted = Some(of_late(self.twisted, self.rolled, step));
        for point in &mut self.points {
            let impulse = point.normal * point.pushed + point.dragged;
            point.bore = Some(of_late(point.bore, impulse, step));
        }
    }

    pub(super) fn sane(&mut self) {
        self.points.retain(Point::sound);
        if !self.rolled.is_finite() || !self.twisted.is_none_or(Vec3::is_finite) {
            (self.rolled, self.twisted) = (Vec3::ZERO, None);
        }
    }

    pub(super) fn prepare(&mut self, motions: &Motions, step: &Step) {
        self.fit(step);
        let h = step.h;
        let [a, b] = self.pair.map(|at| motions.get(at));
        let held = a.lightness <= 0.0 || b.lightness <= 0.0;
        let hertz = self.pace.hertz() * if held { 1.5 } else { 1.0 };
        self.soft = Some(Soft::new(hertz, DAMPING, h));
        self.taken = (self.bounce > 0.0).then_some(0.0);
        if self.rolling <= 0.0 {
            self.rolled = Vec3::ZERO;
        }
        for point in &mut self.points {
            let normal = point.normal;
            let Live { ends, rolls, .. } = point.live;
            let arms = [ends[0] - a.at, ends[1] - b.at];
            let aside = normal.any_orthonormal_pair();
            let aside = [aside.0, aside.1];
            let speed = b.speed_at(arms[1]) - a.speed_at(arms[0]);
            point.live = Live {
                arms,
                local: [
                    a.turn.inverse().turns(arms[0] - rolls[0]),
                    b.turn.inverse().turns(arms[1] - rolls[1]),
                ],
                rest: point.gap - (b.at + arms[1] - a.at - arms[0]).dot(normal),
                mass: 0.0,
                aside,
                aside_mass: [0.0; 2],
                ends,
                rolls,
                coming: -speed.dot(normal),
                most: 0.0,
            };
            point.live.weigh(normal, &a, &b);
            point.dragged -= normal * point.dragged.dot(normal);
        }
    }

    pub(super) fn part(&mut self, motions: &mut Motions) {
        let [a, b] = self.pair.map(|at| motions.get(at));
        let mut worst = (-DEEPEST, Vec3::ZERO);
        for point in &mut self.points {
            point.live.turn(&a, &b);
            let gap = point.live.gap(point.normal, &a, &b);
            if point.gap >= 0.0 && gap < worst.0 {
                worst = (gap, point.normal);
            }
        }
        let (gap, normal) = worst;
        let by = normal * ((gap + DEEPEST) * over(a.lightness + b.lightness));
        for (at, by) in self.pair.into_iter().zip([by, -by]) {
            motions.shift(at, by);
        }
    }

    pub(super) fn warm(&mut self, motions: &mut Motions) {
        let taken = &mut self.taken;
        motions.pair(self.pair, |a, b| {
            for point in &self.points {
                let impulse = point.normal * point.pushed + point.dragged;
                spend(a, b, &point.live.arms, impulse, taken);
            }
            a.spin -= a.ease * self.rolled;
            b.spin += b.ease * self.rolled;
        });
    }

    pub(super) fn solve(&mut self, motions: &mut Motions, h: f32, biased: bool) {
        let Some(soft) = self.soft else {
            return;
        };
        let (friction, rolling) = (self.friction, self.rolling);
        let (points, rolled) = (&mut self.points, &mut self.rolled);
        let taken = &mut self.taken;
        motions.pair(self.pair, |a, b| {
            if rolling > 0.0 {
                let all: f32 = points.iter().map(|point| point.pushed).sum();
                let to = *rolled - grip(a, b) * (b.spin - a.spin);
                let to = to.clamp_length_max(rolling * all);
                let by = to - *rolled;
                *rolled = to;
                a.spin -= a.ease * by;
                b.spin += b.ease * by;
            }
            for point in points.iter_mut() {
                if !biased {
                    point.live.weigh(point.normal, a, b);
                }
                let live = &point.live;
                let speed = b.speed_at(live.arms[1]) - a.speed_at(live.arms[0]);
                let [u, v] = live.aside;
                let by = u * (speed.dot(u) * live.aside_mass[0])
                    + v * (speed.dot(v) * live.aside_mass[1]);
                let to = (point.dragged - by).clamp_length_max(friction * point.pushed);
                let impulse = to - point.dragged;
                point.dragged = to;
                spend(a, b, &live.arms, impulse, taken);
            }
            for point in points.iter_mut() {
                let live = &mut point.live;
                let gap = live.gap(point.normal, a, b);
                let (bias, soft) = if gap > 0.0 {
                    (gap / h, Soft::HARD)
                } else if biased {
                    let deep = (gap + SLOP).min(0.0);
                    ((soft.rate * deep).max(-PUSH_OUT), soft)
                } else {
                    (0.0, Soft::HARD)
                };
                let speed = b.speed_at(live.arms[1]) - a.speed_at(live.arms[0]);
                let by = -live.mass * soft.mass * (speed.dot(point.normal) + bias)
                    - soft.impulse * point.pushed;
                let to = (point.pushed + by).max(0.0);
                let impulse = point.normal * (to - point.pushed);
                point.pushed = to;
                live.most = live.most.max(to);
                spend(a, b, &live.arms, impulse, taken);
            }
        });
    }

    pub(super) fn bounce(&mut self, motions: &mut Motions, spent: &Spent) {
        let Some(taken) = self.taken else {
            return;
        };
        let taken = taken * spent.share(self.pair);
        let (bounce, points) = (self.bounce, &mut self.points);
        let mut left = bounce * bounce * taken;
        motions.pair(self.pair, |a, b| {
            for point in points.iter_mut() {
                let live = &point.live;
                if live.coming < BOUNCES || live.most <= 0.0 || live.mass <= 0.0 {
                    continue;
                }
                let speed = b.speed_at(live.arms[1]) - a.speed_at(live.arms[0]);
                let speed = speed.dot(point.normal);
                let most = (speed * speed + 2.0 * left.max(0.0) / live.mass).sqrt();
                let faster = (bounce * live.coming).min(most) - speed;
                let to = (point.pushed + live.mass * faster).max(0.0);
                let by = to - point.pushed;
                left -= by * (speed + by * 0.5 / live.mass);
                point.pushed = to;
                apply(a, b, &live.arms, point.normal * by);
            }
        });
    }
}

/// The energy each piece lost to all it touches: in all, and to those alone that took some. One contact may give what another takes.
pub struct Spent(BTreeMap<usize, [f32; 2]>);

impl Spent {
    pub fn of(touching: &[Touching], motions: &Motions) -> Self {
        let mut each = BTreeMap::new();
        for touch in touching {
            let Some(taken) = touch.taken else { continue };
            for at in touch.pair {
                if motions.get(at).lightness > 0.0 {
                    let [all, lost] = each.entry(at).or_insert([0.0; 2]);
                    *all += taken;
                    *lost += taken.max(0.0);
                }
            }
        }
        Self(each)
    }

    fn share(&self, pair: [usize; 2]) -> f32 {
        let each = pair.iter().filter_map(|at| self.0.get(at));
        let shares = each.map(|[all, lost]| if *lost > 0.0 { all / lost } else { 0.0 });
        shares.fold(1.0, f32::min).max(0.0)
    }
}

fn spend(a: &mut Motion, b: &mut Motion, arms: &[Vec3; 2], impulse: Vec3, taken: &mut Option<f32>) {
    let Some(taken) = taken else {
        return apply(a, b, arms, impulse);
    };
    let speed = |a: &Motion, b: &Motion| b.speed_at(arms[1]) - a.speed_at(arms[0]);
    let before = speed(a, b);
    apply(a, b, arms, impulse);
    *taken -= impulse.dot(before + speed(a, b)) * 0.5;
}

fn apply(a: &mut Motion, b: &mut Motion, arms: &[Vec3; 2], impulse: Vec3) {
    a.push(-impulse, arms[0]);
    b.push(impulse, arms[1]);
}

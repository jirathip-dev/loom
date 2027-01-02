mod goal;
mod going;
mod held;

use crate::turn::Turn;
pub use goal::Path;
pub use going::Leash;
pub use held::Bends;

use super::body::Body;
use super::ends::Stood;
use super::link::{Place, Tie, skew};
use super::six::{Both, Chain, NONE, Six};
use super::{FASTEST, FASTEST_TURN, Step};
use crate::Soft;
use crate::soft::{Bound, Grip, POINTS, Row};
use crate::world::index;
use glam::{DMat3, DQuat, DVec3, Quat, Vec3};
use goal::{Goal, goals};

const AIR: f64 = 0.72;
const LOOKS: u8 = 2;
const SURE: f64 = 0.01;
const FIXED: f64 = 1e6;

const STILL: Both<DMat3> = Both {
    goes: DMat3::ZERO,
    turns: DMat3::ZERO,
};

/// What of a place goes into a point that is held: how much of it, how far off its middle, and that as it lies now.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub place: usize,
    pub share: f64,
    pub off: DVec3,
    pub arm: DVec3,
}

impl Part {
    pub const NONE: Self = Self {
        place: 0,
        share: 0.0,
        off: DVec3::ZERO,
        arm: DVec3::ZERO,
    };

    fn arm_of(&self, places: &[Place], roll: DVec3) -> DVec3 {
        let own = places.get(self.place);
        own.map_or(DVec3::ZERO, |own| own.turn * self.off + roll * self.share)
    }
}

struct Hook {
    on: Bound,
    roll: DVec3,
    parts: [Part; 2],
    gives: Vec<Both<DMat3>>,
    own: DMat3,
}

/// A bendy thing as the solver moves it: a row of places, all of which know how each gives for a push on any.
pub struct Bent<'a> {
    soft: &'a mut Soft,
    places: Vec<Place>,
    weights: Vec<Both<f64>>,
    held: Vec<bool>,
    ties: Vec<Tie>,
    goals: Vec<Goal>,
    chain: Chain,
    hooks: Vec<Hook>,
    passed: f64,
    ahead: f64,
    stride: f64,
    within: f64,
    tied: bool,
    struck: bool,
    leans: bool,
    before: Option<(Vec<Place>, f64)>,
    loose: Vec<Place>,
    rows: Vec<(Six, Six)>,
    stopped: Vec<bool>,
    fixed: Vec<bool>,
}

fn wide(of: Vec3) -> DVec3 {
    of.as_dvec3()
}

fn even(of: f64) -> DMat3 {
    DMat3::from_diagonal(DVec3::splat(of))
}

fn places(row: &Row, all: &[Vec3], turns: &[Quat]) -> Vec<Place> {
    let each = all.chunks(POINTS).zip(turns);
    each.map(|(own, turn)| Place {
        at: own.iter().map(|at| wide(*at)).sum::<DVec3>() * 0.25,
        turn: turn.as_dquat().normalize(),
        speed: NONE,
    })
    .take(row.turns.len())
    .collect()
}

fn moving(row: &Row, soft: &Soft) -> Vec<Place> {
    let size = f64::from(row.size);
    let mut each = places(row, &soft.at, &row.turns);
    let corners: Vec<Vec3> = row.points(Vec3::ZERO, Quat::IDENTITY).collect();
    for (own, speeds) in each.iter_mut().zip(soft.speeds.chunks(POINTS)) {
        let goes = speeds.iter().map(|speed| wide(*speed)).sum::<DVec3>() * 0.25;
        let spins = speeds.iter().zip(&corners).map(|(speed, corner)| {
            let arm = own.turn * wide(*corner);
            arm.cross(wide(*speed) - goes)
        });
        let turns = spins.sum::<DVec3>() / (8.0 * size * size);
        own.speed = Both { goes, turns };
    }
    each
}

impl<'a> Bent<'a> {
    /// None if the soft piece is a stuffed one.
    pub fn new(soft: &'a mut Soft, step: &Step) -> Option<Self> {
        let row = soft.row()?;
        let size = f64::from(row.size);
        let each = moving(row, soft);
        let weights = (0..each.len()).map(|at| {
            let goes = f64::from(soft.weight_at(at));
            Both {
                goes,
                turns: goes * 2.0 * size * size,
            }
        });
        let firm = f64::from(soft.firmness);
        let ties = row.links.iter().map(|link| Tie {
            arms: link.arms.map(wide),
            rest: DQuat::IDENTITY,
            lies: link.lies.as_dquat(),
            pulls: f64::from(link.pulls) * firm,
            bends: wide(link.bends) * firm,
        });
        let held = (0..each.len()).map(|place| soft.holds(place)).collect();
        let led = soft.led.as_ref();
        let goals = led.map_or(Vec::new(), |led| goals(row, led, f64::from(step.dt())));
        let mut bent = Self {
            weights: weights.collect(),
            ties: ties.collect(),
            places: each,
            held,
            goals,
            chain: Chain::default(),
            hooks: Vec::new(),
            passed: 0.0,
            ahead: 0.0,
            stride: 0.0,
            within: f64::from(step.h),
            tied: false,
            struck: false,
            leans: false,
            before: None,
            loose: Vec::new(),
            rows: Vec::new(),
            stopped: Vec::new(),
            fixed: Vec::new(),
            soft,
        };
        for (own, held) in bent.places.iter_mut().zip(&bent.held) {
            if *held {
                own.speed = NONE;
            }
        }
        for ((own, goal), held) in bent.places.iter_mut().zip(&bent.goals).zip(&bent.held) {
            if *held {
                *own = goal.at(0.0);
            }
        }
        bent.keep_near(f64::from(step.h), 1.0 / f64::from(step.count));
        Some(bent)
    }

    fn free(&self) -> bool {
        self.goals.is_empty() && !self.held.contains(&true)
    }

    fn pose(&mut self, share: f64) {
        let ends = self.goals.iter().zip(self.goals.iter().skip(1));
        for (tie, (one, next)) in self.ties.iter_mut().zip(ends) {
            let (one, next) = (one.at(share), next.at(share));
            let half = (next.at - one.at) * 0.5;
            tie.arms = [one.turn.inverse() * half, next.turn.inverse() * -half];
            tie.rest = one.turn.inverse() * next.turn;
        }
    }

    fn drag(&self, at: usize) -> (DMat3, DVec3) {
        let (own, row) = (self.places.get(at), self.soft.row());
        let wind = self.soft.wind().and_then(|wind| wind.get(at));
        let wind = wind.copied().unwrap_or(Vec3::ZERO);
        let sail = row.and_then(|row| row.sails.get(at));
        let (Some(own), Some(sail)) = (own, sail) else {
            return (DMat3::ZERO, DVec3::ZERO);
        };
        let axes = DMat3::from_quat(own.turn * sail.lies.as_dquat());
        let wind = wide(wind);
        let past = axes.transpose() * (wind - own.speed.goes);
        let past = past.with_y(0.0).length() * AIR;
        let sides = DVec3::new(f64::from(sail.edge), 0.0, f64::from(sail.broad)) * past;
        (axes * DMat3::from_diagonal(sides) * axes.transpose(), wind)
    }

    fn tie_up(&self, (rows, pushes): (&mut [(Six, Six)], &mut [Both<DVec3>]), h: f64) {
        let on: Vec<Place> = self.places.iter().map(|own| own.on(h)).collect();
        let pairs = on.iter().zip(on.iter().skip(1));
        let now = self.places.iter().zip(self.places.iter().skip(1));
        let strains = self.ties.iter().zip(pairs.zip(now));
        let strains = strains.map(|(tie, (on, now))| tie.strain([now.0, now.1], [on.0, on.1], h));
        let ahead = h * h;
        for (at, strain) in strains.enumerate() {
            let sides = strain.own.into_iter().zip(strain.pushes);
            for (at, (own, by)) in (at..).zip(sides) {
                if let (Some(row), Some(push)) = (rows.get_mut(at), pushes.get_mut(at)) {
                    row.0 = row.0 + own.scaled(ahead);
                    push.goes += by.goes * h;
                    push.turns += by.turns * h;
                }
            }
            if let Some(row) = rows.get_mut(at) {
                row.1 = strain.tie.scaled(ahead);
            }
        }
    }

    fn bend(&mut self, h: f64) {
        let before: Vec<Both<DVec3>> = self.places.iter().map(|own| own.speed).collect();
        let drags: Vec<_> = (0..self.places.len()).map(|at| self.drag(at)).collect();
        for _ in 0..LOOKS {
            let mut rows = Vec::with_capacity(self.places.len());
            let mut pushes = Vec::with_capacity(self.places.len());
            let each = self
                .places
                .iter()
                .zip(&before)
                .zip(&self.weights)
                .zip(&drags);
            for (((own, before), weight), (drag, wind)) in each {
                let by = *before - own.speed;
                rows.push((
                    Six {
                        goes: [even(weight.goes) + *drag * h, DMat3::ZERO],
                        turns: [DMat3::ZERO, even(weight.turns)],
                    },
                    Six::ZERO,
                ));
                pushes.push(Both {
                    goes: by.goes * weight.goes + *drag * (*wind - own.speed.goes) * h,
                    turns: by.turns * weight.turns,
                });
            }
            self.tie_up((&mut rows, &mut pushes), h);
            for (at, _) in self.held.iter().enumerate().filter(|(_, held)| **held) {
                if let Some(row) = at.checked_sub(1).and_then(|at| rows.get_mut(at)) {
                    row.1 = Six::ZERO;
                }
                if let (Some(row), Some(push)) = (rows.get_mut(at), pushes.get_mut(at)) {
                    (*row, *push) = ((Six::ONE, Six::ZERO), NONE);
                }
            }
            self.rows = rows;
            self.link_up();
            self.chain.solve(&mut pushes, NONE);
            let mut most = 0.0_f64;
            for (own, by) in self.places.iter_mut().zip(pushes) {
                own.speed = own.speed + by;
                most = most.max(by.turns.length_squared());
            }
            if most * h * h < SURE * SURE {
                break;
            }
        }
    }

    fn link_up(&mut self) {
        let fixed = self.fixed.iter().copied().chain(std::iter::repeat(false));
        let each = self.rows.iter().zip(&self.weights).zip(fixed);
        self.chain = Chain::new(each.map(|((row, weight), fixed)| {
            let (mut own, tie) = *row;
            if fixed {
                own.turns[1] += even(weight.turns * FIXED);
            }
            (own, tie)
        }));
    }

    fn listen(&mut self) {
        let mut hooks = std::mem::take(&mut self.hooks);
        for hook in &mut hooks {
            hook.gives.clear();
            hook.gives.resize(self.places.len(), STILL);
            for part in &mut hook.parts {
                part.arm = part.arm_of(&self.places, hook.roll);
                let held = self.held.get(part.place).copied().unwrap_or(true);
                if let Some(own) = hook.gives.get_mut(part.place).filter(|_| !held) {
                    own.goes += even(part.share);
                    own.turns += skew(part.arm);
                }
            }
            self.chain.solve(&mut hook.gives, STILL);
            let own = hook.parts.iter().map(|part| {
                let gives = hook.gives.get(part.place).copied().unwrap_or(STILL);
                gives.goes * part.share - skew(part.arm) * gives.turns
            });
            hook.own = own.fold(DMat3::ZERO, |sum, own| sum + own);
        }
        self.hooks = hooks;
    }

    fn parts(&self, on: &Bound) -> [Part; 2] {
        let size = self.soft.row().map_or(1.0, |row| row.size);
        let corners = self.soft.row().into_iter();
        let corners = corners.flat_map(|row| row.points(Vec3::ZERO, Quat::IDENTITY));
        let corners: Vec<Vec3> = corners.map(|corner| corner / size).collect();
        let part = |nodes: &[u32], shares: &[f32]| {
            let each = shares.iter().zip(&corners);
            Part {
                place: nodes.first().map_or(0, |node| index(*node) / POINTS),
                share: shares.iter().copied().map(f64::from).sum(),
                off: each
                    .map(|(share, way)| wide(*way * size) * f64::from(*share))
                    .sum(),
                arm: DVec3::ZERO,
            }
        };
        let (nodes, shares) = (on.nodes.split_at(POINTS), on.shares.split_at(POINTS));
        [part(nodes.0, shares.0), part(nodes.1, shares.1)]
    }

    fn at_hook(&self, hook: usize, of: impl Fn(&Place, &Part) -> DVec3) -> DVec3 {
        let parts = self.hooks.get(hook).map(|hook| hook.parts);
        let each = parts.into_iter().flatten().filter_map(|part| {
            let own = self.places.get(part.place)?;
            Some(of(own, &part))
        });
        each.sum()
    }
}

impl Body for Bent<'_> {
    fn bends(&self) -> Option<&dyn Bends> {
        Some(self)
    }

    fn bends_mut(&mut self) -> Option<&mut dyn Bends> {
        Some(self)
    }

    fn hooks(&self) -> usize {
        self.hooks.len()
    }

    fn hook(&mut self, Grip { on, roll }: Grip) -> usize {
        self.hooks.push(Hook {
            on,
            roll: wide(roll),
            parts: self.parts(&on),
            gives: Vec::new(),
            own: DMat3::ZERO,
        });
        self.hooks.len() - 1
    }

    fn link(&mut self, _: usize) {
        for hook in &mut self.hooks {
            for part in &mut hook.parts {
                part.arm = part.arm_of(&self.places, hook.roll);
            }
        }
    }

    fn fall(&mut self, step: &Step, part: f32) {
        let at_once = self.soft.rough && self.hooks.is_empty() && !self.tied;
        let (h, parts) = if at_once {
            (step.dt(), 1.0)
        } else {
            (step.h, f32::from(step.count))
        };
        let (h, parts) = (f64::from(h), f64::from(parts));
        let part = f64::from(part);
        self.stride = if part < parts { h } else { 0.0 };
        if self.stride <= 0.0 {
            return;
        }
        self.within = h;
        self.passed = part / parts;
        self.ahead = ((part + 1.0) / parts).min(1.0);
        self.dull(1.0 / (1.0 + f64::from(self.soft.damping) * h));
        let slowed = 1.0 / (1.0 + f64::from(self.soft.drag) * h);
        let gravity = if self.soft.free() {
            wide(step.gravity + self.soft.borne)
        } else {
            DVec3::ZERO
        };
        let winds = self.soft.wind().unwrap_or(&[]).iter().copied();
        let winds = winds.chain(std::iter::repeat(Vec3::ZERO));
        for ((own, held), wind) in self.places.iter_mut().zip(&self.held).zip(winds) {
            if !held {
                let along = wide(wind) * f64::from(self.soft.drag);
                own.speed.goes = (own.speed.goes + (gravity + along) * h) * slowed;
                own.speed.turns *= slowed;
            }
        }
        for ((own, goal), held) in self.places.iter_mut().zip(&self.goals).zip(&self.held) {
            if *held {
                own.speed = goal.from.speed;
            }
        }
        self.pose(self.ahead);
        self.bend(h);
        self.hold_back(h);
        self.keep_near(h, self.ahead);
        self.listen();
    }

    fn go(&mut self, _: f32) {
        let h = std::mem::take(&mut self.stride);
        if h <= 0.0 {
            return;
        }
        self.onward(h);
    }

    fn flush(&mut self) {
        self.hold_back(self.within);
    }

    fn end(self: Box<Self>) {
        let Self {
            soft, places, held, ..
        } = *self;
        let led = soft.led.is_some();
        let good = |own: &Place| {
            let speed = own.speed.goes.is_finite() && own.speed.turns.is_finite();
            own.at.is_finite() && own.turn.is_normalized() && speed
        };
        let good = places.iter().all(good);
        let Some(row) = soft.row_mut().filter(|_| good) else {
            soft.speeds.fill(Vec3::ZERO);
            soft.tidy();
            return;
        };
        for ((turn, own), held) in row.turns.iter_mut().zip(&places).zip(&held) {
            if led || !held {
                *turn = own.turn.as_quat().unit();
            }
        }
        let corners: Vec<Vec3> = row.points(Vec3::ZERO, Quat::IDENTITY).collect();
        let points = soft
            .at
            .chunks_mut(POINTS)
            .zip(soft.speeds.chunks_mut(POINTS));
        for ((points, own), held) in points.zip(&places).zip(&held) {
            for ((at, speed), corner) in points.0.iter_mut().zip(points.1).zip(&corners) {
                let arm = own.turn * wide(*corner);
                *speed = (own.speed.goes + own.speed.turns.cross(arm)).as_vec3();
                if led || !held {
                    *at = (own.at + arm).as_vec3();
                }
            }
        }
        soft.tidy();
    }

    fn place(&self, hook: usize) -> Stood {
        let roll = self.hooks.get(hook).map_or(DVec3::ZERO, |hook| hook.roll);
        let on = self.at_hook(hook, |own, part| own.at * part.share + own.turn * part.off);
        (on + roll).as_vec3().into()
    }

    fn posed(&self, hook: usize) -> (Stood, Vec3) {
        let hook = self.hooks.get(hook).zip(self.soft.led.as_ref());
        hook.map_or((Stood::default(), Vec3::ZERO), |(hook, led)| {
            let [from, to] = [&led.from, &led.to].map(|all| hook.on.blend(all));
            let at = wide(from).lerp(wide(to), self.passed);
            (
                (at + hook.roll).as_vec3().into(),
                hook.on.blend(&led.speeds),
            )
        })
    }

    fn allowed(&self, _: usize) -> Option<f32> {
        self.soft.led.as_ref().map(|led| led.gives)
    }

    fn speed(&self, hook: usize) -> Vec3 {
        self.at_hook(hook, |own, part| {
            own.speed.goes * part.share + own.speed.turns.cross(part.arm)
        })
        .as_vec3()
    }

    fn moves(&self, hook: usize, push: Vec3) -> Vec3 {
        let own = self.hooks.get(hook);
        own.map_or(Vec3::ZERO, |hook| (hook.own * wide(push)).as_vec3())
    }

    fn push(&mut self, hook: usize, push: Vec3) {
        let Some(hook) = self.hooks.get(hook) else {
            return;
        };
        let push = wide(push);
        for (own, gives) in self.places.iter_mut().zip(&hook.gives) {
            own.speed.goes += gives.goes * push;
            own.speed.turns += gives.turns * push;
        }
    }
}

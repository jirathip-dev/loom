use super::ends::Stood;
use super::{Body, Step};
use crate::Soft;
use crate::shape::FURTHEST;
use crate::soft::{Bound, Fold, Grip, Gust, Tie, paced};
use crate::world::index;
use glam::Vec3;

const FINE: f32 = 2.0;
const ROUGH: f32 = 20.0;
const MOST: u8 = 64;
const OVER: f32 = 1.001;
const STEADY: f32 = 0.5;
const FAINT: f32 = 1e-4;

struct Taut {
    ends: [usize; 2],
    light: [f32; 2],
    was: Vec3,
    long: f32,
    firm: f32,
    give: f32,
}

struct Bent {
    nodes: [usize; 6],
    light: [f32; 6],
    was: [Vec3; 3],
    rows: [Curl; 3],
    turns: bool,
    firm: f32,
}

#[derive(Clone, Copy)]
struct Curl {
    shares: [f32; 6],
    was: Vec3,
    bent: f32,
    give: f32,
}

/// A cloth as the solver moves it: places with a weight each, and between them ties and folds. It goes through a part of a step in many short strides, and in each every tie and fold is seen to once. What each place goes in one of those is too short to tell far out in the world, so it is kept apart from where the place stood.
pub struct Woven<'a> {
    soft: &'a mut Soft,
    before: Vec<Vec3>,
    gone: Vec<Vec3>,
    light: Vec<f32>,
    hooks: Vec<Bound>,
    ties: Vec<Taut>,
    folds: Vec<Bent>,
    stiff: f32,
    gravity: Vec3,
    ahead: [f32; 2],
    passed: f32,
    whole: f32,
    halted: Vec<bool>,
    share: f32,
}

fn pick(all: &[Vec3], node: usize) -> Vec3 {
    all.get(node).copied().unwrap_or(Vec3::ZERO)
}

impl Taut {
    fn new(tie: &Tie, (light, at): (&[f32], &[Vec3]), firm: f32) -> Option<Self> {
        let ends = tie.ends.map(index);
        let light = ends.map(|end| light.get(end).copied().unwrap_or(0.0));
        let give = light[0] + light[1];
        (give > 0.0).then_some(Self {
            ends,
            light,
            was: pick(at, ends[1]) - pick(at, ends[0]),
            long: tie.long,
            firm: tie.firm * firm,
            give,
        })
    }

    fn solve(&self, gone: &[Vec3], speeds: &mut [Vec3], (h, damped): (f32, f32)) {
        let [one, other] = self.ends;
        let by = self.was + (pick(gone, other) - pick(gone, one));
        let long = by.length();
        if long <= 0.0 {
            return;
        }
        let way = by / long;
        let speed = (pick(speeds, other) - pick(speeds, one)).dot(way);
        let firm = self.firm * h;
        let asked = firm * (long - self.long + h * speed) + damped * speed / self.give;
        let push = way * (asked / (1.0 + damped + firm * h * self.give));
        if let Some(speed) = speeds.get_mut(one) {
            *speed += push * self.light[0];
        }
        if let Some(speed) = speeds.get_mut(other) {
            *speed -= push * self.light[1];
        }
    }
}

impl Curl {
    fn sum(shares: &[f32; 6], of: &[Vec3; 6]) -> Vec3 {
        let each = of.iter().zip(shares);
        each.map(|(own, share)| *own * *share).sum()
    }

    fn of(&self, corners: &[Vec3; 6]) -> Vec3 {
        Self::sum(&self.shares, corners)
    }

    fn along(&self, speed: Vec3, now: Vec3) -> Vec3 {
        if self.bent == 0.0 {
            speed
        } else {
            speed.project_onto_normalized(now.normalize_or_zero())
        }
    }

    fn rest(&self, now: Vec3, out: Vec3) -> Vec3 {
        if self.bent == 0.0 {
            return Vec3::ZERO;
        }
        let side = if now.dot(out) < 0.0 { -1.0 } else { 1.0 };
        now.try_normalize().unwrap_or(out) * (side * self.bent)
    }
}

impl Bent {
    fn new(fold: &Fold, (light, at): (&[f32], &[Vec3])) -> Option<Self> {
        let nodes = fold.nodes.map(index);
        let was = nodes.map(|node| pick(at, node) - pick(at, nodes[0]));
        let light = nodes.map(|node| light.get(node).copied().unwrap_or(0.0));
        let mut rows = fold.shares.map(|shares| {
            let most = shares
                .iter()
                .fold(0.0_f32, |most, share| most.max(share.abs()));
            let faint = |share: f32| share.abs() < most.min(1.0) * FAINT;
            let shares = shares.map(|share| if faint(share) { 0.0 } else { share });
            let each = light.iter().zip(shares);
            Curl {
                shares,
                was: Curl::sum(&shares, &was),
                bent: 0.0,
                give: each.map(|(light, share)| light * share * share).sum(),
            }
        });
        for (row, bent) in rows.iter_mut().zip(fold.bent) {
            row.bent = bent;
        }
        (rows.iter().any(|row| row.give > 0.0) && fold.firm > 0.0).then_some(Self {
            nodes,
            light,
            was: [was[0], was[1], was[2]],
            rows,
            turns: fold.bent.iter().any(|bent| bent.abs() > 0.0),
            firm: fold.firm,
        })
    }

    fn gives(&self) -> f32 {
        self.rows.iter().map(|row| row.give).fold(0.0, f32::max)
    }

    fn solve(&self, gone: &[Vec3], speeds: &mut [Vec3], (h, damped, most): (f32, f32, f32)) {
        let gone = self.nodes.map(|node| pick(gone, node));
        let before = self.nodes.map(|node| pick(speeds, node));
        let mut own = before;
        let out = if self.turns {
            let [a, b, c, ..] = gone;
            let [first, next, last] = self.was;
            Fold::out([first + a, next + b, last + c])
        } else {
            Vec3::ZERO
        };
        let firm = (self.firm * h).min(most / (h * self.gives()));
        for row in self.rows.iter().filter(|row| row.give > 0.0) {
            let now = row.was + row.of(&gone);
            let off = now - row.rest(now, out);
            let speed = row.along(row.of(&own), now);
            let asked = (off + speed * h) * firm + speed * (damped / row.give);
            let push = asked / (1.0 + damped + firm * h * row.give);
            for ((own, light), share) in own.iter_mut().zip(self.light).zip(row.shares) {
                *own -= push * (light * share);
            }
        }
        for (node, (own, before)) in self.nodes.iter().zip(own.iter().zip(before)) {
            if let Some(speed) = speeds.get_mut(*node) {
                *speed += *own - before;
            }
        }
    }
}

impl<'a> Woven<'a> {
    /// None if the soft piece is no cloth.
    pub fn new(soft: &'a mut Soft, step: &Step) -> Option<Self> {
        let web = soft.web()?;
        let each = soft.whole_masses().zip(&web.held);
        let light = each.map(|(mass, held)| if *held { 0.0 } else { 1.0 / mass });
        let light: Vec<f32> = light.collect();
        let ties = web.ties.iter();
        let ties = ties.filter_map(|tie| Taut::new(tie, (&light, &soft.at), soft.firmness));
        let folds = web.folds.iter();
        let folds = folds.filter_map(|fold| Bent::new(fold, (&light, &soft.at)));
        let (ties, folds): (Vec<Taut>, Vec<Bent>) = (ties.collect(), folds.collect());
        let most = if soft.rough { ROUGH } else { FINE };
        let pulls = ties.iter().map(|tie| tie.firm * tie.give / most);
        let bends = folds.iter().map(|fold| fold.firm * fold.gives() / FINE);
        Some(Self {
            stiff: pulls.chain(bends).fold(0.0, f32::max),
            before: soft.at.clone(),
            gone: web.gone(),
            ties,
            folds,
            light,
            hooks: Vec::new(),
            gravity: Vec3::ZERO,
            ahead: [0.0; 2],
            passed: 0.0,
            whole: step.dt(),
            halted: vec![false; soft.at.len()],
            share: 0.0,
            soft,
        })
    }

    fn drift(&mut self, h: f32) {
        let sails = self.soft.web().map(|web| web.sails(&self.soft.at));
        let winds = self.soft.wind().unwrap_or(&[]).to_vec().into_iter();
        let winds = winds.chain(std::iter::repeat(Vec3::ZERO));
        let drag = self.soft.drag;
        let each = self.soft.speeds.iter_mut().zip(sails.unwrap_or_default());
        for (((speed, sail), wind), light) in each.zip(winds).zip(&self.light) {
            if *light <= 0.0 {
                continue;
            }
            let gust = Gust {
                sail,
                light: *light,
                wind,
                drag,
            };
            *speed = gust.on(*speed, h);
        }
    }

    fn follow(&mut self) {
        let mut speeds = std::mem::take(&mut self.soft.speeds);
        let each = speeds.iter_mut().zip(&self.light);
        for ((speed, light), posed) in each.zip(self.soft.posed_speeds()) {
            if *light <= 0.0 {
                *speed = posed;
            }
        }
        self.soft.speeds = speeds;
    }

    fn keep_near(&mut self, h: f32, met: bool) {
        let Some(led) = &self.soft.led else {
            return;
        };
        let ahead = self.ahead[0] + self.ahead[1] * self.share;
        let loose = self.light.iter().zip(&self.halted);
        let loose = loose.map(|(light, halted)| *light > 0.0 && !(met && *halted));
        let ways = led.from.iter().zip(&led.to).zip(loose);
        let own = self.before.iter().zip(&self.gone);
        let own = own.zip(&mut self.soft.speeds);
        for (((was, gone), speed), ((from, to), loose)) in own.zip(ways) {
            let off = *was - *from + *gone + *speed * h - (*to - *from) * ahead;
            let long = off.length();
            if loose && long > led.gives {
                *speed -= off * ((long - led.gives) / (long * h));
            }
        }
    }

    fn arrive(&mut self) {
        let each = self.before.iter().zip(&self.gone);
        for (at, (was, gone)) in self.soft.at.iter_mut().zip(each) {
            *at = *was + *gone;
        }
    }

    fn hold_back(&mut self) {
        let mut speeds = std::mem::take(&mut self.soft.speeds);
        for (speed, posed) in speeds.iter_mut().zip(self.soft.posed_speeds()) {
            *speed = paced(*speed, posed);
        }
        self.soft.speeds = speeds;
    }

    fn each(&self, hook: usize) -> impl Iterator<Item = (usize, f32, f32)> {
        let on = self.hooks.get(hook).into_iter();
        let each = on.flat_map(|on| on.nodes.iter().zip(on.shares));
        let each = each.filter(|(_, share)| *share != 0.0);
        each.map(|(node, share)| {
            let node = index(*node);
            (node, share, self.light.get(node).copied().unwrap_or(0.0))
        })
    }
}

impl Body for Woven<'_> {
    fn hooks(&self) -> usize {
        self.hooks.len()
    }

    fn hook(&mut self, Grip { on, .. }: Grip) -> usize {
        self.hooks.push(on);
        self.hooks.len() - 1
    }

    fn link(&mut self, _: usize) {
        self.follow();
    }

    fn fall(&mut self, step: &Step, part: f32) {
        let parts = f32::from(step.count);
        self.ahead = [part / parts, 1.0 / parts];
        self.gravity = step.gravity + self.soft.borne;
        self.drift(step.h);
        self.follow();
    }

    fn strides(&self, h: f32) -> u8 {
        let needs = h * self.stiff.sqrt();
        let mut count = 1;
        while f32::from(count) < needs && count < MOST {
            count *= 2;
        }
        count
    }

    fn pull(&mut self, share: f32, h: f32) {
        for (speed, light) in self.soft.speeds.iter_mut().zip(&self.light) {
            if *light > 0.0 {
                *speed += self.gravity * h;
            }
        }
        let on = (h, self.soft.damping * h);
        let over = h * h * self.stiff > OVER;
        let bent = (on.0, on.1, if over { STEADY } else { f32::INFINITY });
        let (gone, speeds) = (&self.gone, self.soft.speeds.as_mut_slice());
        for fold in &self.folds {
            fold.solve(gone, speeds, bent);
        }
        for tie in &self.ties {
            tie.solve(gone, speeds, on);
        }
        self.share = share;
        self.keep_near(h, false);
    }

    fn halt(&mut self, hook: usize) {
        let on: Vec<usize> = self.each(hook).map(|(node, ..)| node).collect();
        for node in on {
            if let Some(halted) = self.halted.get_mut(node) {
                *halted = true;
            }
        }
    }

    fn stride(&mut self, h: f32) {
        self.keep_near(h, true);
        self.hold_back();
        for (gone, speed) in self.gone.iter_mut().zip(&self.soft.speeds) {
            *gone += *speed * h;
        }
    }

    fn shift(&mut self, hook: usize, by: Vec3) {
        let each: Vec<(usize, f32, f32)> = self.each(hook).collect();
        for (node, share, light) in each {
            if let Some(gone) = self.gone.get_mut(node) {
                *gone += by * (share * light);
            }
        }
    }

    fn go(&mut self, _: f32) {
        self.passed = self.ahead[0] + self.ahead[1];
        self.arrive();
    }

    fn pinned(&self, on: &Bound) -> bool {
        self.soft.web().is_some_and(|web| web.bears(on))
    }

    fn flush(&mut self) {
        self.hold_back();
    }

    fn end(mut self: Box<Self>) {
        self.hold_back();
        self.arrive();
        if let Some(led) = &self.soft.led {
            let to = self.light.iter().zip(&led.to);
            for (at, (light, to)) in self.soft.at.iter_mut().zip(to) {
                if *light <= 0.0 {
                    *at = *to;
                }
            }
        }
        self.soft.settle(self.before.clone());
        self.soft.keep_gone(&self.before, &self.gone);
    }

    fn place(&self, hook: usize) -> Stood {
        let [at, gone] = [&self.before, &self.gone].map(|all| {
            let each = self.each(hook);
            each.map(|(node, share, _)| pick(all, node) * share).sum()
        });
        Stood { at, gone }
    }

    fn posed(&self, hook: usize) -> (Stood, Vec3) {
        let Some((on, led)) = self.hooks.get(hook).zip(self.soft.led.as_ref()) else {
            return (self.place(hook), Vec3::ZERO);
        };
        let [from, to] = [&led.from, &led.to].map(|all| on.blend(all));
        let stood = Stood::from(from).on((to - from) * self.passed);
        (stood, on.blend(&led.speeds))
    }

    fn allowed(&self, hook: usize) -> Option<f32> {
        let gives = self.soft.led.as_ref()?.gives;
        let loose = self.each(hook).filter(|(.., light)| *light > 0.0);
        let share: f32 = loose.map(|(_, share, _)| share).sum();
        self.led().then_some(gives * share)
    }

    fn led(&self) -> bool {
        let led = self.soft.led.as_ref();
        led.is_some_and(|led| led.gives < FURTHEST)
    }

    fn driven(&self, hook: usize) -> Vec3 {
        let Some(led) = &self.soft.led else {
            return self.speed(hook);
        };
        let each = self.each(hook).map(|(node, share, light)| {
            let (speed, posed) = (pick(&self.soft.speeds, node), pick(&led.speeds, node));
            if light <= 0.0 {
                return posed * share;
            }
            let past = speed - posed;
            let off = pick(&self.before, node) - pick(&led.from, node) + past * self.whole;
            let (far, way) = (off.length(), off.normalize_or_zero());
            if far <= led.gives {
                return speed * share;
            }
            let by = past.dot(way).max((far - led.gives) / self.whole);
            (speed - way * by) * share
        });
        each.sum()
    }

    fn speed(&self, hook: usize) -> Vec3 {
        let each = self.each(hook);
        each.map(|(node, share, _)| pick(&self.soft.speeds, node) * share)
            .sum()
    }

    fn moves(&self, hook: usize, push: Vec3) -> Vec3 {
        let each = self.each(hook);
        push * each
            .map(|(_, share, light)| light * share * share)
            .sum::<f32>()
    }

    fn push(&mut self, hook: usize, push: Vec3) {
        let Some(on) = self.hooks.get(hook) else {
            return;
        };
        for (node, share) in on.nodes.iter().zip(on.shares) {
            let node = index(*node);
            let light = self.light.get(node).copied().unwrap_or(0.0);
            if let Some(speed) = self.soft.speeds.get_mut(node) {
                *speed += push * (light * share);
            }
        }
    }
}

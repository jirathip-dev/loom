use super::bent::Bends;
use super::ends::Stood;
use super::{FASTEST, FASTEST_TURN, Step, over};
use crate::Soft;
use crate::shape::at_most;
use crate::soft::{Bound, Grip};
use crate::turn::Turn;
use crate::world::index;
use glam::{Mat3, Quat, Vec3};

struct Hook {
    on: Bound,
    row: Vec<f32>,
    beside: Vec<f32>,
    own: f32,
    arm: Vec3,
    dull: Vec3,
    speed: Vec3,
    pushed: Vec3,
}

/// A soft piece as the solver moves it. What is to be pushed is taken hold of first, and known by the number that gives. One that is led goes no further than `allowed` from where its pose has it, and comes as fast as it is `driven`, but for a hook that is told to `halt` by what does not give way.
pub trait Body {
    fn hook(&mut self, on: Grip) -> usize;
    fn hooks(&self) -> usize;
    fn link(&mut self, tight: usize);
    fn fall(&mut self, step: &Step, part: f32);
    fn go(&mut self, h: f32);
    fn flush(&mut self);
    fn end(self: Box<Self>);
    fn place(&self, hook: usize) -> Stood;
    fn posed(&self, hook: usize) -> (Stood, Vec3);
    fn allowed(&self, hook: usize) -> Option<f32>;
    fn speed(&self, hook: usize) -> Vec3;
    fn moves(&self, hook: usize, push: Vec3) -> Vec3;
    fn push(&mut self, hook: usize, push: Vec3);

    fn driven(&self, hook: usize) -> Vec3 {
        self.posed(hook).1
    }

    fn bends(&self) -> Option<&dyn Bends> {
        None
    }

    fn bends_mut(&mut self) -> Option<&mut dyn Bends> {
        None
    }

    fn led(&self) -> bool {
        false
    }

    fn halt(&mut self, _hook: usize) {}

    fn strides(&self, _h: f32) -> u8 {
        0
    }

    fn pull(&mut self, _gone: f32, _h: f32) {}

    fn loosen(&mut self, _on: bool) {}

    fn pinned(&self, _on: &Bound) -> bool {
        false
    }

    fn ahead(&self, hook: usize, gone: f32) -> Stood {
        self.place(hook).on(self.speed(hook) * gone)
    }

    fn stride(&mut self, _h: f32) {}

    fn shift(&mut self, _hook: usize, _by: Vec3) {}
}

/// A stuffed thing as the solver moves it. A push on one place of it turns and moves the whole as one hard thing, and bends it as much as a part of a step lets it.
pub struct Stuffed<'a> {
    soft: &'a mut Soft,
    before: Vec<Vec3>,
    free: bool,
    arms: Vec<Vec3>,
    dulls: Vec<Vec3>,
    ease: Mat3,
    curl: Mat3,
    hooks: Vec<Hook>,
    turned: [Vec3; 2],
    loose: Option<Vec<Vec3>>,
    passed: f32,
    ahead: f32,
}

fn spread(all: impl Iterator<Item = (f32, Vec3, Vec3)>) -> Mat3 {
    all.fold(Mat3::ZERO, |sum, (mass, arm, other)| {
        let own = Mat3::from_diagonal(Vec3::splat(arm.dot(other)));
        let cross = Mat3::from_cols(other * arm.x, other * arm.y, other * arm.z);
        sum + (own - cross) * mass
    })
}

fn gets(row: &[f32], on: &Bound) -> f32 {
    let each = on.nodes.iter().zip(on.shares);
    each.map(|(node, share)| row.get(index(*node)).copied().unwrap_or(0.0) * share)
        .sum()
}

fn inverse(of: Mat3) -> Mat3 {
    if of.determinant() > 0.0 {
        of.inverse()
    } else {
        Mat3::ZERO
    }
}

impl<'a> Stuffed<'a> {
    /// `keeps` is how much of its wobble the last step leaves it, and `hit` how fast it is stopped or set going in this one.
    pub fn new(soft: &'a mut Soft, h: f32, (keeps, hit): (f32, f32)) -> Self {
        let mut body = Self {
            before: soft.at.clone(),
            free: soft.free(),
            soft,
            arms: Vec::new(),
            dulls: Vec::new(),
            ease: Mat3::ZERO,
            curl: Mat3::ZERO,
            hooks: Vec::new(),
            turned: [Vec3::ZERO; 2],
            loose: None,
            passed: 0.0,
            ahead: 0.0,
        };
        body.poise();
        let speed = if body.free {
            hit.max(body.wobble())
        } else {
            0.0
        };
        let keeps = keeps * body.soft.brace(h, speed);
        body.soft.fit(h);
        body.weigh();
        if keeps < 1.0 {
            body.dull(keeps);
        }
        body
    }

    fn poise(&mut self) {
        if !self.free {
            return;
        }
        let middle = self.soft.centre();
        self.arms.clear();
        self.arms.extend(self.soft.at.iter().map(|at| *at - middle));
        let each = self.soft.masses().iter().zip(&self.arms);
        self.ease = inverse(spread(each.map(|(mass, arm)| (*mass, *arm, *arm))));
    }

    fn weigh(&mut self) {
        if !self.free {
            return;
        }
        let masses = self.soft.masses();
        let heavy = self.arms.iter().zip(masses).map(|(arm, mass)| *arm * *mass);
        self.dulls = self.soft.gives().spread(heavy);
        let pairs = masses.iter().zip(&self.arms).zip(&self.dulls);
        self.curl = spread(pairs.map(|((mass, arm), dull)| (*mass, *arm, *dull)));
    }

    fn reach(&mut self) {
        for hook in &mut self.hooks {
            hook.arm = hook.on.blend(&self.arms);
            hook.dull = hook.on.blend(&self.dulls);
        }
    }

    fn listen(&mut self) {
        for hook in &mut self.hooks {
            hook.speed = hook.on.blend(&self.soft.speeds);
        }
    }

    fn whole(&self, of: &[Vec3]) -> (Vec3, Vec3) {
        let masses = self.soft.masses();
        let mut all = (Vec3::ZERO, Vec3::ZERO);
        for ((own, mass), arm) in of.iter().zip(masses).zip(&self.arms) {
            all.0 += *own * *mass;
            all.1 += arm.cross(*own) * *mass;
        }
        (all.0 / self.soft.mass(), self.ease * all.1)
    }

    fn calm(&self) -> Vec<Vec3> {
        if let Some(led) = &self.soft.led {
            return led.speeds.clone();
        }
        let (gone, spun) = self.whole(&self.soft.speeds);
        let each = self.arms.iter();
        each.map(|arm| gone + spun.cross(*arm)).collect()
    }

    fn wobble(&self) -> f32 {
        let each = self.soft.speeds.iter().zip(self.calm());
        let each = each.zip(self.soft.masses());
        let sum: f32 = each
            .map(|((speed, calm), mass)| speed.distance_squared(calm) * mass)
            .sum();
        (sum / self.soft.mass()).sqrt()
    }

    fn dull(&mut self, kept: f32) {
        let calm = self.calm();
        for (speed, calm) in self.soft.speeds.iter_mut().zip(calm) {
            *speed = calm + (*speed - calm) * kept;
        }
        self.hold_back();
    }

    fn hold_back(&mut self) {
        if let Some(led) = &self.soft.led {
            for (speed, posed) in self.soft.speeds.iter_mut().zip(&led.speeds) {
                *speed = *posed + at_most(*speed - *posed, FASTEST);
            }
            return;
        }
        if self.soft.swiftest() <= FASTEST {
            return;
        }
        let mut calm = self.calm();
        let most = calm.iter().map(|calm| calm.length()).fold(0.0, f32::max);
        for calm in &mut calm {
            *calm *= (FASTEST / most).min(1.0);
        }
        let each = || self.soft.speeds.iter().zip(&calm);
        let left = each().map(|(speed, calm)| {
            let off = speed.distance(*calm);
            (FASTEST - calm.length()).max(0.0) / off.max(f32::MIN_POSITIVE)
        });
        let kept = left.fold(1.0, f32::min);
        for (speed, calm) in self.soft.speeds.iter_mut().zip(calm) {
            *speed = calm + (*speed - calm) * kept;
        }
    }

    fn gone(&self, h: f32) -> (Vec<Vec3>, Vec<Vec3>) {
        let each = self.soft.at.iter().zip(&self.soft.speeds);
        if !self.free {
            let on = each.map(|(at, speed)| *at + *speed * h);
            return (on.collect(), self.soft.speeds.clone());
        }
        let (gone, spun) = self.whole(&self.soft.speeds);
        let slowed = at_most(spun, FASTEST_TURN / h);
        let turn = Quat::from_scaled_axis(slowed * h);
        let on = each.zip(&self.arms).map(|((at, speed), arm)| {
            let bends = *speed - gone - spun.cross(*arm);
            let turned = turn.turns(*arm);
            (
                *at + (gone + bends) * h + (turned - *arm),
                gone + bends + slowed.cross(turned),
            )
        });
        on.unzip()
    }

    fn lights(&self, hook: &Hook) -> [f32; 8] {
        let mut lights = [0.0; 8];
        for (own, (node, share)) in lights
            .iter_mut()
            .zip(hook.on.nodes.iter().zip(hook.on.shares))
        {
            let mass = self.soft.masses().get(index(*node)).copied();
            *own = mass.map_or(0.0, |mass| share * over(mass));
        }
        lights
    }

    fn hand_on(&mut self) {
        let [spun, dulled] = std::mem::take(&mut self.turned);
        for hook in &mut self.hooks {
            let push = std::mem::take(&mut hook.pushed);
            if push == Vec3::ZERO {
                continue;
            }
            for (speed, share) in self.soft.speeds.iter_mut().zip(&hook.row) {
                *speed += push * *share;
            }
        }
        if spun == Vec3::ZERO && dulled == Vec3::ZERO {
            return;
        }
        let arms = self.arms.iter().zip(&self.dulls);
        for (speed, (arm, dull)) in self.soft.speeds.iter_mut().zip(arms) {
            *speed += spun.cross(*arm - *dull) - dulled.cross(*arm);
        }
    }

    fn turn_by(&mut self, hook: usize, push: Vec3) {
        let Some(own) = self.hooks.get(hook) else {
            return;
        };
        let by = self.turns(own, push);
        for (own, by) in self.turned.iter_mut().zip(by) {
            *own += by;
        }
    }

    fn turns(&self, hook: &Hook, push: Vec3) -> [Vec3; 2] {
        if !self.free {
            return [Vec3::ZERO; 2];
        }
        let spun = self.ease * hook.arm.cross(push);
        [spun, self.ease * (hook.dull.cross(push) - self.curl * spun)]
    }
}

impl Body for Stuffed<'_> {
    fn hooks(&self) -> usize {
        self.hooks.len()
    }

    fn hook(&mut self, Grip { on, .. }: Grip) -> usize {
        let give = self.soft.gives();
        let mut row = vec![0.0; self.before.len()];
        for (node, share) in on.nodes.iter().zip(on.shares) {
            for (own, by) in row.iter_mut().zip(give.row(*node)) {
                *own += by * share;
            }
        }
        self.hooks.push(Hook {
            on,
            row,
            beside: Vec::new(),
            own: 0.0,
            arm: Vec3::ZERO,
            dull: Vec3::ZERO,
            speed: Vec3::ZERO,
            pushed: Vec3::ZERO,
        });
        self.hooks.len() - 1
    }

    fn link(&mut self, tight: usize) {
        let places = self.hooks.iter().take(tight).map(|hook| hook.on);
        let places: Vec<Bound> = places.collect();
        for (at, hook) in self.hooks.iter_mut().enumerate() {
            hook.own = gets(&hook.row, &hook.on);
            if at < tight {
                let beside = places.iter().map(|on| gets(&hook.row, on));
                hook.beside = beside.collect();
            }
        }
        self.reach();
        self.listen();
    }

    fn fall(&mut self, step: &Step, part: f32) {
        let h = step.h;
        let parts = f32::from(step.count);
        self.passed = part / parts;
        self.ahead = ((part + 1.0) / parts).min(1.0);
        if self.free {
            let slowed = 1.0 / (1.0 + self.soft.drag * h);
            let drag = self.soft.drag;
            let winds = self.soft.wind().unwrap_or(&[]).iter();
            let winds: Vec<Vec3> = winds.map(|wind| *wind * drag).collect();
            let winds = winds.into_iter().chain(std::iter::repeat(Vec3::ZERO));
            let falls = step.gravity + self.soft.borne;
            for (speed, wind) in self.soft.speeds.iter_mut().zip(winds) {
                *speed = (*speed + (falls + wind) * h) * slowed;
            }
        }
        let (ahead, _) = self.gone(h);
        let pushes = self.soft.strained(&ahead, self.ahead).into_iter();
        let mut by = self.soft.gives().spread(pushes.map(|push| push * h));
        if self.free {
            let (gone, spun) = self.whole(&by);
            for (own, arm) in by.iter_mut().zip(&self.arms) {
                *own -= gone + spun.cross(*arm);
            }
        }
        for (speed, by) in self.soft.speeds.iter_mut().zip(by) {
            *speed += by;
        }
        let speed = if self.free { self.wobble() } else { 0.0 };
        self.dull(1.0 / (1.0 + self.soft.calms(speed) * h));
        self.listen();
    }

    fn go(&mut self, h: f32) {
        self.flush();
        self.passed = self.ahead;
        (self.soft.at, self.soft.speeds) = self.gone(h);
        if let Some(led) = &self.soft.led {
            let goals = led.from.iter().zip(&led.to).zip(&led.speeds);
            let own = self.soft.at.iter_mut().zip(&mut self.soft.speeds);
            for ((at, speed), ((from, to), going)) in own.zip(goals) {
                let goal = from.lerp(*to, self.passed);
                let off = *at - goal;
                let far = off.length();
                if far > led.gives {
                    let way = off / far;
                    *at = goal + way * led.gives;
                    *speed -= way * (*speed - *going).dot(way).max(0.0);
                }
            }
        }
        self.poise();
        self.weigh();
        self.reach();
        self.listen();
    }

    fn flush(&mut self) {
        self.hand_on();
        self.hold_back();
    }

    fn end(mut self: Box<Self>) {
        self.flush();
        self.soft.settle(std::mem::take(&mut self.before));
    }

    fn place(&self, hook: usize) -> Stood {
        let hook = self.hooks.get(hook);
        hook.map_or(Vec3::ZERO, |hook| hook.on.blend(&self.soft.at))
            .into()
    }

    fn posed(&self, hook: usize) -> (Stood, Vec3) {
        let hook = self.hooks.get(hook).zip(self.soft.led.as_ref());
        hook.map_or((Stood::default(), Vec3::ZERO), |(hook, led)| {
            let [from, to] = [&led.from, &led.to].map(|all| hook.on.blend(all));
            (
                from.lerp(to, self.passed).into(),
                hook.on.blend(&led.speeds),
            )
        })
    }

    fn allowed(&self, _: usize) -> Option<f32> {
        self.soft.led.as_ref().map(|led| led.gives)
    }

    fn speed(&self, hook: usize) -> Vec3 {
        let [spun, dulled] = self.turned;
        self.hooks.get(hook).map_or(Vec3::ZERO, |hook| {
            if self.loose.is_some() {
                return hook.on.blend(&self.soft.speeds);
            }
            hook.speed + spun.cross(hook.arm - hook.dull) - dulled.cross(hook.arm)
        })
    }

    fn moves(&self, hook: usize, push: Vec3) -> Vec3 {
        self.hooks.get(hook).map_or(Vec3::ZERO, |hook| {
            if self.loose.is_some() {
                let each = self.lights(hook).into_iter().zip(hook.on.shares);
                return push * each.map(|(light, share)| light * share).sum::<f32>();
            }
            let [spun, dulled] = self.turns(hook, push);
            push * hook.own + spun.cross(hook.arm - hook.dull) - dulled.cross(hook.arm)
        })
    }

    fn push(&mut self, hook: usize, push: Vec3) {
        if self.loose.is_some()
            && let Some(own) = self.hooks.get(hook)
        {
            let (nodes, lights) = (own.on.nodes, self.lights(own));
            for (node, light) in nodes.iter().zip(lights) {
                if let Some(speed) = self.soft.speeds.get_mut(index(*node)) {
                    *speed += push * light;
                }
            }
        }
        let Some(own) = self.hooks.get_mut(hook) else {
            return;
        };
        own.pushed += push;
        if self.loose.is_some() {
            self.turn_by(hook, push);
            return;
        }
        let beside = std::mem::take(&mut own.beside);
        for (other, share) in self.hooks.iter_mut().zip(&beside) {
            other.speed += push * *share;
        }
        let Some(own) = self.hooks.get_mut(hook) else {
            return;
        };
        own.beside = beside;
        self.turn_by(hook, push);
    }

    fn ahead(&self, hook: usize, gone: f32) -> Stood {
        let speed = match (&self.loose, self.hooks.get(hook)) {
            (Some(before), Some(hook)) => hook.on.blend(before),
            _ => self.speed(hook),
        };
        self.place(hook).on(speed * gone)
    }

    fn loosen(&mut self, on: bool) {
        if let Some(before) = self.loose.take() {
            self.soft.speeds = before;
        }
        self.hand_on();
        self.listen();
        self.loose = on.then(|| self.soft.speeds.clone());
    }
}

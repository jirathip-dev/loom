use super::ends::{End, Field, Stood};
use super::pace::of_late;
use super::{Soft as Springy, Step, over};
use crate::soft::{Dab, Dabs, Load};
use glam::Vec3;

pub const SLOP: f32 = 0.001;
pub const PUSH_OUT: f32 = 3.0;
const DAMPING: f32 = 10.0;
const DRAWN: f32 = 0.1;
pub const HERTZ: f32 = 60.0;

/// What holds two things off each other in this step: where their places are, and how far apart these were when the way between them was found.
#[derive(Clone, Copy, Debug, Default)]
pub struct Line {
    pub ends: [End; 2],
    rest: f32,
}

/// What a dab has come to in this step.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub lines: [Option<Line>; 3],
    pub coming: f32,
    pub slides: Vec3,
    pub spent: f32,
    /// Where they met, by how hard they pushed there.
    pub met: Vec3,
    began: Stood,
}

pub fn springy(h: f32) -> Springy {
    Springy::new(HERTZ.min(0.25 / h), DAMPING, h)
}

/// The most a push of `pushed` may grow to. What moves on is looked ahead for before it moves; once it has moved, a push over a `gap` that is left would be for a way that nothing may go.
pub fn most(gap: f32, moves_on: bool, pushed: f32) -> f32 {
    if gap > 0.0 && !moves_on {
        pushed
    } else {
        f32::MAX
    }
}

impl Dab {
    /// `ends` are those of the dab, `posed` what stands for each where its pose has it, and how much further it may give. A pose that sets off takes along what does not go as fast yet, so the two come together as fast as the faster of these does.
    pub fn ready(&mut self, field: &Field, ends: [End; 2], posed: [Option<(End, f32)>; 2]) {
        let rest = self.gap - field.apart(ends).dot(self.normal);
        let [one, other] = posed;
        let behind = |posed: Option<(End, f32)>, at: usize| {
            let (end, gives) = posed?;
            let mut ends = ends;
            *ends.get_mut(at)? = end;
            let rest = rest + gives;
            Some(Line { ends, rest })
        };
        let lines = [Some(Line { ends, rest }), behind(one, 0), behind(other, 1)];
        let speeds = lines.iter().flatten().map(|line| {
            let [one, other] = line.ends.map(|end| field.driven(end));
            other - one
        });
        let closes = |speed: &Vec3| -speed.dot(self.normal);
        let speed = speeds.max_by(|a, b| closes(a).total_cmp(&closes(b)));
        let speed = speed.unwrap_or(Vec3::ZERO);
        self.live = Live {
            lines,
            coming: closes(&speed),
            began: field.place(ends[1]),
            slides: speed + self.normal * closes(&speed),
            ..Live::default()
        };
        for (load, line) in self.loads.iter_mut().zip(&self.live.lines) {
            if line.is_none() {
                *load = Load::default();
            }
            load.dragged -= self.normal * load.dragged.dot(self.normal);
        }
    }

    fn place(&self, field: &Field) -> Vec3 {
        let Some(Line { ends, rest }) = self.live.lines[0] else {
            return self.ends[1];
        };
        let gap = rest + field.apart(ends).dot(self.normal);
        let share = if matches!(ends[0], End::Soft(..) | End::Posed(..)) {
            0.5
        } else {
            1.0
        };
        self.ends[1] + self.live.began.to(field.place(ends[1])) - self.normal * (gap * share)
    }

    fn held(&mut self) -> impl Iterator<Item = (&mut Load, Line)> {
        let first = usize::from(self.strides);
        let each = self.loads.iter_mut().zip(self.live.lines).skip(first);
        each.filter_map(|(load, line)| Some((load, line?)))
    }

    fn warm(&mut self, field: &mut Field) {
        if let Some(load) = self.loads.first_mut().filter(|_| self.strides) {
            *load = Load::default();
        }
        let normal = self.normal;
        for (load, line) in self.held() {
            field.part(line.ends, normal * load.pushed + load.dragged);
        }
    }

    fn solve(&mut self, field: &mut Field, friction: f32, h: f32, soft: Option<Springy>) -> f32 {
        let normal = self.normal;
        let mut change = 0.0_f32;
        for (load, Line { ends, rest }) in self.held() {
            if load.pushed > 0.0 {
                let speed = field.parting(ends);
                let aside = speed - normal * speed.dot(normal);
                let far = aside.length();
                if far > 0.0 {
                    let mass = over(field.give(ends, aside / far));
                    let to = load.dragged - aside * mass;
                    let to = to.clamp_length_max(friction * load.pushed);
                    let by = to - load.dragged;
                    load.dragged = to;
                    field.part(ends, by);
                }
            } else {
                field.part(ends, -load.dragged);
                load.dragged = Vec3::ZERO;
            }
            let gap = rest + field.apart(ends).dot(normal);
            let (bias, firm) = match soft {
                _ if gap > 0.0 => (gap / h, Springy::HARD),
                Some(soft) => {
                    let deep = (gap + SLOP).min(0.0);
                    ((soft.rate * deep).max(-PUSH_OUT), soft)
                }
                None => (0.0, Springy::HARD),
            };
            let speed = field.parting(ends).dot(normal);
            let gives = field.give(ends, normal);
            let by = -over(gives) * firm.mass * (speed + bias) - firm.impulse * load.pushed;
            let limit = most(gap, soft.is_some(), load.pushed);
            let to = (load.pushed + by).max(0.0).min(limit);
            field.part(ends, normal * (to - load.pushed));
            change = change.max((to - load.pushed).abs() * gives);
            load.pushed = to;
        }
        change
    }
}

impl Dab {
    pub fn ends(&self) -> Option<[End; 2]> {
        self.live.lines[0].map(|line| line.ends)
    }

    fn stride(&mut self, field: &mut Field, friction: f32, (gone, stride, h): (f32, f32, f32)) {
        let Some(Line { ends, rest }) = self.live.lines[0] else {
            return;
        };
        let normal = self.normal;
        let gap = rest + field.apart_by(ends, (gone, h)).dot(normal);
        let gives = field.give(ends, normal);
        if gives <= 0.0 {
            return;
        }
        let parting = field.parting(ends);
        let speed = parting.dot(normal);
        let push = -(speed + gap.max(0.0) / stride) / gives;
        if push > 0.0 {
            let aside = parting - normal * speed;
            let far = aside.length();
            let mut by = normal * push;
            if far > 0.0 {
                let way = aside / far;
                let stop = far * over(field.give(ends, way));
                by -= way * stop.min(friction * push);
            }
            field.part(ends, by);
            if let Some(load) = self.loads.first_mut() {
                load.pushed += push;
            }
        }
        let deep = -(gap + SLOP);
        let [first, second] = self.firm;
        let poses = self.live.lines.iter().skip(1).zip([second, first]);
        let yields = poses.filter(|(_, firm)| !firm);
        let yields = yields.filter_map(|(line, _)| line.as_ref());
        let left = yields.map(|line| line.rest + field.apart(line.ends).dot(normal) - gap);
        let left = left.fold(f32::MAX, f32::min);
        if deep > 0.0 && left > 0.0 {
            let out = (deep * DRAWN).min(PUSH_OUT * stride).min(left);
            let light = field.shifts(ends, h);
            field.shift(ends, normal * (out * over(light)));
        }
    }
}

impl Dabs {
    /// Holds a cloth off what it touches for one stride. It goes over all places in the same order each time: what is seen to but once would come to rest elsewhere in another.
    pub fn stride(&mut self, field: &mut Field, on: (f32, f32, f32)) {
        for dab in self.each.iter_mut().filter(|dab| dab.strides) {
            dab.stride(field, self.friction, on);
        }
    }

    /// Starts from what was pushed before. A cloth is held off anew in each stride.
    pub fn warm(&mut self, field: &mut Field) {
        for dab in &mut self.each {
            dab.warm(field);
        }
    }

    /// The two that the first of what goes in strides is between, if any does.
    pub fn strides(&self) -> Option<[End; 2]> {
        self.each.iter().find(|dab| dab.strides)?.ends()
    }

    /// Goes over them once each way, and gives the most the last of it changed the speed of any.
    pub fn solve(&mut self, field: &mut Field, h: f32, soft: Option<Springy>) -> f32 {
        let friction = self.friction;
        for dab in &mut self.each {
            dab.solve(field, friction, h, soft);
        }
        let back = self.each.iter_mut().rev();
        back.map(|dab| dab.solve(field, friction, h, soft))
            .fold(0.0, f32::max)
    }

    /// Starts from the force it bore of late, now that a part of a step is `h` long.
    pub fn refit(&mut self, h: f32) {
        for dab in &mut self.each {
            for load in &mut dab.loads {
                let push = load.bore.unwrap_or(Vec3::ZERO) * h;
                load.pushed = push.dot(dab.normal).max(0.0);
                load.dragged = push - dab.normal * push.dot(dab.normal);
            }
        }
    }

    pub fn remember(&mut self, step: &Step) {
        for dab in &mut self.each {
            for load in &mut dab.loads {
                let push = dab.normal * load.pushed + load.dragged;
                load.bore = Some(of_late(load.bore, push, step));
            }
        }
        self.sane();
    }

    pub fn bear(&mut self, field: &Field) {
        for dab in &mut self.each {
            let pushed: f32 = dab.loads.iter().map(|load| load.pushed).sum();
            if pushed > 0.0 {
                dab.live.met += dab.place(field) * pushed;
                dab.live.spent += pushed;
            }
        }
    }

    fn sane(&mut self) {
        let sound = |dab: &Dab| {
            let each = dab.loads.iter();
            each.into_iter()
                .all(|load| load.pushed.is_finite() && load.bore.is_none_or(Vec3::is_finite))
        };
        self.each.retain(sound);
    }
}

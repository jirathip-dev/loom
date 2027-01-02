use super::{
    Alone, Bent, Body, End, FASTEST, Field, Knot, Motions, Soft as Springy, Step, Stuffed, Woven,
    over, springy,
};
use crate::Soft;
use crate::soft::{Against, Dab, Dabs, Grip, Seam, Softs};
use crate::turn::Turn;
use crate::world::index;
use std::collections::BTreeSet;

const SWEEPS: u8 = 32;
const SETTLED: f32 = 1.0;
const TIED: f32 = 0.3;
const LEVEL: f32 = 0.001;

/// The soft pieces of one step, as the solver moves them beside the hard ones.
pub struct Yielding<'a> {
    bodies: Vec<Option<Box<dyn Body + 'a>>>,
    touching: Vec<&'a mut Dabs>,
    knots: Vec<Knot<'a>>,
    alone: Vec<Alone>,
    seams: Vec<&'a mut Seam>,
    led: bool,
}

#[derive(Default)]
struct Group {
    touching: BTreeSet<usize>,
    knots: BTreeSet<usize>,
}

type Bodies<'a> = [Option<Box<dyn Body + 'a>>];

fn hold(bodies: &mut Bodies, slot: usize, on: Grip) -> End {
    let body = bodies.get_mut(slot).and_then(Option::as_mut);
    body.map_or(End::Still, |body| End::Soft(slot, body.hook(on)))
}

fn posed(bodies: &Bodies, end: End) -> Option<(End, f32)> {
    let End::Soft(slot, hook) = end else {
        return None;
    };
    let gives = bodies.get(slot)?.as_ref()?.allowed(hook)?;
    Some((End::Posed(slot, hook), gives))
}

fn counts(bodies: &Bodies) -> Vec<usize> {
    let each = bodies.iter();
    each.map(|body| body.as_ref().map_or(0, |body| body.hooks()))
        .collect()
}

fn strides(bodies: &Bodies, end: End) -> bool {
    let End::Soft(slot, _) = end else {
        return false;
    };
    let body = bodies.get(slot).and_then(Option::as_ref);
    body.is_some_and(|body| body.strides(1.0) > 0)
}

fn gives(bodies: &Bodies, slot: usize, on: &Grip) -> bool {
    let body = bodies.get(slot).and_then(Option::as_ref);
    body.is_some_and(|body| body.strides(1.0) > 0 && !body.pinned(&on.on))
}

fn led(bodies: &Bodies, slot: usize) -> bool {
    let body = bodies.get(slot).and_then(Option::as_ref);
    body.is_some_and(|body| body.led())
}

fn free(dab: &Dab) -> bool {
    dab.strides && !dab.led
}

fn stiff(bodies: &Bodies, end: End) -> End {
    match end {
        End::Soft(slot, hook) if strides(bodies, end) => End::Posed(slot, hook),
        _ => end,
    }
}

fn hits(softs: &Softs, motions: &Motions) -> Vec<f32> {
    let mut hits = vec![0.0_f32; softs.each.len()];
    for dabs in softs.touching.iter().filter(|dabs| !dabs.idle) {
        let each = dabs.each.iter().map(|dab| softs.yields(dabs, dab));
        let least = each.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])]);
        let [beside, own] = least.unwrap_or_default();
        let lights = softs.lights(dabs);
        let (beside, own) = (beside * lights[0], own * lights[1]);
        let other = match dabs.other {
            Against::Ground | Against::Soft(_) => beside,
            Against::Piece(slot, _) => motions.get(index(slot)).lightness,
        };
        let speed = dabs.coming.min(FASTEST) * over(own + other);
        let mut hit = |slot: u32, light: f32| {
            if let Some(most) = hits.get_mut(index(slot)) {
                *most = most.max(speed * light);
            }
        };
        hit(dabs.soft, own);
        if let Against::Soft(slot) = dabs.other {
            hit(slot, other);
        }
    }
    hits
}

impl<'a> Yielding<'a> {
    pub fn of(softs: &'a mut Softs, motions: &mut Motions, step: &Step) -> Self {
        let keeps = softs.refit(step.h);
        for seam in softs.seams.iter_mut().flatten() {
            seam.live = seam.ends(|slot, on| {
                let soft = softs.each.get(slot).and_then(Option::as_ref);
                soft.map_or(End::Still, |soft| End::Fixed(soft.at(&on)))
            });
        }
        let hits = hits(softs, motions);
        let strips = softs.strips(step.dt());
        let awake = |(soft, hit): (&'a mut Option<Soft>, f32)| {
            let soft = soft.as_mut().filter(|soft| !soft.asleep())?;
            let body: Box<dyn Body + 'a> = if soft.row().is_some() {
                Box::new(Bent::new(soft, step)?)
            } else if soft.web().is_some() {
                Box::new(Woven::new(soft, step)?)
            } else {
                Box::new(Stuffed::new(soft, step.h, (keeps, hit)))
            };
            Some(body)
        };
        let bodies = softs.each.iter_mut().zip(hits).map(awake).collect();
        let touching = softs.touching.iter_mut().filter(|dabs| !dabs.idle);
        let (knotted, touching): (Vec<_>, Vec<_>) = touching.partition(|dabs| dabs.care);
        let knots = knotted.into_iter().zip(strips);
        let mut yielding = Self {
            bodies,
            touching,
            knots: knots
                .filter_map(|(dabs, strips)| Knot::new(dabs, strips))
                .collect(),
            alone: Vec::new(),
            seams: softs.seams.iter_mut().flatten().collect(),
            led: false,
        };
        yielding.hold_seams();
        yielding.sort();
        yielding.take_hold(motions);
        for knot in &mut yielding.knots {
            knot.tie(&mut yielding.bodies, step.dt());
        }
        let busy = yielding.busy();
        yielding.alone = Alone::all(&mut yielding.knots, &busy, step);
        yielding
    }

    fn busy(&self) -> BTreeSet<usize> {
        let touching = self.touching.iter().flat_map(|dabs| {
            let other = match dabs.other {
                Against::Soft(slot) => slot,
                Against::Ground | Against::Piece(..) => dabs.soft,
            };
            [dabs.soft, other].map(index)
        });
        let mut busy: BTreeSet<usize> = touching.collect();
        for seam in &self.seams {
            seam.ends(|slot, _| {
                busy.insert(slot);
                End::Still
            });
        }
        busy
    }

    fn groups(&self, motions: &Motions) -> Vec<Group> {
        let each = self.touching.iter().map(|dabs| {
            let other = match dabs.other {
                Against::Ground => None,
                Against::Soft(..) => Some(dabs.other),
                Against::Piece(slot, _) => {
                    let free = motions.get(index(slot)).lightness > 0.0;
                    free.then_some(Against::Piece(slot, 0))
                }
            };
            std::iter::once(Against::Soft(dabs.soft)).chain(other)
        });
        let touching: Vec<Vec<Against>> = each.map(Iterator::collect).collect();
        let near_by = self.knots.iter().map(Knot::is_near);
        let mut left: BTreeSet<usize> = (0..)
            .zip(near_by)
            .filter(|own| own.1)
            .map(|own| own.0)
            .collect();
        let mut groups = Vec::new();
        while let Some(first) = left.pop_first() {
            let mut group = Group::default();
            let mut near = BTreeSet::new();
            let mut more = vec![first];
            while !more.is_empty() {
                near.extend(
                    more.iter()
                        .filter_map(|at| self.knots.get(*at))
                        .flat_map(Knot::both),
                );
                group.knots.extend(more);
                let mut before = 0;
                while near.len() > before {
                    before = near.len();
                    for ends in &touching {
                        if ends.iter().any(|end| near.contains(end)) {
                            near.extend(ends);
                        }
                    }
                }
                let joins = |at: &usize| {
                    let both = self.knots.get(*at).map(Knot::both);
                    both.is_some_and(|both| both.iter().any(|end| near.contains(end)))
                };
                more = left.iter().copied().filter(joins).collect();
                left.retain(|at| !more.contains(at));
            }
            let on = |(at, ends): (usize, &Vec<Against>)| {
                ends.iter().any(|end| near.contains(end)).then_some(at)
            };
            group.touching = touching.iter().enumerate().filter_map(on).collect();
            groups.push(group);
        }
        groups
    }

    fn hold_seams(&mut self) {
        let bodies = &mut self.bodies;
        for seam in &mut self.seams {
            let awake = seam.ends(|slot, on| hold(bodies, slot, on.into()));
            for (own, end) in seam.live.iter_mut().zip(awake) {
                if !matches!(end, End::Still) {
                    *own = end;
                }
            }
            seam.posed = seam.live.map(|end| posed(bodies, end));
            seam.strides = seam.live.map(|end| strides(bodies, end));
        }
    }

    fn sort(&mut self) {
        let bodies = &self.bodies;
        for dabs in &mut self.touching {
            let other = match dabs.other {
                Against::Soft(slot) => Some(index(slot)),
                Against::Ground | Against::Piece(..) => None,
            };
            let slots = [Some(index(dabs.soft)), other];
            let led = slots.into_iter().flatten().any(|slot| led(bodies, slot));
            for dab in &mut dabs.each {
                let own = gives(bodies, index(dabs.soft), &dab.on[1]);
                dab.strides = own || other.is_some_and(|slot| gives(bodies, slot, &dab.on[0]));
                dab.led = led && dab.strides;
                dabs.care |= dab.led;
            }
            self.led |= led;
        }
    }

    fn take_hold(&mut self, motions: &mut Motions) {
        let bodies = &mut self.bodies;
        let mut ends = Vec::new();
        let mut tight = Vec::new();
        for loose in [false, true] {
            if loose {
                tight = counts(bodies);
            }
            for dabs in &self.touching {
                for dab in dabs.each.iter().filter(|dab| free(dab) == loose) {
                    let other = match dabs.other {
                        Against::Ground => End::Still,
                        Against::Soft(slot) => hold(bodies, index(slot), dab.on[0]),
                        Against::Piece(slot, _) => {
                            let motion = motions.get(index(slot));
                            let on = dab.ends[0] - dab.roll - motion.at;
                            End::Piece(index(slot), motion.turn.inverse().turns(on), dab.roll)
                        }
                    };
                    let own = [other, hold(bodies, index(dabs.soft), dab.on[1])];
                    ends.push(if dab.strides {
                        own
                    } else {
                        own.map(|end| stiff(bodies, end))
                    });
                }
            }
        }
        for (body, tight) in bodies.iter_mut().zip(tight) {
            if let Some(body) = body {
                body.link(tight);
            }
        }
        let mut field = Field { motions, bodies };
        let mut ends = ends.into_iter();
        for loose in [false, true] {
            let dabs = self.touching.iter_mut().flat_map(|dabs| &mut dabs.each);
            let dabs = dabs.filter(|dab| free(dab) == loose);
            for (dab, ends) in dabs.zip(ends.by_ref()) {
                let posed = ends.map(|end| posed(field.bodies, end));
                dab.ready(&field, ends, posed);
                if dab.led {
                    field.halt(ends, dab.firm);
                }
            }
        }
    }

    pub fn fall(&mut self, step: &Step, part: u8) {
        for (slot, body) in self.bodies.iter_mut().enumerate() {
            let alone = self.alone.iter().any(|own| own.slots.contains(&slot));
            if let Some(body) = body.as_mut().filter(|_| !alone) {
                body.fall(step, f32::from(part));
            }
        }
        for own in &self.alone {
            let fine = step.cut(own.cut);
            let first = part * own.cut;
            let last = first + own.cut - 1;
            for part in first..=last {
                for slot in &own.slots {
                    if let Some(body) = self.bodies.get_mut(*slot).and_then(Option::as_mut) {
                        body.fall(&fine, f32::from(part));
                    }
                }
                if part < last {
                    own.pass(&mut self.knots, &mut self.bodies, step.h);
                }
            }
        }
    }

    pub fn warm(&mut self, motions: &mut Motions) {
        let mut field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        for seam in &self.seams {
            seam.warm(&mut field);
        }
        for dabs in &mut self.touching {
            dabs.warm(&mut field);
        }
        for knot in &mut self.knots {
            knot.warm(&mut self.bodies);
        }
    }

    fn stride(&mut self, motions: &mut Motions, h: f32) {
        let bodies = self.bodies.iter().flatten();
        let count = bodies.map(|body| body.strides(h)).max().unwrap_or(0);
        if count == 0 {
            return;
        }
        let loosen = |bodies: &mut Bodies, on: bool| {
            let own = bodies.iter_mut().flatten();
            own.for_each(|body| body.loosen(on));
        };
        loosen(&mut self.bodies, true);
        for stride in 0..count {
            let share = 1.0 / f32::from(count);
            let gone = f32::from(stride) * share;
            let long = |count: u8, own: u8| {
                let goes = own > 0 && stride % (count / own.max(1)) == 0;
                goes.then(|| h / f32::from(own))
            };
            for body in self.bodies.iter_mut().flatten() {
                if let Some(own) = long(count, body.strides(h)) {
                    body.pull(gone + own / h, own);
                }
            }
            let mut field = Field {
                motions,
                bodies: &mut self.bodies,
            };
            let longest = |field: &Field, ends: [End; 2]| {
                let each = ends.map(|end| long(count, field.strides(end, h)));
                each.into_iter().flatten().reduce(f32::max)
            };
            for seam in self.seams.iter().filter(|seam| seam.thin()) {
                if let Some(own) = longest(&field, seam.live) {
                    seam.stride(&mut field, (gone * h, own, h));
                }
            }
            for dabs in self.touching.iter_mut().rev() {
                let ends = dabs.strides();
                if let Some(own) = ends.and_then(|ends| longest(&field, ends)) {
                    dabs.stride(&mut field, (gone * h, own, h));
                }
            }
            for body in self.bodies.iter_mut().flatten() {
                if let Some(own) = long(count, body.strides(h)) {
                    body.stride(own);
                }
            }
        }
        loosen(&mut self.bodies, false);
    }

    fn sweep(&mut self, motions: &mut Motions, on: (f32, Option<Springy>)) {
        let groups = self.groups(motions);
        let tied: BTreeSet<usize> = groups
            .iter()
            .flat_map(|own| &own.touching)
            .copied()
            .collect();
        let loose = (0..self.touching.len()).filter(|at| !tied.contains(at));
        self.settle(
            motions,
            on,
            &Group {
                touching: loose.collect(),
                knots: BTreeSet::new(),
            },
        );
        for group in &groups {
            self.settle(motions, on, group);
        }
        let mut pushed: BTreeSet<usize> = groups.into_iter().flat_map(|own| own.knots).collect();
        loop {
            let bodies = &mut self.bodies;
            let idle = self
                .knots
                .iter_mut()
                .enumerate()
                .filter(|(at, _)| !pushed.contains(at));
            let new = idle.filter_map(|(at, knot)| {
                knot.solve(bodies, f64::from(on.0), on.1.is_some());
                knot.is_near().then_some(at)
            });
            let new: BTreeSet<usize> = new.collect();
            if new.is_empty() {
                break;
            }
            for group in self.groups(motions) {
                if !group.knots.is_disjoint(&new) {
                    self.settle(motions, on, &group);
                }
            }
            pushed.extend(new);
        }
    }

    fn settle(&mut self, motions: &mut Motions, (h, soft): (f32, Option<Springy>), group: &Group) {
        let mut field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        let tied = !group.knots.is_empty();
        for _ in 0..SWEEPS {
            let mut settled = true;
            for at in &group.touching {
                if let Some(dabs) = self.touching.get_mut(*at) {
                    let least = match (dabs.care, tied) {
                        (true, _) => LEVEL,
                        (false, true) => TIED,
                        (false, false) => SETTLED,
                    };
                    settled &= dabs.solve(&mut field, h, soft) < least;
                }
            }
            for at in &group.knots {
                if let Some(knot) = self.knots.get_mut(*at) {
                    let most = knot.solve(field.bodies, f64::from(h), soft.is_some());
                    settled &= most < f64::from(LEVEL);
                }
            }
            if settled {
                break;
            }
        }
    }

    /// What a pose holds off a cloth is held off first: else it would push the cloth further in the strides than the pose lets it go.
    pub fn solve(&mut self, motions: &mut Motions, step: &Step, biased: bool) {
        let soft = biased.then(|| springy(step.h));
        if biased {
            if self.led {
                self.sweep(motions, (step.h, soft));
            }
            self.stride(motions, step.h);
        }
        let mut field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        for seam in &mut self.seams {
            seam.solve(&mut field, step, biased);
        }
        self.sweep(motions, (step.h, soft));
    }

    pub fn go(&mut self, h: f32) {
        for body in self.bodies.iter_mut().flatten() {
            body.go(h);
        }
        for knot in &mut self.knots {
            knot.go(&self.bodies);
        }
    }

    /// Ends a part of a step: what was pushed in it is told to the whole, and counted.
    pub fn bear(&mut self, motions: &mut Motions) {
        for body in self.bodies.iter_mut().flatten() {
            body.flush();
        }
        let field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        for dabs in &mut self.touching {
            dabs.bear(&field);
        }
        for knot in &mut self.knots {
            knot.bear(&self.bodies);
        }
    }

    pub fn end(self, step: &Step) {
        for body in self.bodies.into_iter().flatten() {
            body.end();
        }
        for dabs in self.touching {
            dabs.remember(step);
        }
        for knot in self.knots {
            knot.end(step);
        }
        for seam in self.seams {
            seam.remember(step);
        }
    }
}

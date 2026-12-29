use super::{
    Bent, Body, End, FASTEST, Field, Motions, Soft as Springy, Step, Stuffed, Woven, over, springy,
};
use crate::Soft;
use crate::soft::{Against, Dab, Dabs, Grip, Seam, Softs};
use crate::world::index;

const SWEEPS: u8 = 32;
const SETTLED: f32 = 1.0;
const LEVEL: f32 = 0.001;

/// The soft pieces of one step, as the solver moves them beside the hard ones.
pub struct Yielding<'a> {
    bodies: Vec<Option<Box<dyn Body + 'a>>>,
    touching: Vec<&'a mut Dabs>,
    seams: Vec<&'a mut Seam>,
    led: bool,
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
        let touching = softs.touching.iter_mut().filter(|dabs| !dabs.idle);
        let mut yielding = Self {
            bodies: softs.each.iter_mut().zip(hits).map(awake).collect(),
            touching: touching.collect(),
            seams: softs.seams.iter_mut().flatten().collect(),
            led: false,
        };
        yielding.hold_seams();
        yielding.sort();
        yielding.take_hold(motions);
        yielding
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
                            End::Piece(index(slot), motion.turn.inverse() * on, dab.roll)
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
        for body in self.bodies.iter_mut().flatten() {
            body.fall(step, f32::from(part));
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

    fn sweep(&mut self, motions: &mut Motions, h: f32, soft: Option<Springy>) {
        let mut field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        for _ in 0..SWEEPS {
            let settled = self.touching.iter_mut().map(|dabs| {
                let least = if dabs.care { LEVEL } else { SETTLED };
                dabs.solve(&mut field, h, soft) < least
            });
            if settled.fold(true, |all, own| all & own) {
                break;
            }
        }
    }

    /// What a pose holds off a cloth is held off first: else it would push the cloth further in the strides than the pose lets it go.
    pub fn solve(&mut self, motions: &mut Motions, step: &Step, biased: bool) {
        let soft = biased.then(|| springy(step.h));
        if biased {
            if self.led {
                self.sweep(motions, step.h, soft);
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
        self.sweep(motions, step.h, soft);
    }

    pub fn go(&mut self, h: f32) {
        for body in self.bodies.iter_mut().flatten() {
            body.go(h);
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
    }

    pub fn end(self, step: &Step) {
        for body in self.bodies.into_iter().flatten() {
            body.end();
        }
        for dabs in self.touching {
            dabs.remember(step);
        }
        for seam in self.seams {
            seam.remember(step);
        }
    }
}

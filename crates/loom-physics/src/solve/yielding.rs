use super::{Bent, Body, End, FASTEST, Field, Motions, Step, Stuffed, over, springy};
use crate::Soft;
use crate::soft::{Against, Dabs, Grip, Seam, Softs};
use crate::world::index;

const SWEEPS: u8 = 32;
const SETTLED: f32 = 1.0;
const LEVEL: f32 = 0.001;

/// The soft pieces of one step, as the solver moves them beside the hard ones.
pub struct Yielding<'a> {
    bodies: Vec<Option<Box<dyn Body + 'a>>>,
    touching: Vec<&'a mut Dabs>,
    seams: Vec<&'a mut Seam>,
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
    let gives = bodies.get(slot)?.as_ref()?.allowed()?;
    Some((End::Posed(slot, hook), gives))
}

fn hits(softs: &Softs, motions: &Motions) -> Vec<f32> {
    let light = |slot: u32| {
        let soft = softs.each.get(index(slot)).and_then(Option::as_ref);
        soft.filter(|soft| soft.free())
            .map_or(0.0, |soft| 1.0 / soft.mass())
    };
    let mut hits = vec![0.0_f32; softs.each.len()];
    for dabs in softs.touching.iter().filter(|dabs| !dabs.idle) {
        let (own, other) = (
            light(dabs.soft),
            match dabs.other {
                Against::Ground => 0.0,
                Against::Piece(slot, _) => motions.get(index(slot)).lightness,
                Against::Soft(slot) => light(slot),
            },
        );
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
        };
        yielding.take_hold(motions);
        yielding
    }

    fn take_hold(&mut self, motions: &mut Motions) {
        let bodies = &mut self.bodies;
        for seam in &mut self.seams {
            let awake = seam.ends(|slot, on| hold(bodies, slot, on.into()));
            for (own, end) in seam.live.iter_mut().zip(awake) {
                if !matches!(end, End::Still) {
                    *own = end;
                }
            }
            seam.posed = seam.live.map(|end| posed(bodies, end));
        }
        let mut ends = Vec::new();
        for dabs in &self.touching {
            for dab in &dabs.each {
                let other = match dabs.other {
                    Against::Ground => End::Still,
                    Against::Soft(slot) => hold(bodies, index(slot), dab.on[0]),
                    Against::Piece(slot, _) => {
                        let motion = motions.get(index(slot));
                        let on = dab.ends[0] - dab.roll - motion.at;
                        End::Piece(index(slot), motion.turn.inverse() * on, dab.roll)
                    }
                };
                ends.push([other, hold(bodies, index(dabs.soft), dab.on[1])]);
            }
        }
        for body in bodies.iter_mut().flatten() {
            body.link();
        }
        let field = Field { motions, bodies };
        let dabs = self.touching.iter_mut().flat_map(|dabs| &mut dabs.each);
        for (dab, ends) in dabs.zip(ends) {
            let posed = ends.map(|end| posed(field.bodies, end));
            dab.ready(&field, ends, posed);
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
        for dabs in &self.touching {
            dabs.warm(&mut field);
        }
    }

    pub fn solve(&mut self, motions: &mut Motions, step: &Step, biased: bool) {
        let mut field = Field {
            motions,
            bodies: &mut self.bodies,
        };
        let soft = biased.then(|| springy(step.h));
        for seam in &mut self.seams {
            seam.solve(&mut field, step, biased);
        }
        for _ in 0..SWEEPS {
            let each = self.touching.iter_mut();
            let settled = each.map(|dabs| {
                let least = if dabs.bends { LEVEL } else { SETTLED };
                dabs.solve(&mut field, step.h, soft) < least
            });
            if settled.fold(true, |all, own| all & own) {
                break;
            }
        }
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

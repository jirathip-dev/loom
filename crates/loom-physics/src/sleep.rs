use crate::{Kind, Piece, Soft};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

const SLOW: f32 = 0.06;
const PATIENCE: f32 = 0.5;

fn root(parents: &mut [usize], mut at: usize) -> usize {
    while let Some(&up) = parents.get(at)
        && up != at
    {
        let over = parents.get(up).copied().unwrap_or(up);
        if let Some(own) = parents.get_mut(at) {
            *own = over;
        }
        at = over;
    }
    at
}

fn join(parents: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parents, a), root(parents, b));
    if let Some(own) = parents.get_mut(a.max(b)) {
        *own = a.min(b);
    }
}

trait Sleeper {
    fn up(&self) -> bool;
    fn speed(&self) -> f32;
    fn still(&mut self) -> &mut f32;
    fn rest(&mut self, group: u32);
}

impl Sleeper for Piece {
    fn up(&self) -> bool {
        self.kind == Kind::Free && !self.asleep()
    }

    fn speed(&self) -> f32 {
        self.velocity.length() + self.spin.length() * self.reach
    }

    fn still(&mut self) -> &mut f32 {
        &mut self.still
    }

    fn rest(&mut self, group: u32) {
        self.asleep = Some(group);
        self.velocity = Vec3::ZERO;
        self.spin = Vec3::ZERO;
    }
}

impl Sleeper for Soft {
    fn up(&self) -> bool {
        self.free() && !self.asleep()
    }

    fn speed(&self) -> f32 {
        self.swiftest() * self.creeps()
    }

    fn still(&mut self) -> &mut f32 {
        &mut self.still
    }

    fn rest(&mut self, group: u32) {
        self.asleep = Some(group);
        self.speeds.fill(Vec3::ZERO);
    }
}

fn beside<'a, T: Sleeper + 'a>(of: &'a mut Option<T>) -> Option<&'a mut (dyn Sleeper + 'a)> {
    let own = of.as_mut().filter(|own| own.up())?;
    Some(own)
}

/// Puts to sleep what has lain still for long enough with all it touches. In `held`, soft pieces are numbered on from the last hard one.
pub fn settle(
    (pieces, softs): (&mut [Option<Piece>], &mut [Option<Soft>]),
    held: impl Iterator<Item = ([usize; 2], bool)>,
    (busy, floats): (&BTreeSet<usize>, bool),
    dt: f32,
) {
    let hard = pieces.len();
    let each = pieces.iter_mut().map(beside);
    let mut each: Vec<_> = each.chain(softs.iter_mut().map(beside)).collect();
    let mut parents: Vec<usize> = (0..each.len()).collect();
    let (mut bearers, mut stands) = (parents.clone(), Vec::new());
    for ([a, b], bears) in held {
        let both = [a, b].map(|at| each.get(at).is_some_and(Option::is_some));
        if both == [true, true] {
            join(&mut parents, a, b);
            if bears {
                join(&mut bearers, a, b);
            }
        } else if bears {
            stands.push(if both[0] { a } else { b });
        }
    }
    let stands: BTreeSet<usize> = stands
        .into_iter()
        .map(|at| root(&mut bearers, at))
        .collect();
    let mut calm: BTreeMap<usize, f32> = BTreeMap::new();
    for (at, own) in each.iter_mut().enumerate() {
        let Some(own) = own else {
            continue;
        };
        let borne = floats || stands.contains(&root(&mut bearers, at));
        let calms = own.speed() < SLOW && borne && !busy.contains(&at);
        let still = own.still();
        *still = if calms { *still + dt } else { 0.0 };
        let least = calm.entry(root(&mut parents, at)).or_insert(f32::MAX);
        *least = least.min(*still);
    }
    for (at, own) in each.iter_mut().enumerate() {
        let Some(own) = own else {
            continue;
        };
        let group = root(&mut parents, at);
        if calm.get(&group).is_some_and(|still| *still >= PATIENCE) {
            own.rest(named(group, hard));
        }
    }
}

/// Puts to sleep something soft in a slot that is found to lie still by what it lies on.
pub fn lay(soft: &mut Soft, slot: usize) {
    soft.rest(named(slot, 0));
}

fn named(group: usize, hard: usize) -> u32 {
    let own = |at: usize| u32::try_from(at).unwrap_or(0);
    let soft = group.checked_sub(hard);
    soft.map_or_else(|| own(group), |soft| u32::MAX - own(soft))
}

pub fn wake(pieces: &mut [Option<Piece>], group: u32) {
    for piece in pieces.iter_mut().flatten() {
        if piece.asleep == Some(group) {
            piece.wake();
        }
    }
}

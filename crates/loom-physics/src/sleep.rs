use crate::{Kind, Piece};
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

fn free(pieces: &[Option<Piece>], at: usize) -> bool {
    let piece = pieces.get(at).and_then(Option::as_ref);
    piece.is_some_and(|piece| piece.kind == Kind::Free && !piece.asleep())
}

pub fn settle(
    pieces: &mut [Option<Piece>],
    held: impl Iterator<Item = ([usize; 2], bool)>,
    (busy, floats): (&BTreeSet<usize>, bool),
    dt: f32,
) {
    let mut parents: Vec<usize> = (0..pieces.len()).collect();
    let (mut bearers, mut stands) = (parents.clone(), Vec::new());
    for ([a, b], bears) in held {
        let both = [a, b].map(|at| free(pieces, at));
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
    for (at, piece) in pieces.iter_mut().enumerate() {
        let Some(piece) = piece.as_mut() else {
            continue;
        };
        if piece.kind != Kind::Free || piece.asleep() {
            continue;
        }
        let speed = piece.velocity.length() + piece.spin.length() * piece.reach;
        let borne = floats || stands.contains(&root(&mut bearers, at));
        let still = speed < SLOW && borne && !busy.contains(&at);
        piece.still = if still { piece.still + dt } else { 0.0 };
        let least = calm.entry(root(&mut parents, at)).or_insert(f32::MAX);
        *least = least.min(piece.still);
    }
    for (at, piece) in pieces.iter_mut().enumerate() {
        let Some(piece) = piece.as_mut() else {
            continue;
        };
        let group = root(&mut parents, at);
        let rested = calm.get(&group).is_some_and(|still| *still >= PATIENCE);
        if rested && piece.kind == Kind::Free && !piece.asleep() {
            piece.asleep = u32::try_from(group).ok();
            piece.velocity = glam::Vec3::ZERO;
            piece.spin = glam::Vec3::ZERO;
        }
    }
}

pub fn wake(pieces: &mut [Option<Piece>], group: u32) {
    for piece in pieces.iter_mut().flatten() {
        if piece.asleep == Some(group) {
            piece.wake();
        }
    }
}

use crate::ground::{Height, Over, on_ground};
use crate::meet::{STEPS, Spot, Way, on_way, start};
use crate::path::{Mover, Near, follow};
use crate::shape::Placed;
use crate::sleep;
use crate::solve::Touching;
use crate::world::{index, number};
use crate::{Kind, Piece, World};
use glam::{Mat3, Vec3};
use std::collections::{BTreeMap, BTreeSet};

const NEAR: f32 = 0.02;

struct Solid {
    shape: Placed,
    swing: f32,
}

/// A piece as the others meet it in one step.
pub struct Seen {
    slot: usize,
    solids: Vec<Solid>,
    low: Vec3,
    high: Vec3,
    margin: f32,
    awake: bool,
    free: bool,
    by: Vec3,
    lightness: f32,
}

impl Seen {
    fn way(&self, solid: &Solid, other: &Self, last: &Solid) -> Way {
        let swing = [solid.swing, last.swing];
        let second = if self.free == other.free {
            swing[1] > swing[0] || (swing[0] <= 0.0 && other.by.length() > self.by.length())
        } else {
            other.free
        };
        Way {
            gone: [Vec3::ZERO; 2],
            by: other.by - self.by,
            left: STEPS,
            swing,
            second,
        }
    }

    fn fast(&self) -> bool {
        self.free && self.awake && self.by.length() > NEAR
    }
}

struct Found<'a> {
    old: &'a [Touching],
    new: Vec<Touching>,
}

impl Found<'_> {
    fn before(&self, key: [u32; 4]) -> Option<&Touching> {
        let at = self.old.binary_search_by_key(&key, |touch| touch.key);
        self.old.get(at.ok()?)
    }

    fn keep(&mut self, key: [u32; 4]) {
        let same = self.before(key).cloned();
        self.new.extend(same);
    }

    fn add(&mut self, mut touch: Touching, spots: Vec<Spot>, middle: Vec3) {
        if !spots.is_empty() {
            touch.meet(spots, middle, self.before(touch.key));
            self.new.push(touch);
        }
    }
}

fn rolling(mut spots: Vec<Spot>, one: &Placed, other: Option<&Placed>) -> Vec<Spot> {
    for spot in &mut spots {
        let [own, off] = spot.ends();
        let round = other.map_or(Vec3::ZERO, |other| other.round(off, -spot.normal));
        spot.rolls = [one.round(own, spot.normal), round];
    }
    spots
}

impl World {
    pub(crate) fn seen(&self, dt: f32) -> Vec<Seen> {
        let see = |(slot, piece): (usize, &Option<Piece>)| {
            let piece = piece.as_ref()?;
            let turn = piece.spin * dt;
            let solid = |shape: Placed| {
                let swing = if turn == Vec3::ZERO {
                    0.0
                } else {
                    shape.swing(piece.at, turn)
                };
                Solid { shape, swing }
            };
            let solids: Vec<Solid> = piece.solids().into_iter().map(solid).collect();
            let awake = piece.stirs();
            let margin = NEAR + (piece.velocity.length() + piece.spin.length() * piece.reach) * dt;
            let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
            let [low, high] = solids.iter().fold(start, |[low, high], solid| {
                let [from, to] = solid.shape.bounds();
                [low.min(from), high.max(to)]
            });
            Some(Seen {
                slot,
                solids,
                low: low - margin,
                high: high + margin,
                margin,
                awake,
                free: piece.kind == Kind::Free,
                by: piece.velocity * dt,
                lightness: if awake { piece.lightness() } else { 0.0 },
            })
        };
        let mut seen: Vec<Seen> = self.pieces.iter().enumerate().filter_map(see).collect();
        seen.sort_by(|a, b| a.low.x.total_cmp(&b.low.x).then(a.slot.cmp(&b.slot)));
        seen
    }

    pub(crate) fn rouse(&mut self, seen: &[Seen], pairs: &[(usize, usize)], dt: f32) {
        for (one, other) in pairs {
            let (Some(one), Some(other)) = (seen.get(*one), seen.get(*other)) else {
                continue;
            };
            let sleeper = match (one.awake, other.awake) {
                (true, false) => other.slot,
                (false, true) => one.slot,
                _ => continue,
            };
            let piece = self.at(sleeper);
            let Some(group) = piece.and_then(|piece| piece.asleep) else {
                continue;
            };
            let speed = |slot: usize, at: Vec3| {
                let piece = self.at(slot);
                piece.map_or(Vec3::ZERO, |piece| piece.velocity_at(at))
            };
            let arrives = |spot: &Spot| {
                let [own, off] = spot.ends();
                let apart = speed(other.slot, off) - speed(one.slot, own);
                spot.gap + (apart.dot(spot.normal) * dt).min(0.0) < NEAR
            };
            let close = one.solids.iter().any(|a| {
                let margin = one.margin + other.margin;
                let touches = |b: &Solid| {
                    let way = one.way(a, other, b);
                    let spots = on_way(&a.shape, &b.shape, margin, [one.by, other.by], way);
                    spots.iter().any(arrives)
                };
                other.solids.iter().any(touches)
            });
            if close {
                sleep::wake(&mut self.pieces, group);
            }
        }
    }

    pub(crate) fn touch(
        &mut self,
        seen: &[Seen],
        pairs: &[(usize, usize)],
        (height, dt): (Height, f32),
    ) {
        let old = std::mem::take(&mut self.touching);
        let mut found = Found {
            old: &old,
            new: Vec::new(),
        };
        let mut paths: BTreeMap<usize, (Mover, Vec<Near>, Vec<Spot>)> = BTreeMap::new();
        for (one, other) in pairs {
            let (Some(one), Some(other)) = (seen.get(*one), seen.get(*other)) else {
                continue;
            };
            let (one, other) = if one.slot < other.slot {
                (one, other)
            } else {
                (other, one)
            };
            self.beside(one, other, &mut paths, &mut found);
        }
        for one in seen.iter().filter(|one| one.free) {
            let on = self.above(one, (height, dt), &mut found);
            if let Some((_, _, ground)) = paths.get_mut(&one.slot) {
                *ground = on;
            }
        }
        for (mover, near, ground) in paths.into_values() {
            for near in follow(near, &ground, mover) {
                let [one, other] = near.shapes;
                let spots = rolling(near.spots, one, Some(other));
                self.found(near.pair, near.parts, spots, &mut found);
            }
        }
        let mut new = found.new;
        new.sort_by_key(|touch| touch.key);
        for touch in &mut new {
            touch.between([index(touch.key[0]), index(touch.key[2])]);
        }
        self.touching = new;
    }

    fn mover(&self, seen: &Seen) -> Mover {
        let piece = self.at(seen.slot);
        Mover {
            at: piece.map_or(Vec3::ZERO, |piece| piece.at),
            by: seen.by,
            lightness: seen.lightness,
            ease: piece.map_or(Mat3::ZERO, Piece::eased),
        }
    }

    fn found(&self, pair: [usize; 2], parts: [usize; 2], spots: Vec<Spot>, found: &mut Found) {
        let middle = self.at(pair[0]).map_or(Vec3::ZERO, |piece| piece.at);
        let touch = self.fresh(key(pair, parts), pair, parts);
        found.add(touch, spots, middle);
    }

    fn beside<'a>(
        &self,
        one: &'a Seen,
        other: &'a Seen,
        paths: &mut BTreeMap<usize, (Mover, Vec<Near<'a>>, Vec<Spot>)>,
        found: &mut Found,
    ) {
        let pair = [one.slot, other.slot];
        let lively = pair
            .into_iter()
            .any(|slot| self.at(slot).is_some_and(Piece::stirs));
        let second = other.fast() && (!one.fast() || other.by.length() > one.by.length());
        let (mover, struck) = if second { (other, one) } else { (one, other) };
        let light = [mover, struck].map(|seen| if seen.free { seen.lightness } else { 0.0 });
        let margin = one.margin + other.margin;
        let by = [one.by, other.by];
        for (i, first) in one.solids.iter().enumerate() {
            for (j, last) in other.solids.iter().enumerate() {
                let parts = [i, j];
                if !lively {
                    found.keep(key(pair, parts));
                    continue;
                }
                let way = one.way(first, other, last);
                if !mover.fast() {
                    let spots = on_way(&first.shape, &last.shape, margin, by, way);
                    let spots = rolling(spots, &first.shape, Some(&last.shape));
                    self.found(pair, parts, spots, found);
                    continue;
                }
                let spots = start(&first.shape, &last.shape, margin, &way);
                if spots.is_empty() {
                    continue;
                }
                let near = Near {
                    pair,
                    parts,
                    shapes: [&first.shape, &last.shape],
                    by,
                    way,
                    second,
                    gives: light[0] / (light[0] + light[1]),
                    spots,
                };
                let path = paths.entry(mover.slot);
                let path = path.or_insert_with(|| (self.mover(mover), Vec::new(), Vec::new()));
                path.1.push(near);
            }
        }
    }

    fn above(&self, one: &Seen, (height, dt): (Height, f32), found: &mut Found) -> Vec<Spot> {
        let mut all = Vec::new();
        let Some(piece) = self.at(one.slot) else {
            return all;
        };
        for (i, solid) in one.solids.iter().enumerate() {
            let pair = [one.slot, usize::MAX];
            if piece.asleep() {
                found.keep(key(pair, [i, 0]));
                continue;
            }
            let over = Over {
                height,
                margin: one.margin,
                moves: &|at| piece.velocity_at(at) * dt,
            };
            let spots = on_ground(&solid.shape, &over);
            all.extend_from_slice(&spots);
            self.found(pair, [i, 0], rolling(spots, &solid.shape, None), found);
        }
        all
    }
}

fn key([one, other]: [usize; 2], [i, j]: [usize; 2]) -> [u32; 4] {
    [number(one), number(i), number(other), number(j)]
}

pub fn near(seen: &[Seen], joined: &BTreeSet<[usize; 2]>) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for (i, one) in seen.iter().enumerate() {
        for (j, other) in seen.iter().enumerate().skip(i + 1) {
            if other.low.x > one.high.x {
                break;
            }
            let apart = other.low.y > one.high.y
                || one.low.y > other.high.y
                || other.low.z > one.high.z
                || one.low.z > other.high.z;
            let pair = [one.slot.min(other.slot), one.slot.max(other.slot)];
            if !apart && (one.free || other.free) && !joined.contains(&pair) {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

use super::near::cell;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FINE: f32 = 0.6;
const REACH: f32 = 1.8;
const ROUND: f32 = 0.7;
const SIDE: usize = 8;
const LONG: f32 = 8.0;
const COUNT: usize = SIDE * SIDE * SIDE;

/// The outside of water as triangles: where each corner is, the way out there, and the three corners of each triangle, which go round against the clock as seen from outside.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub places: Vec<Vec3>,
    pub outs: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    all: f32,
    at: Vec3,
}

struct Block {
    low: Vec3,
    each: Vec<Sum>,
}

#[derive(Default)]
struct Grid(BTreeMap<u64, Block>);

fn numbers(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let mut own = from.ceil();
    std::iter::from_fn(move || {
        let now = own;
        own += 1.0;
        (now <= to).then_some(now)
    })
}

fn spot(off: Vec3) -> usize {
    let each = off.to_array().map(|own| {
        let mut bits = 0;
        let mut own = own;
        for (bit, by) in [(4, 4.0), (2, 2.0), (1, 1.0)] {
            if own >= by {
                own -= by;
                bits |= bit;
            }
        }
        bits
    });
    (each[0] * SIDE + each[1]) * SIDE + each[2]
}

impl Grid {
    fn add(&mut self, at: Vec3) {
        let [low, high] = [at - REACH, at + REACH].map(|end| end / FINE);
        let first = (low.ceil() / LONG).floor();
        let last = (high.floor() / LONG).floor();
        for x in numbers(first.x, last.x) {
            for y in numbers(first.y, last.y) {
                for z in numbers(first.z, last.z) {
                    let from = Vec3::new(x, y, z) * LONG;
                    let block = self.0.entry(cell(from, LONG)).or_insert_with(|| Block {
                        low: from,
                        each: vec![Sum::default(); COUNT],
                    });
                    let end = high.min(from + (LONG - 1.0));
                    block.add(at, [low.max(from), end]);
                }
            }
        }
    }

    fn at(&self, corner: Vec3) -> f32 {
        let block = self.0.get(&cell(corner, LONG));
        block.map_or(FINE, |own| own.far(corner))
    }
}

impl Block {
    fn add(&mut self, at: Vec3, [low, high]: [Vec3; 2]) {
        for x in numbers(low.x, high.x) {
            for y in numbers(low.y, high.y) {
                for z in numbers(low.z, high.z) {
                    let corner = Vec3::new(x, y, z);
                    let far = (corner * FINE - at).length_squared() / (REACH * REACH);
                    if far >= 1.0 {
                        continue;
                    }
                    let share = (1.0 - far) * (1.0 - far) * (1.0 - far);
                    if let Some(sum) = self.each.get_mut(spot(corner - self.low)) {
                        sum.all += share;
                        sum.at += (at - corner * FINE) * share;
                    }
                }
            }
        }
    }

    fn far(&self, corner: Vec3) -> f32 {
        let sum = self.each.get(spot(corner - self.low));
        let sum = sum.filter(|own| own.all > 1e-6);
        sum.map_or(FINE, |own| (own.at / own.all).length() - ROUND)
    }
}

const CUBE: [Vec3; 8] = [
    Vec3::ZERO,
    Vec3::Z,
    Vec3::Y,
    Vec3::new(0.0, 1.0, 1.0),
    Vec3::X,
    Vec3::new(1.0, 0.0, 1.0),
    Vec3::new(1.0, 1.0, 0.0),
    Vec3::ONE,
];
const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [2, 3],
    [4, 5],
    [6, 7],
    [0, 2],
    [1, 3],
    [4, 6],
    [5, 7],
    [0, 4],
    [1, 5],
    [2, 6],
    [3, 7],
];

fn crossed(grid: &Grid, corner: Vec3) -> Option<Vec3> {
    let far = CUBE.map(|off| grid.at(corner + off));
    let (mut sum, mut count) = (Vec3::ZERO, 0.0);
    for [one, other] in EDGES {
        let (Some(a), Some(b)) = (far.get(one), far.get(other)) else {
            continue;
        };
        if (*a < 0.0) != (*b < 0.0) {
            let (from, to) = (CUBE.get(one)?, CUBE.get(other)?);
            sum += from.lerp(*to, a / (a - b));
            count += 1.0;
        }
    }
    (count > 0.0).then(|| corner + sum / count)
}

/// The outside of water whose grains are at `places`, told from `from`.
pub fn skin(places: &[Vec3], grain: f32, from: Vec3) -> Skin {
    let mut grid = Grid::default();
    for at in places {
        grid.add(*at / grain);
    }
    let mut skin = Skin::default();
    let mut found: BTreeMap<u64, u32> = BTreeMap::new();
    let mut sides = Vec::new();
    for block in grid.0.values() {
        for x in numbers(0.0, LONG - 1.0) {
            for y in numbers(0.0, LONG - 1.0) {
                for z in numbers(0.0, LONG - 1.0) {
                    let corner = block.low + Vec3::new(x, y, z);
                    if let Some(at) = crossed(&grid, corner) {
                        let number = u32::try_from(skin.places.len()).unwrap_or(u32::MAX);
                        found.insert(cell(corner, 1.0), number);
                        skin.places.push(at * (FINE * grain));
                    }
                    let own = grid.at(corner) < 0.0;
                    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
                        if own != (grid.at(corner + way) < 0.0) {
                            sides.push((corner, way, own));
                        }
                    }
                }
            }
        }
    }
    for (corner, way, own) in sides {
        let next = Vec3::new(way.z, way.x, way.y);
        let last = way.cross(next);
        let round = [Vec3::ZERO, next, next + last, last];
        let round = round.map(|off| found.get(&cell(corner - off, 1.0)).copied());
        let [Some(one), Some(two), Some(three), Some(four)] = round else {
            continue;
        };
        let halves = if own {
            [[one, two, three], [one, three, four]]
        } else {
            [[one, three, two], [one, four, three]]
        };
        skin.faces.extend(halves);
    }
    skin.finish(from);
    skin
}

impl Skin {
    /// The cubic metres within it.
    #[must_use]
    pub fn volume(&self) -> f32 {
        let from = self.places.first().copied().unwrap_or(Vec3::ZERO);
        let at = |own: u32| {
            let own = usize::try_from(own).ok();
            let own = own.and_then(|own| self.places.get(own)).copied();
            own.unwrap_or(from) - from
        };
        let each = self.faces.iter().map(|face| {
            let [one, two, three] = face.map(at);
            one.dot(two.cross(three)) / 6.0
        });
        each.sum()
    }

    fn finish(&mut self, from: Vec3) {
        self.outs = vec![Vec3::ZERO; self.places.len()];
        for face in &self.faces {
            let ends = face.map(|at| {
                let at = usize::try_from(at).ok();
                at.and_then(|at| self.places.get(at)).copied()
            });
            let [Some(a), Some(b), Some(c)] = ends else {
                continue;
            };
            let out = (b - a).cross(c - a);
            for at in face {
                let own = usize::try_from(*at).ok();
                if let Some(own) = own.and_then(|at| self.outs.get_mut(at)) {
                    *own += out;
                }
            }
        }
        for out in &mut self.outs {
            *out = out.normalize_or(Vec3::Y);
        }
        for at in &mut self.places {
            *at += from;
        }
    }
}

use super::Mote;
use crate::drops::Path;
use glam::{DVec3, Vec3};
use std::collections::BTreeMap;

const WHOLE: f32 = 12_582_912.0;
const BITS: u32 = 0x1f_ffff;
const FAR: f32 = 1_048_570.0;
const X: u64 = 1 << 42;
const Y: u64 = 1 << 21;
const BESIDE: [u64; 4] = [Y, X - Y, X, X + Y];
const TAKES: f32 = 0.9;
const LOOKS: f32 = 0.5;
const MOST: f32 = 4000.0;
const HALVES: u8 = 8;

/// The number of the cube of `size` that a place is in.
pub fn cell(at: Vec3, size: f32) -> u64 {
    let own = (at / size)
        .floor()
        .clamp(Vec3::splat(-FAR), Vec3::splat(FAR));
    let own = own
        .to_array()
        .map(|own| u64::from((own + WHOLE).to_bits() & BITS ^ 0x10_0000));
    own[0] * X + own[1] * Y + own[2]
}

/// Puts those that are near each other next to each other.
pub fn sort(motes: &mut Vec<Mote>, size: f32) {
    let each = motes.iter().map(|mote| (cell(mote.at, size), *mote));
    let mut each: Vec<(u64, Mote)> = each.collect();
    if !each.is_sorted_by_key(|own| own.0) {
        each.sort_by_key(|own| own.0);
        motes.clear();
        motes.extend(each.into_iter().map(|own| own.1));
    }
}

/// All pairs of places near each other, each once: those beside one place come after each other.
#[derive(Default)]
pub struct Pairs {
    each: Vec<(usize, usize)>,
    others: Vec<usize>,
}

impl Pairs {
    /// Each place with those beside it, where no pair is handed over twice.
    pub fn each(&self) -> impl Iterator<Item = (usize, &[usize])> {
        let mut rest = self.others.as_slice();
        self.each.iter().map(move |(own, count)| {
            let (beside, others) = rest.split_at_checked(*count).unwrap_or_default();
            rest = others;
            (*own, beside)
        })
    }

    pub const fn count(&self) -> usize {
        self.others.len()
    }

    /// All those no further apart than `size` that `keeps` keeps. They come almost in the order that `sort` left them in.
    pub fn new(places: &[Vec3], size: f32, keeps: impl Fn([usize; 2]) -> bool) -> Self {
        let cells = places.iter().enumerate();
        let mut cells: Vec<(u64, usize)> = cells.map(|(i, at)| (cell(*at, size), i)).collect();
        cells.sort_unstable();
        let sorted: Vec<Vec3> = cells
            .iter()
            .map(|(_, i)| places.get(*i).copied().unwrap_or_default())
            .collect();
        let mut starts = [0; 4];
        let mut pairs = Self {
            each: Vec::with_capacity(places.len()),
            others: Vec::with_capacity(places.len() * 20),
        };
        let square = size * size;
        for (own, ((key, i), at)) in cells.iter().zip(&sorted).enumerate() {
            let first = pairs.others.len();
            let mut look = |from: usize, last: u64| {
                let rest = cells.get(from..).unwrap_or_default().iter();
                let rest = rest.zip(sorted.get(from..).unwrap_or_default());
                for ((_, j), other) in rest.take_while(|((cell, _), _)| *cell <= last) {
                    if at.distance_squared(*other) < square && keeps([*i, *j]) {
                        pairs.others.push(*j);
                    }
                }
            };
            look(own + 1, key + 1);
            for (start, by) in starts.iter_mut().zip(BESIDE) {
                let first = key + by - 1;
                while cells.get(*start).is_some_and(|own| own.0 < first) {
                    *start += 1;
                }
                look(*start, key + by + 1);
            }
            pairs.each.push((*i, pairs.others.len() - first));
        }
        pairs
    }
}

/// A grain as a drop comes to it: where it is, how fast it goes, and the way out of the water there, which is long only at the outside.
#[derive(Clone, Copy, Debug)]
pub struct Bit {
    pub at: Vec3,
    pub velocity: Vec3,
    pub way: Vec3,
}

/// The water as it is at the end of its step, for the drops that come to it.
#[derive(Debug)]
pub struct Pool {
    /// Which water of its world it is, so that a drop goes into the one it came to.
    pub name: u32,
    from: DVec3,
    grain: f32,
    room: f32,
    ends: [Vec3; 2],
    count: f32,
    cells: BTreeMap<u64, Vec<Bit>>,
}

type Open<'a> = &'a dyn Fn(f32, [DVec3; 2]) -> bool;

impl Pool {
    /// Grains from a place, how wide one is, and how many cubic metres more there may be.
    pub fn new(from: DVec3, [grain, room]: [f32; 2], each: impl Iterator<Item = Bit>) -> Self {
        let mut pool = Self {
            name: 0,
            from,
            grain,
            room,
            ends: [Vec3::INFINITY, Vec3::NEG_INFINITY],
            count: 0.0,
            cells: BTreeMap::new(),
        };
        for own in each {
            let [low, high] = pool.ends;
            pool.ends = [low.min(own.at), high.max(own.at)];
            pool.count += 1.0;
            pool.cells.entry(cell(own.at, grain)).or_default().push(own);
        }
        pool
    }

    fn beside(&self, at: DVec3, radius: f32, takes: &mut dyn FnMut(&Bit) -> bool) {
        let at = (at - self.from).as_vec3();
        let reach = self.grain * TAKES + radius;
        let far = at - at.clamp(self.ends[0], self.ends[1]);
        if self.count <= 0.0 || far.length_squared() >= reach * reach {
            return;
        }
        let mut near = |own: &Bit| own.at.distance_squared(at) < reach * reach && takes(own);
        let round = (reach / self.grain).ceil();
        let wide = 2.0 * round + 1.0;
        if wide * wide * wide > self.count {
            let _ = self.cells.values().flatten().any(near);
            return;
        }
        let mut by = Vec3::splat(-round);
        while by.x <= round {
            let own = self.cells.get(&cell(at + by * self.grain, self.grain));
            if own.is_some_and(|own| own.iter().any(&mut near)) {
                return;
            }
            by.z += 1.0;
            if by.z > round {
                (by.y, by.z) = (by.y + 1.0, -round);
            }
            if by.y > round {
                (by.x, by.y) = (by.x + 1.0, -round);
            }
        }
    }

    /// Whether a drop is in it, with nothing between the two: `open` tells that of two places after a share of its way.
    pub fn holds(&self, at: DVec3, radius: f32, share: f32, open: Open) -> bool {
        let mut holds = false;
        self.beside(at, radius, &mut |own| {
            holds = open(share, [at, self.from + own.at.as_dvec3()]);
            holds
        });
        holds
    }

    pub fn fits(&self, cubic: f32) -> bool {
        cubic <= self.room
    }

    /// After which share of its way a drop comes into it, no later than after `until`, if there is room for it.
    pub fn meets(
        &self,
        path: &Path,
        (radius, cubic): (f32, f32),
        until: f32,
        open: Open,
    ) -> Option<f32> {
        let reach = DVec3::splat(f64::from(self.grain * TAKES + radius));
        let [low, high] = path.bounds();
        let [least, most] = self.ends.map(|end| self.from + end.as_dvec3());
        let aside = low.cmpgt(most + reach).any() || high.cmplt(least - reach).any();
        if self.count <= 0.0 || !self.fits(cubic) || aside {
            return None;
        }
        let long = (path.first.length() + path.bend.length()) * until;
        let looks = (long / (self.grain * LOOKS)).ceil().clamp(1.0, MOST);
        let holds = |share: f32| self.holds(path.at(share), radius, share, open);
        let (mut look, mut before) = (0.0, 0.0);
        while look <= looks {
            let mut share = until * (look / looks);
            if holds(share) {
                for _ in 0..HALVES {
                    let middle = before + (share - before) * 0.5;
                    if holds(middle) {
                        share = middle;
                    } else {
                        before = middle;
                    }
                }
                return Some(share);
            }
            before = share;
            look += 1.0;
        }
        None
    }

    /// The way out of it where a drop is in it, and how fast the nearest of it goes there: none if it is not.
    pub fn face(&self, at: DVec3, radius: f32) -> Option<[Vec3; 2]> {
        let own = (at - self.from).as_vec3();
        let mut way = Vec3::ZERO;
        let mut near: Option<(f32, Vec3)> = None;
        self.beside(at, radius + self.grain, &mut |bit| {
            way += bit.way;
            let far = bit.at.distance_squared(own);
            if near.is_none_or(|near| far < near.0) {
                near = Some((far, bit.velocity));
            }
            false
        });
        near.map(|(_, velocity)| [way, velocity])
    }
}

use crate::water::cell as key;
use crate::world::{index, number};
use glam::{Mat3, Vec3, Vec4};
use std::collections::BTreeMap;

const COUNT: usize = 27;
/// Which corners a place has round it, by their numbers.
pub type Corners = [u32; COUNT];
const SIDES: [f32; 3] = [0.0, 1.0, 2.0];

/// How a place shares what it has among the 27 corners round it: how much each side counts for, and how far off it is, in metres.
#[derive(Clone, Copy, Debug)]
pub struct Shares {
    pub counts: [Vec3; 3],
    pub off: [Vec3; 3],
    pub key: u64,
    low: Vec3,
}

impl Shares {
    pub fn new(at: Vec3, wide: f32) -> Self {
        let own = at / wide;
        let low = (own - 0.5).floor();
        let far = own - low;
        let [one, two, three] = [1.5 - far, far - 1.0, far - 0.5];
        Self {
            counts: [one * one * 0.5, 0.75 - two * two, three * three * 0.5],
            off: SIDES.map(|side| (side - far) * wide),
            key: key(low, 1.0),
            low,
        }
    }
}

/// The corners of a grid that matter is near: what comes to each, as how much it is times how fast it goes, and how much it is.
#[derive(Default)]
pub struct Grid {
    found: BTreeMap<u64, u32>,
    cells: BTreeMap<u64, usize>,
    corners: Vec<Corners>,
    each: Vec<Vec4>,
    count: usize,
}

impl Grid {
    /// The number of the cell that a place is in, among those there are.
    pub fn cell(&mut self, shares: &Shares) -> usize {
        if let Some(own) = self.cells.get(&shares.key) {
            return *own;
        }
        self.each.truncate(self.count);
        let mut corners = [0; COUNT];
        let mut own = corners.iter_mut();
        for x in SIDES {
            for y in SIDES {
                for z in SIDES {
                    let key = key(shares.low + Vec3::new(x, y, z), 1.0);
                    let next = number(self.each.len());
                    let number = *self.found.entry(key).or_insert(next);
                    if number == next {
                        self.each.push(Vec4::ZERO);
                    }
                    if let Some(own) = own.next() {
                        *own = number;
                    }
                }
            }
        }
        self.count = self.each.len();
        self.corners.push(corners);
        self.cells.insert(shares.key, self.corners.len() - 1);
        self.corners.len() - 1
    }

    pub fn corners(&self, cell: usize) -> Corners {
        self.corners.get(cell).copied().unwrap_or([u32::MAX; COUNT])
    }

    pub fn clear(&mut self) {
        self.each.truncate(self.count);
        self.each.fill(Vec4::ZERO);
    }

    /// Another corner for the matter behind a wall, until the next step.
    pub fn more(&mut self) -> u32 {
        self.each.push(Vec4::ZERO);
        number(self.each.len() - 1)
    }

    /// What there is at one corner.
    pub fn one(&mut self, corner: u32) -> Option<&mut Vec4> {
        self.each.get_mut(index(corner))
    }

    /// Adds a place that weighs `mass` and goes by `push` over that, and by `turns` for each metre from there, to the corners it has round it.
    pub fn add(
        &mut self,
        corners: &Corners,
        shares: &Shares,
        (push, mass, turns): (Vec3, f32, Mat3),
    ) {
        let turns = [turns.x_axis, turns.y_axis, turns.z_axis];
        let from = push.extend(mass);
        let along = |at: fn(&Vec3) -> f32, turn: Vec3| {
            let turn = turn.extend(0.0);
            [0, 1, 2].map(|own: usize| {
                let count = shares.counts.get(own).map_or(0.0, at);
                let off = shares.off.get(own).map_or(0.0, at);
                (count, turn * off)
            })
        };
        let [x, y, z] = turns;
        let [x, y, z] = [
            along(|own| own.x, x),
            along(|own| own.y, y),
            along(|own| own.z, z),
        ];
        let (rows, _) = corners.as_chunks::<3>();
        let mut rows = rows.iter();
        for (one, a) in x {
            let first = from + a;
            for (two, b) in y {
                let second = first + b;
                let share = one * two;
                let Some(row) = rows.next() else {
                    return;
                };
                for ((three, c), corner) in z.iter().zip(row) {
                    if let Some(own) = self.each.get_mut(index(*corner)) {
                        *own += (second + *c) * (share * three);
                    }
                }
            }
        }
    }

    /// Makes of what came to each corner how fast it goes, with `more` for all.
    pub fn even(&mut self, more: Vec3) {
        for own in &mut self.each {
            if own.w > 0.0 {
                let mass = own.w;
                *own = (own.truncate() / mass + more).extend(mass);
            }
        }
    }

    /// How fast a place goes by the corners it has round it, with that times how far off each is, for each way that is.
    pub fn at(&self, corners: &Corners, shares: &Shares) -> (Vec3, Mat3) {
        let mut goes = Vec4::ZERO;
        let mut turns = [Vec4::ZERO; 3];
        let (rows, _) = corners.as_chunks::<3>();
        let mut rows = rows.iter();
        let sides = || shares.counts.iter().zip(&shares.off);
        for (one, a) in sides() {
            let mut layer = Vec4::ZERO;
            for (two, b) in sides() {
                let mut own = Vec4::ZERO;
                let mut deep = Vec4::ZERO;
                let row = rows.next().unwrap_or(&[u32::MAX; 3]);
                for ((three, c), corner) in sides().zip(row) {
                    let corner = self.each.get(index(*corner)).copied();
                    let part = corner.unwrap_or_default() * three.z;
                    own += part;
                    deep += part * c.z;
                }
                own *= two.y;
                layer += own;
                turns[1] += own * (b.y * one.x);
                turns[2] += deep * (two.y * one.x);
            }
            layer *= one.x;
            goes += layer;
            turns[0] += layer * a.x;
        }
        let [x, y, z] = turns.map(Vec4::truncate);
        (goes.truncate(), Mat3::from_cols(x, y, z))
    }
}

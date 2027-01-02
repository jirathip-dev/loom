use std::cmp::Ordering;

use crate::{
    axis::{Axis, each},
    list::{List, Table},
    number,
    wide::Wide,
};

type Big = Wide<4>;
/// Steps of the grid in a millimetre.
pub const GRID: f64 = 65_536.0;
/// The farthest a corner may lie from the origin on each axis, in steps: 1024 mm.
pub const MOST: i32 = 1 << 26;
const SURE: f64 = 2.384_185_791_015_625e-7;

/// `normal . p + offset = 0` in whole numbers without a common factor; the normal's first number that is not zero is above zero.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub normal: [i64; 3],
    pub offset: i128,
    near_normal: [f64; 3],
    near_offset: f64,
}

/// A plane of a solid's own list, and whether it is looked at from its back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Side {
    pub id: u32,
    pub back: bool,
}

/// The one point three planes share: exactly `place / over`, and nearly `at`.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub planes: [u32; 3],
    place: [Big; 3],
    over: Big,
    pub at: [f64; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Planes {
    all: List<Plane>,
    known: Table<([i64; 3], i128), u32>,
}

impl Side {
    pub const fn turned(self) -> Self {
        Self {
            id: self.id,
            back: !self.back,
        }
    }
}

fn common_factor(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        if let (Ok(mut low), Ok(mut next)) = (u64::try_from(a), u64::try_from(b)) {
            while next != 0 {
                (low, next) = (next, low % next);
            }
            return u128::from(low);
        }
        (a, b) = (b, a % b);
    }
    a
}

pub fn cross(a: [i64; 3], b: [i64; 3]) -> [i128; 3] {
    let [a, b] = [a, b].map(|v| v.map(i128::from));
    each(|axis| {
        let [u, v] = axis.view();
        u.of(&a) * v.of(&b) - v.of(&a) * u.of(&b)
    })
}

pub fn dot(a: [i64; 3], b: [i64; 3]) -> i128 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| i128::from(x) * i128::from(y))
        .sum()
}

impl Plane {
    fn new(normal: [i64; 3], offset: i128) -> Self {
        Self {
            normal,
            offset,
            near_normal: normal.map(number::float),
            near_offset: number::float_long(offset),
        }
    }
}

impl Planes {
    pub fn get(&self, id: u32) -> &Plane {
        &self.all[number::index(id)]
    }

    pub fn iter(&self) -> impl Iterator<Item = &Plane> {
        self.all.iter()
    }

    /// The plane with this normal and offset, as it is looked at from the normal's tip.
    pub fn add(&mut self, normal: [i64; 3], offset: i128) -> Side {
        let factor = normal.iter().fold(0, |factor, part| {
            if factor == 1 {
                1
            } else {
                common_factor(u128::from(part.unsigned_abs()), factor)
            }
        });
        let factor = if factor == 1 {
            1
        } else {
            common_factor(offset.unsigned_abs(), factor).max(1)
        };
        let back = normal
            .iter()
            .find(|part| **part != 0)
            .is_some_and(|part| part.is_negative());
        let by = if back {
            -factor.cast_signed()
        } else {
            factor.cast_signed()
        };
        let plane = Plane::new(
            normal.map(|part| number::narrow(i128::from(part) / by)),
            offset / by,
        );
        Side {
            id: self.keep(&plane),
            back,
        }
    }

    /// The number of a plane that comes from another list.
    pub fn keep(&mut self, plane: &Plane) -> u32 {
        let next = number::count(self.all.len());
        let id = *self
            .known
            .entry((plane.normal, plane.offset))
            .or_insert(next);
        if id == next {
            self.all.all.push(*plane);
        }
        id
    }

    /// 1 in front of a plane, -1 behind it, 0 on it.
    pub fn front(&self, id: u32, corner: &Corner) -> i32 {
        if corner.planes.contains(&id) {
            return 0;
        }
        let plane = self.get(id);
        let [x, y, z] = each(|axis| axis.of(&plane.near_normal) * axis.of(&corner.at));
        let parts = [x, y, z, plane.near_offset];
        if let Some(side) = sure(parts.iter().sum(), doubt_of_sum(parts)) {
            return side;
        }
        let parts = plane
            .normal
            .iter()
            .zip(corner.place)
            .map(|(&part, place)| Big::new(i128::from(part)).times(place));
        parts
            .fold(Big::new(plane.offset).times(corner.over), Big::plus)
            .sign()
    }
}

impl Corner {
    fn new(planes: [u32; 3], place: [Big; 3], over: Big) -> Self {
        let near = over.float();
        Self {
            planes,
            place,
            over,
            at: place.map(|part| part.float() / near),
        }
    }

    pub fn on_grid(planes: [u32; 3], place: [i32; 3]) -> Self {
        Self {
            planes,
            place: place.map(|part| Big::new(i128::from(part))),
            over: Big::new(1),
            at: place.map(f64::from),
        }
    }

    /// The corner where its `place` was changed by `to`, which is given the number that the place is over as well.
    pub fn placed(&self, planes: [u32; 3], to: impl FnOnce([Big; 3], Big) -> [Big; 3]) -> Self {
        Self::new(planes, to(self.place, self.over), self.over)
    }

    /// Which of two corners is farther along an axis.
    pub fn along(&self, other: &Self, axis: Axis) -> Ordering {
        let apart = axis.of(&self.at) - axis.of(&other.at);
        if let Some(side) = sure(apart, SURE) {
            return side.cmp(&0);
        }
        let over = |a: &Self, b: &Self| axis.of(&a.place).widen::<6>().times(b.over.widen());
        over(self, other).minus(over(other, self)).sign().cmp(&0)
    }

    pub fn same(&self, other: &Self) -> bool {
        each(|axis| self.along(other, axis)) == [Ordering::Equal; 3]
    }
}

fn sure(value: f64, doubt: f64) -> Option<i32> {
    (value.abs() > doubt).then(|| if value.is_sign_positive() { 1 } else { -1 })
}

fn doubt_of_sum(parts: [f64; 4]) -> f64 {
    parts.map(f64::abs).iter().sum::<f64>() * 3.552_713_678_800_501e-15
}

#[cfg(test)]
mod tests;

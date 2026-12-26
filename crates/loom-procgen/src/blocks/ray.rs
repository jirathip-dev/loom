use std::cmp::Ordering;

use glam::{IVec3, Vec3};

const ROUNDING: f64 = 2e-15;

#[derive(Clone, Copy)]
struct Axis {
    from: f64,
    ahead: f64,
    width: f64,
    block: i32,
}

impl Axis {
    fn wall(self) -> f64 {
        f64::from(self.block) + if self.ahead > 0.0 { 1.0 } else { 0.0 }
    }

    fn leaves(self) -> f64 {
        let (wall, rest) = whole_product(self.wall(), self.width);
        ((wall - self.from) + rest) / self.ahead
    }

    fn against(self, other: Self) -> Ordering {
        let (ours, theirs) = (
            other.ahead.abs() * self.ahead.signum(),
            self.ahead.abs() * other.ahead.signum(),
        );
        let (a, a_rest) = whole_product(self.wall(), self.width * ours);
        let (b, b_rest) = whole_product(-other.wall(), other.width * theirs);
        let starts = [-self.from * ours, other.from * theirs];
        sign_of_sum(&mut [a, a_rest, b, b_rest, starts[0], starts[1]])
    }

    fn leaves_within(self, reach: f64, ahead: [f64; 3]) -> bool {
        let (wall, rest) = whole_product(self.wall(), self.width);
        let off = [wall, rest, -self.from];
        let gone = products(&products(&off, &off), &ahead.map(|v| v * v));
        let most = products(&[-reach * reach], &[self.ahead * self.ahead]);
        !sign_of_sum(&mut [gone, most].concat()).is_gt()
    }

    fn holds(self, at: f32, face: i32) -> bool {
        let at = f64::from(at);
        let end = past(at, f64::from(self.block) + 1.0, self.width);
        !past(at, f64::from(self.block), self.width).is_lt()
            && (end.is_lt() || (face > 0 && end.is_eq()))
    }

    fn when_leaving(self, other: Self) -> f64 {
        let (wall, rest) = whole_product(other.wall(), other.width);
        let gone = products(&[wall, rest, -other.from], &[self.ahead]);
        let start = products(&[self.from], &[other.ahead]);
        sum(&mut [gone, start].concat()) / other.ahead
    }

    fn at(self, crossed: Option<Self>, face: i32) -> f32 {
        let block = f64::from(self.block);
        let at = match (face.signum(), crossed) {
            (-1, _) => block * self.width,
            (1, _) => (block + 1.0) * self.width,
            (_, Some(crossed)) => self.when_leaving(crossed),
            (_, None) => self.from,
        };
        self.nearest(at, face)
    }

    fn nearest(self, at: f64, face: i32) -> f32 {
        let near = single(at);
        [near, near.next_up(), near.next_down()]
            .into_iter()
            .find(|&at| self.holds(at, face))
            .unwrap_or(near)
    }

    fn cross(&mut self) -> Option<i32> {
        let on = if self.ahead > 0.0 { 1 } else { -1 };
        self.block = self.block.checked_add(on)?;
        Some(-on)
    }
}

/// A walk from block to block along a line, in metres.
pub struct Ray {
    axes: [Axis; 3],
    length: f64,
    reach: f64,
    crossed: Option<Axis>,
    back: IVec3,
}

impl Ray {
    pub fn new(from: Vec3, towards: Vec3, reach: f32, width: f32) -> Option<Self> {
        let [x, y, z] = towards.to_array().map(f64::from);
        let length = (x * x + y * y + z * z).sqrt();
        if !(length > 0.0 && length.is_finite() && reach >= 0.0 && reach.is_finite()) {
            return None;
        }
        let axis = |from: f32, ahead: f64| {
            let block = holder(from, width);
            let axis = Axis {
                from: f64::from(from),
                ahead,
                width: f64::from(width),
                block,
            };
            (from.is_finite() && axis.holds(from, 0)).then_some(axis)
        };
        Some(Self {
            axes: [axis(from.x, x)?, axis(from.y, y)?, axis(from.z, z)?],
            length,
            reach: f64::from(reach),
            crossed: None,
            back: IVec3::ZERO,
        })
    }

    pub fn block(&self) -> IVec3 {
        IVec3::from(self.axes.map(|axis| axis.block))
    }

    /// Where the line enters the block.
    pub fn at(&self) -> Vec3 {
        let [x, y, z] = self.axes;
        Vec3::new(
            x.at(self.crossed, self.back.x),
            y.at(self.crossed, self.back.y),
            z.at(self.crossed, self.back.z),
        )
    }

    /// Crosses into the next block, or stops at the line's end.
    pub fn step(&mut self) -> Option<()> {
        let moves = self.axes.into_iter().filter(|axis| axis.ahead != 0.0);
        let first = moves.reduce(|a, b| if b.against(a).is_lt() { b } else { a })?;
        if !self.reaches(first, first.leaves() * self.length) {
            return None;
        }
        let mut back = [0; 3];
        for (axis, back) in self.axes.iter_mut().zip(&mut back) {
            if axis.ahead != 0.0 && axis.against(first).is_eq() {
                *back = axis.cross()?;
            }
        }
        self.back = IVec3::from(back);
        self.crossed = Some(first);
        Some(())
    }

    fn reaches(&self, axis: Axis, far: f64) -> bool {
        let [least, most] = [1.0 - ROUNDING, 1.0 + ROUNDING].map(|part| self.reach * part);
        if (least..=most).contains(&far) {
            axis.leaves_within(self.reach, self.axes.map(|axis| axis.ahead))
        } else {
            far.total_cmp(&self.reach).is_lt()
        }
    }

    /// The way the face just crossed looks. Through an edge or a corner it is the first of x, y and z whose face is open, or the first crossed when none is.
    pub fn face(&self, solid: impl Fn(IVec3) -> bool) -> IVec3 {
        let mut ways = [IVec3::X, IVec3::Y, IVec3::Z]
            .into_iter()
            .map(|axis| axis * self.back)
            .filter(|&way| way != IVec3::ZERO);
        let first = ways.clone().next().unwrap_or(IVec3::ZERO);
        if first == self.back {
            return first;
        }
        ways.find(|&way| !solid(self.block() + way))
            .unwrap_or(first)
    }
}

/// The middle of a block on one axis, or the nearest place to it an `f32` can hold, in the block where one is.
pub fn middle(block: i32, width: f32) -> f32 {
    let width = f64::from(width);
    let from = (f64::from(block) + 0.5) * width;
    let axis = Axis {
        from,
        ahead: 0.0,
        width,
        block,
    };
    axis.nearest(from, 0)
}

/// The block that holds a place on one axis, or the nearest one an `i32` can number.
pub fn holder(at: f32, width: f32) -> i32 {
    let (at, width) = (f64::from(at), f64::from(width));
    let block = whole(at / width);
    if past(at, f64::from(block), width).is_lt() {
        block.saturating_sub(1)
    } else {
        block
    }
}

fn past(at: f64, wall: f64, width: f64) -> Ordering {
    let (wall, rest) = whole_product(wall, width);
    sign_of_sum(&mut [at, -wall, -rest])
}

fn whole_product(a: f64, b: f64) -> (f64, f64) {
    let whole = a * b;
    (whole, a.mul_add(b, -whole))
}

fn products(a: &[f64], b: &[f64]) -> Vec<f64> {
    let pairs = a.iter().flat_map(|&a| b.iter().map(move |&b| (a, b)));
    pairs
        .flat_map(|(a, b)| <[f64; 2]>::from(whole_product(a, b)))
        .collect()
}

fn expand(terms: &mut [f64]) {
    for count in 0..terms.len() {
        let (parts, rest) = terms.split_at_mut(count);
        let Some(term) = rest.first_mut() else {
            continue;
        };
        let mut sum = *term;
        for part in parts {
            let (a, b) = (sum, *part);
            sum = a + b;
            let of_b = sum - a;
            *part = (a - (sum - of_b)) + (b - of_b);
        }
        *term = sum;
    }
}

fn sum(terms: &mut [f64]) -> f64 {
    expand(terms);
    terms.iter().sum()
}

fn sign_of_sum(terms: &mut [f64]) -> Ordering {
    expand(terms);
    let top = terms.iter().rev().find(|part| **part != 0.0);
    top.map_or(Ordering::Equal, |top| top.total_cmp(&0.0))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the value is whole, so the cast only holds it to i32's range"
)]
fn whole(at: f64) -> i32 {
    at.floor() as i32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a place in the world is single precision, so the cast only rounds"
)]
pub const fn single(v: f64) -> f32 {
    v as f32
}

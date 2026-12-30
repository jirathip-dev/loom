use crate::soft::{nearest, shares};
use glam::Vec3;

const BEHIND: f32 = 1e-5;
const BESIDE: f32 = -1e-4;

/// How the origin sees a triangle: how much each corner counts at the place nearest to it, how far off that is, the way from there to the origin, and how far the origin is before its front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub shares: [f32; 3],
    pub far: f32,
    pub way: Vec3,
    pub before: f32,
}

pub fn blend(all: [Vec3; 3], shares: [f32; 3]) -> Vec3 {
    all[0] * shares[0] + all[1] * shares[1] + all[2] * shares[2]
}

pub fn front([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a).normalize_or_zero()
}

/// How much each corner counts at the place nearest to the origin, and where that is.
pub fn near(corners: [Vec3; 3]) -> ([f32; 3], Vec3) {
    let shares = nearest(corners, Vec3::ZERO);
    (shares, blend(corners, shares))
}

pub fn seen(corners: [Vec3; 3], (shares, to): ([f32; 3], Vec3)) -> Seen {
    let front = front(corners);
    let far = to.length();
    Seen {
        shares,
        far,
        way: if far > 0.0 { -to / far } else { front },
        before: 0.0 - to.dot(front),
    }
}

/// How often a line from the origin goes out through a triangle, less how often in: over all of a closed outside it is none if the origin is not in that. Through an edge that two share it goes once.
pub fn leaves([a, b, c]: [Vec3; 3]) -> i32 {
    let over = |one: Vec3, other: Vec3| one.x * other.y - one.y * other.x;
    let left = |one: Vec3, other: Vec3| {
        let ways = [over(one, other), one.y - other.y, other.x - one.x];
        let way = ways.into_iter().find(|way| *way != 0.0);
        way.is_some_and(f32::is_sign_positive)
    };
    let front = left(b, c);
    if left(c, a) != front || left(a, b) != front {
        return 0;
    }
    let high = a.z * over(b, c) + b.z * over(c, a) + c.z * over(a, b);
    let (high, out) = if front { (high, 1) } else { (-high, -1) };
    if high > 0.0 { out } else { 0 }
}

/// After which share of its way `by` a point at the origin goes in through the front of a triangle.
pub fn entered(corners: [Vec3; 3], by: Vec3) -> Option<f32> {
    let front = front(corners);
    let before = -corners[0].dot(front);
    let into = -by.dot(front);
    if into <= 0.0 || before < -BEHIND || before > into {
        return None;
    }
    let share = before.max(0.0) / into;
    let within = shares(corners, by * share);
    within.iter().all(|own| *own >= BESIDE).then_some(share)
}

use crate::shape::finite_or;
use crate::turn::Turn;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

const ROUNDS: u8 = 24;

type Line = [f64; 3];

/// How easily a piece is turned about each of its own three axes, and how those lie in it: a matrix of `f32` loses the small one of a long thin piece.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ease {
    about: Vec3,
    axes: Quat,
}

impl Ease {
    pub fn turned(&self, turn: Quat) -> Mat3 {
        let about = self.about;
        if about == Vec3::splat(about.x) {
            return Mat3::from_diagonal(about);
        }
        let axes = Mat3::from_quat(turn * self.axes);
        let (x, y, z) = (axes.x_axis, axes.y_axis, axes.z_axis);
        Mat3::from_cols(x * about.x, y * about.y, z * about.z) * axes.transpose()
    }

    /// Twice the energy of a piece turned by `turn` that spins at `spin`.
    pub fn turning(&self, turn: Quat, spin: Vec3) -> f32 {
        let spin = (turn * self.axes).unit().inverse().turns(spin);
        let each = spin.to_array().into_iter().zip(self.about.to_array());
        let each = each.filter(|(_, ease)| *ease > 0.0);
        each.map(|(spin, ease)| spin * spin / ease).sum()
    }
}

/// The sum of what each part of a piece resists being turned with, about the piece's middle.
#[derive(Default)]
pub struct Inertia {
    along: Line,
    across: Line,
    least: f64,
}

fn wide(of: Vec3) -> Line {
    of.to_array().map(f64::from)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "std has no other way from f64 to f32, and rounding is what is wanted"
)]
pub fn rounded(of: f64) -> f32 {
    of as f32
}

fn narrow(of: Line) -> Vec3 {
    Vec3::from(of.map(rounded))
}

fn columns(turn: Quat) -> [Line; 3] {
    let [x, y, z, w] = turn.to_array().map(f64::from);
    let twice = 2.0 / (x * x + y * y + z * z + w * w);
    let level = |a: f64, b: f64| 1.0 - twice * (a * a + b * b);
    let leans = |a: f64, b: f64, by: f64| twice * (a * b + w * by);
    [
        [level(y, z), leans(x, y, z), leans(x, z, -y)],
        [leans(x, y, -z), level(x, z), leans(y, z, x)],
        [leans(x, z, y), leans(y, z, -x), level(x, y)],
    ]
}

fn blend(one: Line, share: f64, other: Line, rest: f64) -> Line {
    let [x, y, z] = one.map(|of| of * share);
    let [more_x, more_y, more_z] = other.map(|of| of * rest);
    [x + more_x, y + more_y, z + more_z]
}

impl Inertia {
    fn square(&mut self, [x, y, z]: Line, times: f64) {
        self.along = blend(self.along, 1.0, [x * x, y * y, z * z], times);
        self.across = blend(self.across, 1.0, [y * z, z * x, x * y], times);
    }

    /// Adds a part of `mass` whose middle is at `at`, turned by `turn`, with `spread` the inertia of each kilogram about its own axes.
    pub fn add(&mut self, mass: f32, spread: Vec3, (at, turn): (Vec3, Quat)) {
        let mass = f64::from(mass);
        for (axis, spread) in columns(turn).into_iter().zip(wide(spread)) {
            self.square(axis, spread * mass);
        }
        let at = wide(at);
        let far = at.iter().map(|at| at * at).sum::<f64>() * mass;
        self.along = self.along.map(|along| along + far);
        self.square(at, -mass);
        self.least += f64::from(spread.min_element()) * mass;
    }

    /// Turns it about one pair of axes after another until nothing is left between them. No axis has less than the parts' own least.
    pub fn ease(self) -> Ease {
        let [mut x, mut y, mut z] = self.along;
        let [mut yz, mut zx, mut xy] = self.across;
        let mut axes = columns(Quat::IDENTITY);
        for _ in 0..ROUNDS {
            let [one, other, third] = axes;
            let off = (y - x) / (2.0 * xy);
            let tan = if xy == 0.0 {
                0.0
            } else {
                off.signum() / (off.abs() + (off * off + 1.0).sqrt())
            };
            let cos = 1.0 / (tan * tan + 1.0).sqrt();
            let sin = tan * cos;
            axes = [
                blend(one, sin, other, cos),
                third,
                blend(one, cos, other, -sin),
            ];
            [x, y, z] = [y + tan * xy, z, x - tan * xy];
            [yz, zx, xy] = [cos * zx - sin * yz, 0.0, sin * zx + cos * yz];
        }
        let about = narrow([x, y, z].map(|own| 1.0 / own.max(self.least)));
        let [x, y, z] = axes.map(narrow);
        Ease {
            about: Vec3::from(about.to_array().map(|ease| finite_or(ease, 0.0))),
            axes: Quat::from_mat3(&Mat3::from_cols(x, y, z)).unit(),
        }
    }
}

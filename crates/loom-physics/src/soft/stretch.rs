use super::{Cell, pick};
use crate::turn::Turn;
use glam::{Mat3, Quat, Vec3};

const BULK: f32 = 5.0;
const STEEP: f32 = 1.5;
const STEEPER: f32 = 1.2;
const TURNS: u8 = 6;
const NEAR: f32 = 1e-13;
const SPAN: f32 = 3.0;
const SQUARINGS: u8 = 6;
const GAIN: f32 = 1e-5;
const FAINT: f32 = 1e-6;

/// How hard a cell of a soft piece holds its form and its volume.
#[derive(Clone, Copy, Debug)]
pub struct Firm {
    shape: f32,
    bulk: f32,
    volume: f32,
    grain: f32,
}

impl Firm {
    pub fn new(firmness: f32, grain: f32) -> Self {
        Self {
            shape: firmness * grain * 0.5,
            bulk: firmness * BULK,
            volume: grain * grain * grain,
            grain,
        }
    }

    /// How fast a squeeze goes through it if it weighs `density`, in metres a second.
    pub fn bears(&self, density: f32) -> f32 {
        (self.bulk / density).sqrt()
    }

    /// The most a corner of a full cell may resist, in newtons a metre: what a step looks ahead with.
    pub fn most(&self) -> f32 {
        self.shape + self.bulk * self.grain * STEEP
    }
}

fn widest(of: Mat3) -> f32 {
    let each = [of.x_axis, of.y_axis, of.z_axis].map(|axis| axis.abs().max_element());
    each.into_iter().fold(0.0, f32::max)
}

fn even(off: Mat3) -> Mat3 {
    (off + off.transpose()) * 0.5
}

fn along(off: Mat3) -> f32 {
    off.x_axis.x + off.y_axis.y + off.z_axis.z
}

fn about(off: Mat3) -> Vec3 {
    let (x, y, z) = (off.x_axis, off.y_axis, off.z_axis);
    Vec3::new(y.z - z.y, z.x - x.z, x.y - y.x)
}

fn held(off: Mat3) -> Mat3 {
    let even = even(off);
    let (x, y, z) = (even.x_axis, even.y_axis, even.z_axis);
    Mat3::from_cols(
        Vec3::new(y.y + z.z, -x.y, -x.z),
        Vec3::new(-y.x, x.x + z.z, -y.z),
        Vec3::new(-z.x, -z.y, x.x + y.y),
    )
}

fn half_turn(off: Mat3) -> Option<Quat> {
    let (even, along) = (even(off), along(off));
    let left = held(off);
    let (x, y) = (left.x_axis, left.y_axis);
    if x.x > 0.0 && x.x * y.y > x.y * y.x && left.determinant() > 0.0 {
        return None;
    }
    let mut most = even + Mat3::from_diagonal(Vec3::splat(SPAN));
    for _ in 0..SQUARINGS {
        most = most * most;
        most *= 1.0 / widest(most).max(f32::MIN_POSITIVE);
    }
    let axes = [most.x_axis, most.y_axis, most.z_axis].into_iter();
    let about = axes.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
    let about = about.try_normalize()?;
    let gain = about.dot(even * about) - along;
    (gain > GAIN).then(|| Quat::from_xyzw(about.x, about.y, about.z, 0.0))
}

fn straight(off: Mat3) -> Option<Quat> {
    let left = held(off);
    let (x, y, z) = (left.x_axis, left.y_axis, left.z_axis);
    let sides = Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y));
    let (by, flat) = (sides * about(off), x.dot(y.cross(z)));
    let far = (by.length_squared() + flat * flat).sqrt();
    (far > FAINT).then(|| Quat::from_xyzw(by.x, by.y, by.z, far + flat).unit())
}

fn slowly(off: Mat3) -> Option<Quat> {
    let about = about(off);
    let far = along(off).abs().max(about.length() * 0.5);
    let by = about * (0.5 / far);
    (far > f32::MIN_POSITIVE).then(|| Quat::from_xyzw(by.x, by.y, by.z, 1.0).unit())
}

/// The turn that is nearest to `form`, looked for from the one it last had, which it keeps if the form has none.
pub fn turned(form: Mat3, from: Quat, tries: u8) -> Quat {
    let wide = widest(form);
    if !form.is_finite() || wide <= f32::MIN_POSITIVE {
        return from;
    }
    let form = form * (1.0 / wide);
    let seen = |turn: Quat| Mat3::from_quat(turn).transpose() * form;
    let (mut turn, mut off) = (from, seen(from));
    for _ in 0..tries {
        let after = |by: Quat| {
            let turn = (turn * by).unit();
            (by, turn, seen(turn))
        };
        if let Some(half) = half_turn(off) {
            (_, turn, off) = after(half);
            continue;
        }
        let nearer = straight(off).map(after);
        let nearer = nearer.filter(|(_, _, to)| along(*to) >= along(off));
        let Some(next) = nearer.or_else(|| slowly(off).map(after)) else {
            break;
        };
        let by = next.0;
        (_, turn, off) = next;
        if by.xyz().length_squared() < NEAR {
            break;
        }
    }
    turn
}

fn outer(a: Vec3, b: Vec3) -> Mat3 {
    Mat3::from_cols(a * b.x, a * b.y, a * b.z)
}

struct Lie {
    rest: [Vec3; 8],
    now: [Vec3; 8],
    form: Mat3,
    square: Mat3,
}

impl Lie {
    fn of(cell: &Cell, rest: &[Vec3], now: &[Vec3]) -> Self {
        let about = |all: &[Vec3]| {
            let own = cell.nodes.map(|node| pick(all, node));
            let middle = own.iter().sum::<Vec3>() * 0.125;
            own.map(|at| at - middle)
        };
        let (rest, now) = (about(rest), about(now));
        let mut lie = Self {
            rest,
            now,
            form: Mat3::ZERO,
            square: Mat3::ZERO,
        };
        for (rest, now) in rest.iter().zip(&now) {
            lie.form += outer(*now, *rest);
            lie.square += outer(*rest, *rest);
        }
        lie
    }

    fn slopes(&self) -> Option<(f32, [Vec3; 8])> {
        if self.square.determinant() <= f32::MIN_POSITIVE {
            return None;
        }
        let flat = self.square.inverse();
        let Mat3 {
            x_axis: x,
            y_axis: y,
            z_axis: z,
        } = self.form * flat;
        let faces = Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y)) * flat;
        Some((x.dot(y.cross(z)), self.rest.map(|rest| faces * rest)))
    }
}

/// How many times its volume at rest a cell takes up.
pub fn swelling(cell: &Cell, rest: &[Vec3], now: &[Vec3]) -> f32 {
    let lie = Lie::of(cell, rest, now);
    lie.slopes().map_or(1.0, |(volume, _)| volume)
}

/// Adds what each cell pushes its corners with, in newtons, when they are at `now` and would lie as `rest` does.
pub fn strain(cells: &mut [Cell], firm: Firm, (rest, now): (&[Vec3], &[Vec3]), out: &mut [Vec3]) {
    for cell in cells {
        let lie = Lie::of(cell, rest, now);
        cell.turn = turned(lie.form, cell.turn, TURNS);
        let axes = Mat3::from_quat(cell.turn);
        let mut pushes = [Vec3::ZERO; 8];
        for (push, (rest, now)) in pushes.iter_mut().zip(lie.rest.iter().zip(&lie.now)) {
            *push = (axes * *rest - *now) * firm.shape;
        }
        if let Some((volume, slopes)) = lie.slopes() {
            let steep: f32 = slopes.iter().map(|slope| slope.length_squared()).sum();
            let most = STEEP * STEEPER * firm.grain;
            let eased = (most / (firm.volume * steep).max(most)).min(1.0);
            let pressure = firm.bulk * firm.volume * eased * (1.0 - volume).clamp(-1.0, 1.0);
            for (push, slope) in pushes.iter_mut().zip(slopes) {
                *push += slope * pressure;
            }
        }
        for (push, node) in pushes.into_iter().zip(cell.nodes) {
            if let Some(own) = out.get_mut(crate::world::index(node)) {
                *own += push * cell.full;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::turned;
    use glam::{Mat3, Quat, Vec3};
    use std::f32::consts::PI;

    const WAYS: [Vec3; 7] = [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 1.0),
        Vec3::new(-0.3, 0.8, 0.5),
        Vec3::new(0.01, -1.0, 0.02),
    ];
    const SIZES: [Vec3; 7] = [
        Vec3::new(0.0016, 1.0, 0.0016),
        Vec3::new(1.0, 0.001, 0.0005),
        Vec3::ONE,
        Vec3::new(3.0, 1.0, 1.0),
        Vec3::new(0.2, 1.0, 0.6),
        Vec3::new(1.0, 0.0, 0.5),
        Vec3::new(1.0, 0.8, -0.3),
    ];

    fn off(one: Quat, other: Quat) -> f32 {
        1.0 - one.dot(other).abs()
    }

    #[test]
    fn it_finds_the_nearest_turn_from_any_other_at_any_scale() {
        for way in WAYS.map(Vec3::normalize) {
            for angle in [0.0, 1.0, PI * 2.0 / 3.0, 3.0, PI - 1e-4, PI, -PI / 2.0] {
                let turn = Quat::from_axis_angle(way, angle);
                for from in WAYS.map(|way| Quat::from_axis_angle(way.normalize(), PI)) {
                    for (size, scale) in SIZES
                        .into_iter()
                        .zip([1.0, 1e6, 1.0, 1e-30, 1e30, 1e-6, 1e6])
                    {
                        let form = Mat3::from_quat(turn) * Mat3::from_diagonal(size * scale);
                        for from in [Quat::IDENTITY, from] {
                            let found = turned(form, from, 32);
                            assert!(found.is_normalized(), "{found}");
                            let far = off(found, turn);
                            assert!(far < 2e-6, "{size} {way} {angle}: {far} off");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_form_that_says_nothing_of_a_turn_leaves_it_as_it_was() {
        let from = Quat::from_rotation_x(0.7);
        let bad = Mat3::from_diagonal(Vec3::new(1.0, f32::NAN, 1.0));
        for form in [Mat3::ZERO, bad, Mat3::from_diagonal(Vec3::INFINITY)] {
            assert_eq!(turned(form, from, 32), from);
        }
    }
}

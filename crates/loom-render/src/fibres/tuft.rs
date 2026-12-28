use crate::coat::part;
use glam::Vec3;
use std::f32::consts::TAU;

const POLE: i32 = 911;
const FRONT: i32 = 1777;
const BACK: i32 = 2887;
const FURTHEST_CELL: f32 = 1_073_741_824.0;
const LOWEST_INT: f32 = -2_147_483_648.0;
const HIGHEST_INT: f32 = 2_147_483_520.0;

/// The lock of wool that skin belongs to, as `nearest_lock` in the comb shader finds it.
#[derive(Clone, Copy, Debug)]
pub struct Lock {
    pub cell: [i32; 3],
    /// To the lock's middle, in locks.
    pub to: Vec3,
    pub lean: Vec3,
    pub bend: f32,
}

/// `hash` of the comb shader.
pub fn hash(at: [u32; 3]) -> Vec3 {
    let round = |[x, y, z]: [u32; 3]| {
        let x = x.wrapping_add(y.wrapping_mul(z));
        let y = y.wrapping_add(z.wrapping_mul(x));
        [x, y, z.wrapping_add(x.wrapping_mul(y))]
    };
    let once = round(at.map(|c| c.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)));
    Vec3::from_array(round(once.map(|c| c ^ (c >> 16))).map(part))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "held to the floats that an i32 holds, as a shader's cast is; a NaN turns into 0"
)]
fn cell_at(low: Vec3) -> [i32; 3] {
    low.to_array()
        .map(|c| c.clamp(LOWEST_INT, HIGHEST_INT) as i32)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a cell far off is rounded as the shader rounds it"
)]
fn place_of(cell: [i32; 3]) -> Vec3 {
    Vec3::from_array(cell.map(|c| c as f32))
}

fn within(at: Vec3) -> Vec3 {
    at.clamp(Vec3::splat(-FURTHEST_CELL), Vec3::splat(FURTHEST_CELL))
}

/// The chances of a cell of space, another three for each `salt`.
pub fn of_cell(cell: [i32; 3], salt: i32) -> Vec3 {
    let own = cell.map(|c| c.wrapping_add(salt));
    hash(own.map(i32::cast_unsigned))
}

/// The chances of one fibre, another three for each `salt`.
pub fn of_fibre(index: u32, salt: u32) -> Vec3 {
    hash([index, index >> 8, salt])
}

/// How the coat's sweep and shade drift from place to place.
pub fn drift(at: Vec3) -> f32 {
    let at = within(at);
    let low = at.floor();
    let part = at - low;
    let part = part * part * (Vec3::splat(3.0) - part * 2.0);
    let corners = [0.0_f32, 1.0].map(|z| {
        let rows = [0.0_f32, 1.0].map(|y| {
            let ends = [0.0_f32, 1.0].map(|x| {
                let far = Vec3::new(x, y, z);
                let share = (Vec3::ONE - part) * (Vec3::ONE - far) + part * far;
                of_cell(cell_at(low + far), 0).x * share.element_product()
            });
            ends.iter().sum::<f32>()
        });
        rows.iter().sum::<f32>()
    });
    corners.iter().sum()
}

pub fn along_skin(way: Vec3, normal: Vec3) -> Vec3 {
    way - normal * way.dot(normal)
}

pub fn any_across(way: Vec3) -> Vec3 {
    let other = if way.x.abs() > 0.7 { Vec3::Y } else { Vec3::X };
    way.cross(other).normalize_or(Vec3::Z)
}

fn carry(way: Vec3, from: Vec3, to: Vec3) -> Vec3 {
    way - (from + to) * (way.dot(to) / (1.0 + from.dot(to)))
}

/// The lock nearest to `at`, a place in locks, summed in the order that Metal gives the shader's.
pub fn nearest_lock(at: Vec3, normal: Vec3) -> Lock {
    let [x, y, z] = cell_at(at.floor());
    let mut best = (1e9, [x, y, z], Vec3::ZERO);
    for step in (0..27_u8).map(|i| [i % 3, i / 3 % 3, i / 9]) {
        let [right, up, on] = step.map(|part| i32::from(part) - 1);
        let cell = [
            x.wrapping_add(right),
            y.wrapping_add(up),
            z.wrapping_add(on),
        ];
        let to = of_cell(cell, 0).mul_add(Vec3::splat(0.7), place_of(cell) + (0.15 - at));
        let far = to.length_squared();
        if far < best.0 {
            best = (far, cell, to);
        }
    }
    let (_, cell, to) = best;
    let faces = of_cell(cell, POLE);
    let up = faces.x * 2.0 - 1.0;
    let (sin, cos) = (TAU * faces.y).sin_cos();
    let wide = (1.0 - up * up).max(0.0).sqrt();
    let pole = Vec3::new(cos * wide, up, sin * wide);
    let behind = pole.dot(normal) < 0.0;
    let facing = if behind { -pole } else { pole };
    let chance = of_cell(cell, if behind { BACK } else { FRONT });
    let (sin, cos) = (TAU * chance.x).sin_cos();
    let across = any_across(facing);
    let lean = across * cos + facing.cross(across) * sin;
    Lock {
        cell,
        to,
        lean: carry(lean, facing, normal),
        bend: chance.y,
    }
}

/// How much lighter one tuft is than the middling, from -0.5 to 0.5.
pub fn lighter(cell: [i32; 3]) -> f32 {
    of_cell(cell, 914).x - 0.5
}

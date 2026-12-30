#[cfg(kani)]
mod proofs;
use crate::Vertex;
use crate::material::{finite_non_neg, finite_unit, settings};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// How many fibres one coat may hold.
pub const MAX_ROOTS: u32 = 262_144;
/// How many fibres one frame draws; past it every coat in the frame is thinned alike.
pub const MAX_FIBRES: u32 = 524_288;

pub(crate) const LEAST_GROWTH: f32 = 0.05;
pub(crate) const WIDEST: f32 = 2.5;
const LONGEST: f32 = 10.0;
const FULL_PIXELS: f32 = 14.0;
const GONE_PIXELS: f32 = 1.5;

const LYING: f32 = 0.2;
const ARCH: f32 = 0.55;
const SUNK: f32 = 0.08;
const LOOSE: f32 = 0.17;
const COILS: f32 = 1.5;

settings! {
    /// Short curved fibres over a mesh: how each one is shaped and how many there are.
    #[cfg_attr(kani, derive(kani::Arbitrary))]
    pub struct Coat {
        /// Metres from root to tip.
        pub length: f32 = 0.022 => |length| finite_non_neg(length).min(LONGEST),
        /// Metres across at the root.
        pub width: f32 = 0.0024 => |width| finite_non_neg(width).min(LONGEST),
        /// How much a fibre bends and strays from its neighbours, 0 to 1.
        pub curl: f32 = 0.7 => finite_unit,
        /// 0 stands straight up from the skin, 1 lies along it.
        pub lean: f32 = 0.6 => finite_unit,
        /// Metres across one lock of wool, whose fibres coil together; 0 for fur without locks. A close woolly fibre takes 9 segments, not 4.
        pub wool: f32 = 0.0 => |wool| finite_non_neg(wool).min(LONGEST),
        /// Fibres a square metre of skin at rest.
        pub density: f32 = 45_000.0 => finite_non_neg,
        pub seed: u32 = 0 => std::convert::identity,
    }
}

/// Where one fibre grows: a triangle of the mesh and the place on it, so the fibre goes wherever the skin does.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Root {
    /// The triangle's vertices.
    pub corners: [u32; 3],
    /// How much the second and the third corner count; the first has the rest.
    pub share: [f32; 2],
    /// The mesh's paint at the root; alpha is not read.
    pub colour: [u8; 4],
    /// The fibre's length, a share of the coat's.
    pub length: f32,
    /// The most that half its live ribbon may be across, in metres at rest, where a coat seen from afar draws fewer and wider ones; 0 for no such end. `Fibres::keep_clear` sets it.
    pub widest: f32,
    /// Which fibre of its coat it is. Its chances come from this, so it stays the same fibre when others are taken out of the list.
    pub number: u32,
}

impl Root {
    pub(crate) fn sanitized(self) -> Option<Self> {
        let [u, v] = self.share.map(finite_unit);
        let length = finite_unit(self.length);
        (length > 0.0).then_some(Self {
            share: [u, v.min(1.0 - u)],
            length,
            widest: finite_non_neg(self.widest),
            ..self
        })
    }
}

pub(crate) fn part(at: u32) -> f32 {
    let [a, b, c, _] = at.to_be_bytes();
    (f32::from(a) * 65_536.0 + f32::from(b) * 256.0 + f32::from(c)) / 16_777_216.0
}

pub(crate) fn float(count: u32) -> f32 {
    let half = |n: u32| f32::from(u16::try_from(n).unwrap_or(u16::MAX));
    half(count >> 16) * 65_536.0 + half(count & 0xFFFF)
}

fn mixed(seed: u32, index: u32) -> u32 {
    let mut x = seed.rotate_left(16) ^ index.wrapping_mul(0x9E37_79B1);
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float to int cast saturates and turns a NaN into 0"
)]
pub(crate) fn whole(value: f32) -> u32 {
    value as u32
}

struct Patch {
    corners: [u32; 3],
    colours: [[u8; 4]; 3],
    growth: [f32; 3],
    area: f32,
}

fn patch(vertices: &[Vertex], mask: &[f32], corners: [u32; 3]) -> Option<Patch> {
    let slots = corners.map(|i| usize::try_from(i).unwrap_or(usize::MAX));
    let [first, second, third] = slots.map(|i| vertices.get(i));
    let growth = slots.map(|i| mask.get(i).map_or(1.0, |&grows| finite_unit(grows)));
    let own = [first?, second?, third?];
    let [a, b, c] = own.map(|vertex| Vec3::from_array(vertex.at));
    let area = (b - a).cross(c - a).length() * 0.5;
    let bare = growth.iter().all(|&grows| grows < LEAST_GROWTH);
    (area.is_normal() && !bare).then_some(Patch {
        corners,
        colours: own.map(|vertex| vertex.colour),
        growth,
        area,
    })
}

impl Patch {
    fn root(&self, share: [f32; 2]) -> Option<Root> {
        let over = |corners: [f32; 3]| {
            let first = 1.0 - share.iter().sum::<f32>();
            Vec3::from_array(corners).dot(Vec3::new(first, share[0], share[1]))
        };
        let length = over(self.growth);
        let paint = |i: usize| {
            let of = |colour: [u8; 4]| colour.get(i).copied().map_or(0.0, f32::from);
            u8::try_from(whole(over(self.colours.map(of)) + 0.5)).unwrap_or(u8::MAX)
        };
        (length >= LEAST_GROWTH).then(|| Root {
            corners: self.corners,
            share,
            colour: std::array::from_fn(paint),
            length: length.min(1.0),
            widest: 0.0,
            number: 0,
        })
    }
}

impl Coat {
    /// How far over the skin the tips of a middling fibre reach at full growth, in metres. One fibre may reach from 0.4 to 1.6 times as far, as they are not all as long; one of wool from 0.3 to 1.9 times, by how its coil is turned.
    #[must_use]
    pub fn tall(&self) -> f32 {
        let own = self.sanitized();
        let rise = 1.0 + (LYING - 1.0) * own.lean;
        let top = |lift: &dyn Fn(f32) -> f32| {
            let lifts = (0..=16_u8).map(|step| lift(f32::from(step) / 16.0));
            lifts.fold(0.0, f32::max)
        };
        if own.wool > 0.0 {
            let run = (1.0 - rise * rise).sqrt();
            let coil = run * (LOOSE * own.wool / own.length).min(1.0);
            let turned = |by: f32| {
                top(&|t| {
                    let part = (t / 0.35).min(1.0);
                    let wide = coil * part * part * (3.0 - 2.0 * part);
                    rise * t * 0.8 + wide * Vec2::from_angle(TAU * (COILS * t + by)).y
                })
            };
            let tops = (0..8_u8).map(|by| turned(f32::from(by) / 8.0));
            return own.length * tops.sum::<f32>() / 8.0;
        }
        let arch = |t: f32| Vec2::from_angle(PI * t).y * own.curl * ARCH;
        own.length * top(&|t| rise * t + arch(t) - SUNK * (1.0 - t))
    }

    /// Scatters the coat's roots evenly over a mesh, the same ones for the same input. `mask` holds a length a vertex, 0 bare to 1 full; a vertex past its end is full. Any first part of the list covers the mesh evenly too.
    #[must_use]
    pub fn roots(&self, vertices: &[Vertex], indices: &[u32], mask: &[f32]) -> Vec<Root> {
        self.scattered(vertices, indices, mask, MAX_ROOTS)
    }

    pub(crate) fn scattered(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        mask: &[f32],
        most: u32,
    ) -> Vec<Root> {
        let (triangles, _) = indices.as_chunks::<3>();
        let mut end = 0.0_f32;
        let patches: Vec<(f32, Patch)> = triangles
            .iter()
            .filter_map(|&corners| patch(vertices, mask, corners))
            .map(|patch| {
                end += patch.area;
                (end, patch)
            })
            .collect();
        let count = whole(end * finite_non_neg(self.density)).min(most);
        let first = mixed(self.seed, 0);
        (0..count)
            .filter_map(|i| {
                let place = part(first.wrapping_add(i.wrapping_mul(0x9E37_79B9))) * end;
                let at = patches.partition_point(|(end, _)| *end <= place);
                let (_, patch) = patches.get(at).or(patches.last())?;
                let across = part(mixed(self.seed ^ 0xA5A5, i)).sqrt();
                let along = part(mixed(self.seed ^ 0x5A5A, i)) * across;
                patch.root([across - along, along])
            })
            .zip(0..)
            .map(|(root, number)| Root { number, ..root })
            .collect()
    }
}

pub(crate) fn thinned(total: u32, pixels: f32) -> u32 {
    let near = (pixels / FULL_PIXELS).clamp(0.0, 1.0);
    let fade = ((pixels - GONE_PIXELS) / GONE_PIXELS).clamp(0.0, 1.0);
    let share = near * near * fade;
    if share >= 1.0 {
        return total;
    }
    whole(float(total) * share)
}

#[cfg(test)]
mod tests;

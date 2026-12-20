#[cfg(kani)]
mod kani_proofs;
mod nets;
mod ops;

use glam::{Vec2, Vec3};

use crate::mesh::{MeshData, byte};
use nets::Grid;

pub use ops::{
    sdf_box, sdf_capsule, sdf_intersect, sdf_smooth_min, sdf_sphere, sdf_subtract, sdf_union,
};

const PAD: f32 = 2.0;
const MOST_SAMPLES: usize = 1 << 23;
const SNAPS: u8 = 2;
const TAPS: u8 = 5;
const TAP_WEIGHT: f32 = 0.75;
const CREASE: f32 = 1.6;
const DARKEST: f32 = 0.5;

/// A signed distance field in metres, negative inside, with a linear colour a point whose alpha is how still it stays on a blink.
pub trait Sdf {
    fn distance(&self, p: Vec3) -> f32;

    fn colour(&self, _p: Vec3) -> [f32; 4] {
        [1.0; 4]
    }
}

impl<F: Fn(Vec3) -> f32> Sdf for F {
    fn distance(&self, p: Vec3) -> f32 {
        self(p)
    }
}

/// How a field is baked: the box it lies in, the cell size and how far crevice AO looks, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bake {
    pub low: Vec3,
    pub high: Vec3,
    pub cell: f32,
    pub crevice: f32,
}

/// The points a bake samples: the first corner, the cell size and how many points on each axis, x fastest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    pub origin: Vec3,
    pub cell: f32,
    pub size: [u16; 3],
}

/// A field sampled on a lattice, read between its points trilinearly.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    lattice: Lattice,
    d: Vec<f32>,
}

/// Why a field could not be baked.
#[derive(Clone, Debug, PartialEq)]
pub enum BakeError {
    Bad(&'static str),
    TooFine,
    Open,
    Samples { expected: usize, got: usize },
}

impl std::fmt::Display for BakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bad(what) => write!(f, "bake: `{what}` is not finite or out of range"),
            Self::TooFine => write!(f, "bake: more than {MOST_SAMPLES} samples"),
            Self::Open => write!(f, "bake: the surface reaches the box's sides"),
            Self::Samples { expected, got } => {
                write!(f, "bake: {got} samples for a lattice of {expected}")
            }
        }
    }
}

impl std::error::Error for BakeError {}

impl Lattice {
    /// How many points it has.
    #[must_use]
    pub fn count(&self) -> usize {
        self.size.iter().map(|n| usize::from(*n)).product()
    }
}

impl Bake {
    /// The lattice `mesh` samples: the box grown by two cells on each side.
    pub fn lattice(&self) -> Result<Lattice, BakeError> {
        if !self.cell.is_finite() || self.cell <= 0.0 {
            return Err(BakeError::Bad("cell"));
        }
        if !self.crevice.is_finite() || self.crevice < 0.0 {
            return Err(BakeError::Bad("crevice"));
        }
        if !(self.low.is_finite() && self.high.is_finite() && self.high.cmpgt(self.low).all()) {
            return Err(BakeError::Bad("low, high"));
        }
        let size = ((self.high - self.low) / self.cell).ceil() + Vec3::splat(2.0 * PAD + 1.0);
        let [Some(x), Some(y), Some(z)] = size.to_array().map(count) else {
            return Err(BakeError::TooFine);
        };
        let lattice = Lattice {
            origin: self.low - Vec3::splat(PAD * self.cell),
            cell: self.cell,
            size: [x, y, z],
        };
        if lattice.count() > MOST_SAMPLES {
            return Err(BakeError::TooFine);
        }
        Ok(lattice)
    }

    /// The field's surface as one mesh by Surface Nets, its crevice AO in the vertex colours.
    pub fn mesh(&self, field: &impl Sdf) -> Result<MeshData, BakeError> {
        let lattice = self.lattice()?;
        let distance = |p: Vec3| field.distance(p);
        let grid = Grid::sample(lattice.origin, lattice.cell, lattice.size, &distance);
        if !grid.clear() {
            return Err(BakeError::Open);
        }
        let net = grid.net();
        let step = self.cell * 0.25;
        let mut mesh = MeshData::default();
        for corner in net.at {
            let at = snap(&distance, corner, step);
            let normal = gradient(&distance, at, 2.0 * step);
            let [red, green, blue, still] = field.colour(at);
            let shade = crevice(&distance, at, normal, self.crevice);
            let colour = Vec3::new(red, green, blue) * shade;
            mesh.push(
                at,
                normal,
                Vec2::new(at.x + at.z, at.y),
                [byte(colour.x), byte(colour.y), byte(colour.z), byte(still)],
            );
        }
        mesh.index = net.index.into_iter().flatten().collect();
        Ok(mesh)
    }
}

impl Samples {
    /// Distances at each lattice point, x fastest, then y, then z.
    pub fn new(lattice: Lattice, d: Vec<f32>) -> Result<Self, BakeError> {
        if d.len() != lattice.count() {
            return Err(BakeError::Samples {
                expected: lattice.count(),
                got: d.len(),
            });
        }
        Ok(Self { lattice, d })
    }

    fn get(&self, [i, j, k]: [u16; 3]) -> f32 {
        let [nx, ny, _] = self.lattice.size;
        let slot =
            (usize::from(k) * usize::from(ny) + usize::from(j)) * usize::from(nx) + usize::from(i);
        self.d.get(slot).copied().unwrap_or(f32::MAX)
    }
}

impl Sdf for Samples {
    fn distance(&self, at: Vec3) -> f32 {
        let Lattice { origin, cell, size } = self.lattice;
        let top = Vec3::from(size.map(f32::from)) - Vec3::ONE;
        let inside = ((at - origin) / cell).clamp(Vec3::ZERO, top);
        let outside = (at - (origin + inside * cell)).length_squared().sqrt();
        let base = inside.floor().min(top - Vec3::ONE).max(Vec3::ZERO);
        let along = inside - base;
        let first = base.to_array().map(|n| count(n + 1.0).map_or(0, |n| n - 1));
        let corner = |bits: u16| {
            let mut point = first;
            let mut weight = 1.0;
            for (axis, (slot, share)) in point.iter_mut().zip(along.to_array()).enumerate() {
                if (bits >> axis) & 1 == 1 {
                    *slot += 1;
                    weight *= share;
                } else {
                    weight *= 1.0 - share;
                }
            }
            self.get(point) * weight
        };
        (0..8).map(corner).sum::<f32>() + outside
    }
}

fn gradient(field: &impl Fn(Vec3) -> f32, p: Vec3, h: f32) -> Vec3 {
    let d = |o: Vec3| field(p + o) - field(p - o);
    Vec3::new(d(Vec3::X * h), d(Vec3::Y * h), d(Vec3::Z * h)).normalize_or(Vec3::Y)
}

fn snap(field: &impl Fn(Vec3) -> f32, p: Vec3, h: f32) -> Vec3 {
    (0..SNAPS).fold(p, |p, _| {
        p - gradient(field, p, h) * field(p).clamp(-2.0 * h, 2.0 * h)
    })
}

fn crevice(field: &impl Fn(Vec3) -> f32, p: Vec3, n: Vec3, reach: f32) -> f32 {
    if reach <= 0.0 {
        return 1.0;
    }
    let (occlusion, _) = (1..=TAPS).fold((0.0, 1.0), |(occlusion, weight), tap| {
        let h = reach * f32::from(tap) / f32::from(TAPS);
        let hidden = (h - field(p + n * h)).max(0.0);
        (occlusion + hidden * weight, weight * TAP_WEIGHT)
    });
    (1.0 - CREASE * occlusion / reach).clamp(DARKEST, 1.0)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is checked to be a whole number from 1 to u16::MAX first"
)]
fn count(n: f32) -> Option<u16> {
    (n.is_finite() && (1.0..=f32::from(u16::MAX)).contains(&n)).then_some(n as u16)
}

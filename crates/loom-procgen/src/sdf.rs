#[cfg(kani)]
pub(crate) mod kani_proofs;

use glam::{Vec2, Vec3};

use crate::mesh::{MeshData, byte};

const PAD: f32 = 2.0;
const PAD_POINTS: f32 = 5.0;
const MOST_SAMPLES: usize = 1 << 23;
const SNAPS: u8 = 2;
const TAPS: u8 = 5;
const TAP_WEIGHT: f32 = 0.75;
const CREASE: f32 = 1.6;
const DARKEST: f32 = 0.5;
const STRIDE: u16 = 4;
const FAR: f32 = 3.0;
const NONE: u32 = u32::MAX;

type Point = [u16; 3];

const EDGES: [(Point, [Point; 4], bool); 3] = [
    ([1, 0, 0], [[0, 1, 1], [0, 0, 1], [0; 3], [0, 1, 0]], true),
    ([0, 1, 0], [[1, 0, 1], [0, 0, 1], [0; 3], [1, 0, 0]], false),
    ([0, 0, 1], [[1, 1, 0], [0, 1, 0], [0; 3], [1, 0, 0]], true),
];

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

    fn at(&self, [i, j, k]: Point) -> Vec3 {
        self.origin + Vec3::new(f32::from(i), f32::from(j), f32::from(k)) * self.cell
    }

    fn slot(&self, [i, j, k]: Point) -> usize {
        let [nx, ny, _] = self.size;
        (usize::from(k) * usize::from(ny) + usize::from(j)) * usize::from(nx) + usize::from(i)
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
        let size = ((self.high - self.low) / self.cell).ceil() + Vec3::splat(PAD_POINTS);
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
        let samples = Samples::near(lattice, &distance);
        if !samples.clear() {
            return Err(BakeError::Open);
        }
        let (corners, triangles) = samples.net();
        let step = self.cell * 0.25;
        let mut mesh = MeshData::default();
        for corner in corners {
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
        mesh.index = triangles.into_iter().flatten().collect();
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

    fn near(lattice: Lattice, field: &impl Fn(Vec3) -> f32) -> Self {
        let wide = Lattice {
            cell: lattice.cell * f32::from(STRIDE),
            size: lattice.size.map(|n| n.div_ceil(STRIDE) + 1),
            ..lattice
        };
        let coarse = Self::filled(wide, |point| field(wide.at(point)));
        let reach = FAR * wide.cell;
        Self::filled(lattice, |point| {
            let guess = coarse.get(point.map(|n| (n + STRIDE / 2) / STRIDE));
            if guess.abs() > reach {
                guess
            } else {
                field(lattice.at(point))
            }
        })
    }

    fn filled(lattice: Lattice, value: impl Fn(Point) -> f32) -> Self {
        let mut d = Vec::with_capacity(lattice.count());
        points(lattice.size).for_each(|point| d.push(value(point)));
        Self { lattice, d }
    }

    fn get(&self, point: Point) -> f32 {
        let slot = self.lattice.slot(point);
        self.d.get(slot).copied().unwrap_or(f32::MAX)
    }

    fn clear(&self) -> bool {
        let Lattice { size, cell, .. } = self.lattice;
        points(size)
            .filter(|point| {
                point
                    .iter()
                    .zip(size)
                    .any(|(n, len)| *n == 0 || n + 1 == len)
            })
            .all(|point| self.get(point) > cell)
    }

    fn net(&self) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut slots = vec![NONE; self.d.len()];
        let mut at = Vec::new();
        for point in points(self.lattice.size.map(|n| n.saturating_sub(1))) {
            if let Some(vertex) = self.crossing(point) {
                if let Some(slot) = slots.get_mut(self.lattice.slot(point)) {
                    *slot = u32::try_from(at.len()).unwrap_or(NONE);
                }
                at.push(vertex);
            }
        }
        let triangles = self.emit_quads(&slots);
        (at, triangles)
    }

    fn quad_triangles(cells: [Option<u32>; 4], outward: bool) -> Option<[[u32; 3]; 2]> {
        let [Some(a), Some(b), Some(c), Some(d)] = cells else {
            return None;
        };
        Some(if outward {
            [[a, b, c], [a, c, d]]
        } else {
            [[a, c, b], [a, d, c]]
        })
    }

    fn emit_quads(&self, slots: &[u32]) -> Vec<[u32; 3]> {
        let vertex = |point| {
            let slot = slots.get(self.lattice.slot(point)).copied();
            slot.filter(|v| *v != NONE)
        };
        let mut triangles = Vec::with_capacity(6);
        for [i, j, k] in points(self.lattice.size.map(|n| n.saturating_sub(2))) {
            let [i, j, k] = [i + 1, j + 1, k + 1];
            let behind = |[x, y, z]: Point| vertex([i - x, j - y, k - z]);
            let inside = self.get([i, j, k]) < 0.0;
            for ([x, y, z], [a, b, c, d], even) in EDGES {
                if inside != (self.get([i + x, j + y, k + z]) < 0.0) {
                    let cells = [behind(a), behind(b), behind(c), behind(d)];
                    if let Some([first, second]) = Self::quad_triangles(cells, inside == even) {
                        triangles.push(first);
                        triangles.push(second);
                    }
                }
            }
        }
        triangles
    }

    fn crossing(&self, cell: Point) -> Option<Vec3> {
        let mut sum = Vec3::ZERO;
        let mut count = 0.0;
        for along in [1, 2, 4] {
            for from in (0..8).filter(|from| from & along == 0) {
                let (a, b) = (corner(cell, from), corner(cell, from + along));
                let (da, db) = (self.get(a), self.get(b));
                if da.is_finite() && db.is_finite() && (da < 0.0) != (db < 0.0) {
                    let t = (da / (da - db)).clamp(0.0, 1.0);
                    sum += self.lattice.at(a).lerp(self.lattice.at(b), t);
                    count += 1.0;
                }
            }
        }
        (count > 0.0).then(|| sum / count)
    }
}

impl Sdf for Samples {
    fn distance(&self, at: Vec3) -> f32 {
        let Lattice { origin, cell, size } = self.lattice;
        let top = Vec3::from(size.map(f32::from)) - Vec3::ONE;
        let inside = ((at - origin) / cell).clamp(Vec3::ZERO, top);
        let outside = length(at - (origin + inside * cell));
        let base = inside.floor();
        let first = base.to_array().map(|n| count(n + 1.0).map_or(0, |n| n - 1));
        let (after, before) = (inside - base, Vec3::ONE - (inside - base));
        let weighed = |bits: u16| {
            let share =
                |bit: u16, after: f32, before: f32| if bits & bit == 0 { before } else { after };
            let weight = share(1, after.x, before.x)
                * share(2, after.y, before.y)
                * share(4, after.z, before.z);
            if weight > 0.0 {
                self.get(corner(first, bits)) * weight
            } else {
                0.0
            }
        };
        (0..8).map(weighed).sum::<f32>() + outside
    }
}

fn points([nx, ny, nz]: Point) -> impl Iterator<Item = Point> {
    (0..nz).flat_map(move |k| (0..ny).flat_map(move |j| (0..nx).map(move |i| [i, j, k])))
}

fn corner([i, j, k]: Point, bits: u16) -> Point {
    [i + (bits & 1), j + ((bits >> 1) & 1), k + ((bits >> 2) & 1)]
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
    (1.0..=f32::from(u16::MAX)).contains(&n).then_some(n as u16)
}

#[inline]
fn length(v: Vec3) -> f32 {
    v.length_squared().sqrt()
}

/// Signed distance to a sphere centred at `centre` with `radius`, in metres.
#[must_use]
pub fn sdf_sphere(at: Vec3, centre: Vec3, radius: f32) -> f32 {
    length(at - centre) - radius
}

/// Signed distance to a capsule segment from `from` to `to` with `radius`, in metres.
#[must_use]
pub fn sdf_capsule(at: Vec3, from: Vec3, to: Vec3, radius: f32) -> f32 {
    let along = to - from;
    let denom = along.dot(along);
    let share = if denom > 0.0 {
        ((at - from).dot(along) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(at - from - along * share) - radius
}

/// Signed distance to an axis-aligned box centred at `centre` with `half_extents`, in metres.
#[must_use]
pub fn sdf_box(at: Vec3, centre: Vec3, half_extents: Vec3) -> f32 {
    let offset = (at - centre).abs() - half_extents;
    length(offset.max(Vec3::ZERO)) + offset.max_element().min(0.0)
}

/// Exact union of two signed distances.
#[must_use]
pub fn sdf_union(a: f32, b: f32) -> f32 {
    a.min(b)
}

/// Exact intersection of two signed distances.
#[must_use]
pub fn sdf_intersect(a: f32, b: f32) -> f32 {
    a.max(b)
}

/// Exact subtraction of `b` from `a`.
#[must_use]
pub fn sdf_subtract(a: f32, b: f32) -> f32 {
    a.max(-b)
}

/// Polynomial smooth minimum of `a` and `b` with blend radius `blend` in metres; falls back to `min` when `blend <= 0`.
#[must_use]
pub fn sdf_smooth_min(a: f32, b: f32, blend: f32) -> f32 {
    if !(blend.is_finite() && blend > 0.0) {
        return a.min(b);
    }
    let h = ((blend - (a - b).abs()).max(0.0) / blend).clamp(0.0, 1.0);
    a.min(b) - 0.25 * blend * h * h
}

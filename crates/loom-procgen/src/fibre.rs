use glam::{Vec2, Vec3};
use loom_streams::Seed;

use crate::mesh::byte;
use crate::noise::Noise;
use crate::terrain::metres;

const FIBRE_LAYER: u64 = 0xF1B2;
const COARSE_CELLS: f32 = 8.0;
const FINE_CELLS: f32 = 32.0;
const RELIEF: f32 = 0.04;
const SHADE_FLOOR: f32 = 0.75;

/// An RGBA8 image, row by row from the top left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    pub size: (u32, u32),
    pub rgba: Vec<u8>,
}

/// One tileable felt texture `size` pixels square: rgb a tangent-space normal, alpha the fibre's shade.
#[must_use]
pub fn fibre_map(seed: Seed, size: u32) -> Pixels {
    let coarse = Noise::new(seed, FIBRE_LAYER);
    let fine = Noise::new(seed, FIBRE_LAYER + 1);
    baked(size, RELIEF, SHADE_FLOOR, |u, v| {
        let uv = Vec2::new(u, v);
        0.6 * coarse.fbm(uv * COARSE_CELLS, 4, Some(COARSE_CELLS))
            + 0.4 * fine.fbm(uv * FINE_CELLS, 2, Some(FINE_CELLS))
    })
}

const MIN_HEIGHT_MAP_SIZE: u32 = 4;
const MAX_HEIGHT_MAP_SIZE: u32 = 2048;

/// Bakes a tileable tangent-space normal and crevice-shade RGBA8 map (clamped to `4..=2048` px) from a `[0, 1]^2` height function.
#[must_use]
pub fn height_normal_map(
    size: u32,
    relief: f32,
    shade_floor: f32,
    height: impl Fn(f32, f32) -> f32,
) -> Pixels {
    let size = size.clamp(MIN_HEIGHT_MAP_SIZE, MAX_HEIGHT_MAP_SIZE);
    let relief = if relief.is_finite() {
        relief.max(0.0)
    } else {
        0.0
    };
    baked(size, relief, shade_floor, |u, v| {
        let sample = height(u, v);
        if sample.is_finite() {
            sample.clamp(0.0, 1.0)
        } else {
            0.5
        }
    })
}

fn baked(size: u32, relief: f32, floor: f32, height: impl Fn(f32, f32) -> f32) -> Pixels {
    let span = metres(size);
    let cells = || (0..size).flat_map(move |y| (0..size).map(move |x| (x, y)));
    let area = usize::try_from(u64::from(size) * u64::from(size)).unwrap_or(0);
    let mut grid = Vec::with_capacity(area);
    cells().for_each(|(x, y)| grid.push(height(metres(x) / span, metres(y) / span)));
    let at = |x: u32, y: u32| {
        let index = usize::try_from(u64::from(y % size) * u64::from(size) + u64::from(x % size));
        let sample = index.ok().and_then(|i| grid.get(i));
        sample.copied().unwrap_or(0.5)
    };
    let before = |v: u32| v.checked_sub(1).unwrap_or(size - 1);
    let mut rgba = Vec::with_capacity(area * 4);
    cells().for_each(|(x, y)| {
        let slope = Vec2::new(
            at(x + 1, y) - at(before(x), y),
            at(x, y + 1) - at(x, before(y)),
        ) * span
            * 0.5;
        let normal = (-slope * relief).extend(1.0).normalize_or(Vec3::Z);
        let rgb = normal * 0.5 + 0.5;
        rgba.extend([
            byte(rgb.x),
            byte(rgb.y),
            byte(rgb.z),
            shade(floor, at(x, y)),
        ]);
    });
    Pixels {
        size: (size, size),
        rgba,
    }
}

pub(crate) fn shade(floor: f32, height: f32) -> u8 {
    let floor = if floor.is_finite() {
        floor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    byte(floor + (1.0 - floor) * height)
}

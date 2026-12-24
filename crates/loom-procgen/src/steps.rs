use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::mesh::MeshData;
use crate::noise::smoothstep;

const SOFTEST: f32 = 0.5;
const SHARPEST: f32 = 0.02;

/// Ground made of square tiles, each at its own height, that meet in soft slopes. The caller keeps the heights and may change them at any time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steps {
    /// A tile's width in metres.
    pub tile: f32,
    /// How much of a tile the slope takes on each side of an edge, 0.02 to 0.5.
    pub soft: f32,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            tile: 1.0,
            soft: 0.16,
        }
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a float to int cast saturates, and a place that far out has no tile of its own"
)]
fn whole(value: f32) -> i32 {
    value.floor() as i32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a tile's number is far below the 24 bits an f32 holds exactly"
)]
fn real(value: i32) -> f32 {
    value as f32
}

impl Steps {
    fn width(self) -> f32 {
        if self.tile.is_finite() && self.tile > 0.0 {
            self.tile
        } else {
            1.0
        }
    }

    fn slope(self) -> f32 {
        if self.soft.is_nan() {
            SHARPEST
        } else {
            self.soft.clamp(SHARPEST, SOFTEST)
        }
    }

    /// The tile that holds `at`, x and z.
    #[must_use]
    pub fn tile_at(self, at: Vec2) -> [i32; 2] {
        let at = at / self.width();
        [whole(at.x), whole(at.y)]
    }

    /// The middle of a tile, x and z.
    #[must_use]
    pub fn centre(self, [x, z]: [i32; 2]) -> Vec2 {
        (Vec2::new(real(x), real(z)) + 0.5) * self.width()
    }

    /// The ground's height at `at`, where `level` gives the height of each tile. A tile is flat but for its slopes.
    #[must_use]
    pub fn height(self, level: impl Fn([i32; 2]) -> f32, at: Vec2) -> f32 {
        let at = at / self.width() - 0.5;
        let low = at.floor();
        let part = at - low;
        let soft = self.slope();
        let blend = |t: f32| smoothstep(0.5 - soft, 0.5 + soft, t);
        let (u, v) = (blend(part.x), blend(part.y));
        let [x, z] = [whole(low.x), whole(low.y)];
        let of = |i: i32, j: i32| level([x.saturating_add(i), z.saturating_add(j)]);
        let near = of(0, 0) * (1.0 - u) + of(1, 0) * u;
        let far = of(0, 1) * (1.0 - u) + of(1, 1) * u;
        near * (1.0 - v) + far * v
    }

    /// The way the ground faces at `at`.
    #[must_use]
    pub fn normal(self, level: impl Fn([i32; 2]) -> f32, at: Vec2) -> Vec3 {
        let by = self.width() * self.slope() * 0.25;
        let height = |x: f32, z: f32| self.height(&level, at + Vec2::new(x, z));
        let dx = height(by, 0.0) - height(-by, 0.0);
        let dz = height(0.0, by) - height(0.0, -by);
        Vec3::new(-dx, 2.0 * by, -dz).normalize_or(Vec3::Y)
    }

    /// The ground from tile `low` over `count` tiles, in world metres. `paint` colours each vertex from its place and normal. Neighbouring pieces share their edge exactly.
    #[must_use]
    pub fn mesh(
        self,
        low: [i32; 2],
        count: [u16; 2],
        level: impl Fn([i32; 2]) -> f32,
        paint: impl Fn(Vec3, Vec3) -> [u8; 4],
    ) -> MeshData {
        let mut mesh = MeshData::default();
        let (across, along) = (self.lines(low[0], count[0]), self.lines(low[1], count[1]));
        for z in &along {
            for x in &across {
                let at = Vec2::new(*x, *z);
                let normal = self.normal(&level, at);
                let place = Vec3::new(*x, self.height(&level, at), *z);
                mesh.push(place, normal, at / self.width(), paint(place, normal));
            }
        }
        let row = u32::try_from(across.len()).unwrap_or(u32::MAX);
        let rows = u32::try_from(along.len()).unwrap_or(u32::MAX);
        for j in 0..rows.saturating_sub(1) {
            for i in 0..row.saturating_sub(1) {
                let a = j * row + i;
                mesh.quad(a, a + 1, a + row, a + row + 1);
            }
        }
        mesh
    }

    fn lines(self, low: i32, count: u16) -> Vec<f32> {
        let soft = self.slope();
        let parts = [0.0, soft * 0.33, soft * 0.67, soft, 0.5];
        let mirrored = [1.0 - soft, 1.0 - soft * 0.67, 1.0 - soft * 0.33];
        let tiles = (0..i32::from(count)).map(|i| real(low.saturating_add(i)));
        let mut lines: Vec<f32> = tiles
            .flat_map(|tile| parts.into_iter().chain(mirrored).map(move |p| tile + p))
            .chain([real(low.saturating_add(i32::from(count)))])
            .map(|line| line * self.width())
            .collect();
        lines.dedup();
        lines
    }
}

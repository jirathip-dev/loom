mod patch;
mod point;
mod ray;
mod surface;

use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::mesh::MeshData;
use ray::{Ray, holder, middle};
use surface::Surface;

const SHARPEST: f32 = 0.02;
const SOFTEST: f32 = 0.49;

const WIDEST: f32 = f32::MAX / 4_294_967_296.0;

/// Cubes on a grid that meet in soft, rounded edges. The caller keeps the blocks and may change them at any time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blocks {
    /// A block's width in metres. One that is not finite or not above zero counts as 1, and one past `f32::MAX / 2^32`, about 8e28, as that, so every block an `i32` can number has a finite place.
    pub size: f32,
    /// How much of a block the rounding takes on each side of an edge, 0.02 to 0.49.
    pub soft: f32,
    /// How many strips make up that rounding, 1 to 4: fewer for ground seen from afar. An edge on the outside of a piece always gets 2, so pieces with different strips meet without a crack.
    pub strips: u8,
}

impl Default for Blocks {
    fn default() -> Self {
        Self {
            size: 1.0,
            soft: 0.18,
            strips: 2,
        }
    }
}

/// A place on the blocks' surface that wants a colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub normal: Vec3,
    /// The block whose face this is.
    pub block: IVec3,
    /// The way that face looks.
    pub face: IVec3,
}

/// The first block a ray meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockHit {
    pub block: IVec3,
    /// The way the face it came through looks; zero when the ray starts inside a block. Through an edge or a corner it is the first of x, y and z whose face is open.
    pub face: IVec3,
    /// Where the ray enters, on the wall it came through. It lies outside the block only where an `f32` can hold no place inside.
    pub at: Vec3,
}

impl Blocks {
    fn width(self) -> f32 {
        if self.size.is_finite() && self.size > 0.0 {
            self.size.min(WIDEST)
        } else {
            1.0
        }
    }

    fn softness(self) -> f32 {
        if self.soft.is_nan() {
            SHARPEST
        } else {
            self.soft.clamp(SHARPEST, SOFTEST)
        }
    }

    /// The block that holds `at`, or the nearest one an `i32` can number.
    #[must_use]
    pub fn block_at(self, at: Vec3) -> IVec3 {
        IVec3::from(at.to_array().map(|v| holder(v, self.width())))
    }

    /// The middle of a block, or the nearest place to it an `f32` can hold: it lies in the block wherever any such place does.
    #[must_use]
    pub fn centre(self, block: IVec3) -> Vec3 {
        Vec3::from(block.to_array().map(|on| middle(on, self.width())))
    }

    /// The surface of the `count` blocks from `low` up, in world metres. `solid` is asked up to two blocks outside the box, and blocks past the ends of `i32` count as empty. Pieces side by side share their edges exactly, also when their `strips` differ. Far out, where an `f32` cannot hold the strips, edges get fewer of them and then none.
    #[must_use]
    pub fn mesh(
        self,
        low: IVec3,
        count: [u16; 3],
        solid: impl Fn(IVec3) -> bool,
        paint: impl Fn(&Spot) -> [u8; 4],
    ) -> MeshData {
        Surface::new(self, low, count, solid).mesh(paint)
    }

    /// The first solid block a ray meets within `reach` metres, which must be finite and counts as inside: each block on the way asks `solid` once. Blocks count as square, so near a rounded edge the ray may stop a little early. A ray through an edge or a corner passes the blocks it only touches; when it hits there, those beside the hit are asked once for its face. A ray that starts past the ends of `i32` meets nothing.
    #[must_use]
    pub fn hit(
        self,
        from: Vec3,
        towards: Vec3,
        reach: f32,
        solid: impl Fn(IVec3) -> bool,
    ) -> Option<BlockHit> {
        let mut ray = Ray::new(from, towards, reach, self.width())?;
        while !solid(ray.block()) {
            ray.step()?;
        }
        Some(BlockHit {
            block: ray.block(),
            face: ray.face(solid),
            at: ray.at(),
        })
    }
}

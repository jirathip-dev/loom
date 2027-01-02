use super::liquid::{Under, volume};
use super::one::One;
use crate::Thing;
use crate::turn::Turn;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// One drop as it is now, to draw it or to wet what it lies on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bead {
    /// Its number, given once: the same drop has the same one in each frame. Of two that become one, the larger keeps its own.
    pub name: u32,
    /// Its middle while it falls, and once it has landed the place under it on the surface.
    pub at: Vec3,
    /// That of the ball it is while it falls. It holds as much once it has landed.
    pub radius: f32,
    pub velocity: Vec3,
    /// The way out of what it lies on, or none while it falls.
    pub normal: Option<Vec3>,
    /// What it lies on: none is the ground, or nothing while it falls.
    pub on: Option<Thing>,
    /// Half as wide as it lies, and how high it stands on the surface: both are `radius` while it falls.
    pub wide: f32,
    pub high: f32,
}

impl Bead {
    pub(super) fn of(one: &One, liquid: &Under) -> Self {
        let [wide, high] = one.bed.map_or([one.radius; 2], |_| liquid.lies(one.radius));
        Self {
            name: one.name,
            at: one.at().as_vec3(),
            radius: one.radius,
            velocity: one.velocity + one.ride,
            normal: one.bed.map(|bed| bed.out),
            on: one.bed.and_then(|bed| bed.on),
            wide,
            high,
        }
    }

    /// What a ball of radius 1 about the origin is drawn with to look like it. Of one that has landed, the lower half is in what it lies on.
    #[must_use]
    pub fn matrix(&self) -> Mat4 {
        let up = self.normal.unwrap_or(Vec3::Y);
        let size = Vec3::new(self.wide, self.high, self.wide);
        Mat4::from_scale_rotation_translation(size, Quat::arc(Vec3::Y, up), self.at)
    }

    /// Its cubic metres.
    #[must_use]
    pub fn volume(&self) -> f32 {
        volume(self.radius)
    }
}

/// A drop that fell and met something in the last step: where, how fast, and how much of it there is. More may be told of it later.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Landing {
    /// The number of the drop, which is that of the `Bead` it leaves.
    pub drop: u32,
    /// What it landed on: none is the ground.
    pub on: Option<Thing>,
    pub at: Vec3,
    /// The way out of what it landed on.
    pub normal: Vec3,
    /// How large it was before it landed.
    pub radius: f32,
    /// How far from `at` it spreads for a moment, which it wets.
    pub wide: f32,
    /// How fast it came straight on, and along the surface, in metres a second.
    pub speed: f32,
    pub slide: f32,
    /// How hard it hit, in newton seconds.
    pub impulse: f32,
    /// The share of it that burst away in smaller drops, which land by themselves.
    pub burst: f32,
    /// How many seconds into the step it landed.
    pub after: f32,
    #[serde(default)]
    pub(super) held: Option<[Vec3; 2]>,
}

impl Landing {
    /// The cubic metres that stay where it landed.
    #[must_use]
    pub fn volume(&self) -> f32 {
        volume(self.radius) * (1.0 - self.burst)
    }
}

/// All there is to draw and to hear of one step, to save beside a frame of a film and to draw it from later, in any order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub beads: Vec<Bead>,
    pub landings: Vec<Landing>,
}

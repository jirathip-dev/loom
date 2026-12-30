#[cfg(kani)]
mod proofs;

use crate::number::nearest;
use glam::camera::rh::{proj::directx, view::look_to_mat4};
use loom_render::{Eye, Vec3};

const NEAR: f32 = 0.1;
const FAR: f32 = 1_000.0;
const UPRIGHT: f32 = 1.0e-6;

/// Where the film is seen from, the point it looks at, and how tall its view is in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub at: Vec3,
    pub target: Vec3,
    pub view: f32,
}

impl Camera {
    /// A camera at `at` that looks at `target`, its view 40 degrees tall.
    #[must_use]
    pub const fn new(at: Vec3, target: Vec3) -> Self {
        Self {
            at,
            target,
            view: 40.0_f32.to_radians(),
        }
    }

    /// The camera a `share` of the way to `other`.
    #[must_use]
    pub fn towards(self, other: Self, share: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, share),
            target: self.target.lerp(other.target, share),
            view: self.view + (other.view - self.view) * share,
        }
    }

    /// What a scene is drawn from, for a picture `aspect` times as wide as it is tall. The world's y is up, unless the camera looks along it.
    #[must_use]
    pub fn eye(self, aspect: f32) -> Eye {
        let ahead = (self.target - self.at).normalize_or(Vec3::NEG_Z);
        let level = ahead.cross(Vec3::Y).length_squared() > UPRIGHT;
        let up = if level { Vec3::Y } else { Vec3::NEG_Z };
        Eye {
            view: look_to_mat4(self.at, ahead, up),
            proj: directx::perspective(self.view, aspect, NEAR, FAR),
        }
    }
}

/// A camera's way from one view to another, which starts and stops softly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub from: Camera,
    pub to: Camera,
    /// The second it sets off at.
    pub starts: f32,
    /// How long it takes; none is a jump.
    pub secs: f32,
}

impl Move {
    /// The camera at a second: still before the move and after it.
    #[must_use]
    pub fn at(&self, secs: f32) -> Camera {
        let gone = secs - self.starts;
        let share = if self.secs > 0.0 {
            soft(gone / self.secs)
        } else if gone < 0.0 {
            0.0
        } else {
            1.0
        };
        self.from.towards(self.to, share)
    }
}

/// How far along something is that starts and stops softly, for the share of its time that has gone, held to 0 to 1.
#[must_use]
pub fn soft(gone: f32) -> f32 {
    let gone = f64::from(gone.clamp(0.0, 1.0));
    nearest(gone * gone * gone * (gone * (gone * 6.0 - 15.0) + 10.0))
}

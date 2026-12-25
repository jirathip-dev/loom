use crate::Scene;
use crate::coat::whole;
use crate::material::{finite_unit, settings};
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec3};

const AHEAD: f32 = 24.0;
const STEP: f32 = 4.0;
const HALF_SIDE: f32 = 32.0;
const UP: f32 = 60.0;
const DEEP: f32 = 140.0;
const DROPS: f32 = 9_000.0;
const FLAKES: f32 = 6_000.0;

/// The texels along each side of the map of what stands above the ground.
pub const COVER_SIDE: u16 = 1024;

settings! {
    /// What falls and what already lies, each from 0, none, to 1. The caller moves them over time, so ground soaks, dries and thaws as slowly as it likes.
    pub struct Weather {
        /// How hard it rains, with rings on water and in puddles.
        pub rain: f32 = 0.0 => finite_unit,
        /// How hard it snows.
        pub snow: f32 = 0.0 => finite_unit,
        /// How wet the ground is: darker and smoother, then puddles where it is level.
        pub wet: f32 = 0.0 => finite_unit,
        /// How much snow lies on what faces up.
        pub lying: f32 = 0.0 => finite_unit,
    }
}

impl Weather {
    pub(crate) fn any(self) -> bool {
        self != Self::default()
    }

    pub(crate) fn falling(self) -> [u32; 2] {
        [(self.rain, DROPS), (self.snow, FLAKES)].map(|(share, most)| whole(share * most))
    }
}

impl Scene {
    /// Lets it rain or snow over this frame, and shows how wet or white the ground is. What stands under something stays dry.
    pub fn weather(&mut self, weather: Weather) {
        self.weather = weather.sanitized();
    }
}

pub(crate) fn from_above(view: Mat4) -> Mat4 {
    let seen = view.inverse();
    let ahead = seen.transform_point3(Vec3::NEG_Z * AHEAD);
    let held = (ahead / STEP).round() * STEP;
    let eye = held + Vec3::Y * UP;
    let down = look_at_mat4(eye, eye - Vec3::Y, Vec3::Z);
    directx::orthographic(-HALF_SIDE, HALF_SIDE, -HALF_SIDE, HALF_SIDE, 0.0, DEEP) * down
}

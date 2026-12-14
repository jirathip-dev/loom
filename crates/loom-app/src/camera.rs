use std::f32::consts::FRAC_PI_4;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Vec2, Vec3};
use loom_render::Eye;

use crate::Actions;

const TILT_NEAR: f32 = 35.0;
const TILT_FAR: f32 = 70.0;
const DISTANCE_NEAR: f32 = 6.0;
const DISTANCE_FAR: f32 = 360.0;

/// The strategy camera: the ground point it looks at, its turn and its zoom from 0 (close up) to 1 (the overview).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraRig {
    pub focus: Vec2,
    pub yaw: f32,
    pub zoom: f32,
}

/// The caller's actions that steer a `CameraRig`: pan across and up the screen, turn and zoom out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RigActions<A> {
    pub pan_x: A,
    pub pan_y: A,
    pub turn: A,
    pub zoom: A,
}

fn pan_with_dir(focus: Vec2, ahead: Vec2, by: Vec2, size: Vec2) -> Vec2 {
    let right = Vec2::new(-ahead.y, ahead.x);
    (focus + right * by.x + ahead * by.y).clamp(Vec2::ZERO, size)
}

fn pan_focus(focus: Vec2, yaw: f32, by: Vec2, size: Vec2) -> Vec2 {
    pan_with_dir(focus, -Vec2::from_angle(yaw), by, size)
}

impl CameraRig {
    /// Moves the focus by `by` metres, x to the screen's right and y up it, kept inside a map `size` metres across.
    pub fn pan(&mut self, by: Vec2, size: Vec2) {
        self.focus = pan_focus(self.focus, self.yaw, by, size);
    }

    /// Turns the camera round its focus by `by` radians.
    pub fn turn(&mut self, by: f32) {
        self.yaw += by;
    }

    /// Zooms out by `by`, kept from 0 to 1.
    pub fn zoom(&mut self, by: f32) {
        self.zoom = (self.zoom + by).clamp(0.0, 1.0);
    }

    /// The angle down from the horizon to the focus, in radians: 35 degrees at zoom 0, 70 at zoom 1.
    #[must_use]
    pub fn tilt(&self) -> f32 {
        (TILT_NEAR + (TILT_FAR - TILT_NEAR) * self.zoom.clamp(0.0, 1.0)).to_radians()
    }

    /// The distance from the eye to the focus in metres: 6 at zoom 0, 360 at zoom 1.
    #[must_use]
    pub fn distance(&self) -> f32 {
        DISTANCE_NEAR * (DISTANCE_FAR / DISTANCE_NEAR).powf(self.zoom.clamp(0.0, 1.0))
    }

    /// The eye looking at the focus, the ground `height` metres up there, for an image `aspect` wide to its height.
    #[must_use]
    pub fn eye(&self, height: f32, aspect: f32) -> Eye {
        let distance = self.distance();
        let target = Vec3::new(self.focus.x, height, self.focus.y);
        let (tilt, flat) = (self.tilt(), Vec2::from_angle(self.yaw));
        let back = Vec3::new(tilt.cos() * flat.x, tilt.sin(), tilt.cos() * flat.y);
        Eye {
            view: look_at_mat4(target + back * distance, target, Vec3::Y),
            proj: directx::perspective(FRAC_PI_4, aspect, distance / 50.0, distance * 20.0),
        }
    }

    /// Steers the rig for `dt` seconds: a full action pans one `distance` a second, turns a radian and zooms all the way.
    pub fn drive<A: Copy + Ord>(
        &mut self,
        actions: &Actions<A>,
        steer: &RigActions<A>,
        dt: f32,
        size: Vec2,
    ) {
        let pan = Vec2::new(actions.value(steer.pan_x), actions.value(steer.pan_y));
        self.pan(pan * self.distance() * dt, size);
        self.turn(actions.value(steer.turn) * dt);
        self.zoom(actions.value(steer.zoom) * dt);
    }
}

#[cfg(kani)]
mod proofs {
    use glam::Vec2;

    use super::{CameraRig, TILT_FAR, TILT_NEAR, pan_with_dir};

    #[kani::proof]
    fn camera_zoom_and_tilt_bounds() {
        let z: f32 = kani::any();
        let by: f32 = kani::any();

        kani::assume(z.is_finite() && z.abs() <= 1e6);
        kani::assume(by.is_finite() && by.abs() <= 1e6);

        let mut rig = CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.0,
            zoom: z,
        };

        let min_tilt = TILT_NEAR.to_radians();
        let max_tilt = TILT_FAR.to_radians();
        let t_before = rig.tilt();

        kani::assert(
            t_before.is_finite() && (min_tilt..=max_tilt).contains(&t_before),
            "tilt is finite and within [35 deg, 70 deg]",
        );

        let clamped_before = z.clamp(0.0, 1.0);
        rig.zoom(by);
        kani::assert(
            rig.zoom.is_finite() && (0.0..=1.0).contains(&rig.zoom),
            "zoom clamps into [0.0, 1.0]",
        );
        if by >= 0.0 && z >= 0.0 {
            kani::assert(
                rig.zoom >= clamped_before,
                "non-negative zoom delta never decreases zoom",
            );
        }

        let t_after = rig.tilt();
        kani::assert(
            t_after.is_finite() && (min_tilt..=max_tilt).contains(&t_after),
            "tilt remains in bounds after zoom",
        );

        let near = CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.0,
            zoom: 0.0,
        };
        let far = CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.0,
            zoom: 1.0,
        };
        kani::assert(near.tilt() == min_tilt, "zoom 0 gives TILT_NEAR");
        kani::assert(far.tilt() == max_tilt, "zoom 1 gives TILT_FAR");
    }

    #[kani::proof]
    fn camera_pan_stays_on_map() {
        let fx: f32 = kani::any();
        let fy: f32 = kani::any();
        let ax: f32 = kani::any();
        let ay: f32 = kani::any();
        let bx: f32 = kani::any();
        let by: f32 = kani::any();
        let sx: f32 = kani::any();
        let sy: f32 = kani::any();

        kani::assume(fx.is_finite() && (0.0..=4096.0).contains(&fx));
        kani::assume(fy.is_finite() && (0.0..=4096.0).contains(&fy));
        kani::assume(ax.is_finite() && (-1.0..=1.0).contains(&ax));
        kani::assume(ay.is_finite() && (-1.0..=1.0).contains(&ay));
        kani::assume(bx.is_finite() && bx.abs() <= 1e4);
        kani::assume(by.is_finite() && by.abs() <= 1e4);
        kani::assume(sx.is_finite() && (0.0..=4096.0).contains(&sx));
        kani::assume(sy.is_finite() && (0.0..=4096.0).contains(&sy));

        let focus = Vec2::new(fx, fy);
        let ahead = Vec2::new(ax, ay);
        let size = Vec2::new(sx, sy);
        let next = pan_with_dir(focus, ahead, Vec2::new(bx, by), size);
        kani::assert(
            next.x.is_finite() && next.y.is_finite(),
            "panned focus is finite",
        );
        kani::assert(
            (0.0..=sx).contains(&next.x) && (0.0..=sy).contains(&next.y),
            "panned focus stays within [0, size]",
        );
        if fx <= sx && fy <= sy {
            let still = pan_with_dir(focus, ahead, Vec2::ZERO, size);
            kani::assert(still == focus, "zero pan preserves in-bounds focus");
        }
    }
}

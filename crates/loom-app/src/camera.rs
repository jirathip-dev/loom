use std::f32::consts::FRAC_PI_4;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Vec2, Vec3};
use loom_render::Eye;

use crate::Actions;

const TAN_HALF_FOV: f32 = 0.414_213_57;
const MANUAL_TILT_MAX_RAD: f32 = 89.9_f32.to_radians();
const MIN_PAN_SIN_TILT: f32 = 0.1;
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

fn clamp_manual_tilt(tilt: f32) -> f32 {
    if tilt.is_nan() {
        0.0
    } else {
        tilt.clamp(0.0, MANUAL_TILT_MAX_RAD)
    }
}

fn clamp_finite(value: f32, fallback: f32, low: f32, high: f32) -> f32 {
    if !value.is_nan() {
        value.clamp(low, high)
    } else if !fallback.is_nan() {
        fallback.clamp(low, high)
    } else {
        low
    }
}

fn pan_clamped(focus: Vec2, ahead: Vec2, by: Vec2, [min, max]: [Vec2; 2]) -> Vec2 {
    let hi = max.max(min);
    let next = focus + ahead.perp() * by.x + ahead * by.y;
    Vec2::new(
        clamp_finite(next.x, focus.x, min.x, hi.x),
        clamp_finite(next.y, focus.y, min.y, hi.y),
    )
}

fn view_pan(drag: Vec2, keys: Vec2, pixels: f32, sin_tilt: f32) -> Vec2 {
    let scale = 2.0 * TAN_HALF_FOV / pixels.max(1.0);
    keys + Vec2::new(-drag.x, drag.y / sin_tilt.max(MIN_PAN_SIN_TILT)) * scale
}

impl CameraRig {
    fn ahead(&self) -> Vec2 {
        -Vec2::from_angle(self.yaw)
    }

    /// Moves the focus by `by` metres, x to the screen's right and y up it, kept inside a map `size` metres across.
    pub fn pan(&mut self, by: Vec2, size: Vec2) {
        self.focus = pan_clamped(self.focus, self.ahead(), by, [Vec2::ZERO, size]);
    }

    /// Pans by a screen drag in pixels and a directional displacement in view distances inside signed `[min, max]` bounds.
    pub fn pan_view(&mut self, drag: Vec2, keys: Vec2, pixels: f32, tilt: f32, bounds: [Vec2; 2]) {
        if bounds.iter().all(|bound| bound.is_finite()) {
            let by = view_pan(drag, keys, pixels, clamp_manual_tilt(tilt).sin());
            self.focus = pan_clamped(self.focus, self.ahead(), by * self.distance(), bounds);
        }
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
        self.eye_at_tilt(height, aspect, self.tilt())
    }

    /// Looks down at the focus at a manual angle clamped to 0..=89.9 degrees, independently of zoom.
    #[must_use]
    pub fn eye_at_tilt(&self, height: f32, aspect: f32, tilt: f32) -> Eye {
        let distance = self.distance();
        let target = Vec3::new(self.focus.x, height, self.focus.y);
        let (tilt, flat) = (clamp_manual_tilt(tilt), Vec2::from_angle(self.yaw));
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

    /// Frame a sphere at the current yaw, returning the focus height or None if it cannot fit.
    pub fn frame_sphere(&mut self, centre: Vec3, radius: f32, aspect: f32) -> Option<f32> {
        let measure = |v: f32| v.is_finite() && v > 0.0;
        let sizes = centre.is_finite() && measure(radius) && measure(aspect);
        if !(sizes && (TAN_HALF_FOV * aspect).recip().is_finite()) {
            return None;
        }
        let (near, far) = (DISTANCE_NEAR, DISTANCE_FAR);
        let half = (TAN_HALF_FOV * aspect.min(1.0)).atan();
        let distance = radius / half.sin();
        if !distance.is_finite() || distance > far {
            return None;
        }
        self.focus = Vec2::new(centre.x, centre.z);
        self.zoom = ((distance.max(near) / near).ln() / (far / near).ln()).clamp(0.0, 1.0);
        Some(centre.y)
    }

    /// Ease focus, zoom and the shortest arc of yaw over normalized progress (`0.0..=1.0`).
    #[must_use]
    pub fn transition(self, end: Self, progress: f32) -> Self {
        if progress.is_nan() || progress <= 0.0 {
            return self;
        }
        if progress >= 1.0 {
            return end;
        }
        let weight = progress * progress * (3.0 - 2.0 * progress);
        let angle = end.yaw - self.yaw;
        let delta = if angle.is_finite() {
            angle.sin().atan2(angle.cos())
        } else {
            0.0
        };
        Self {
            focus: self.focus.lerp(end.focus, weight),
            yaw: self.yaw + delta * weight,
            zoom: self.zoom + (end.zoom - self.zoom) * weight,
        }
    }
}

#[cfg(test)]
#[test]
fn tan_half_fov_matches_frustum_half_angle() {
    assert_eq!(TAN_HALF_FOV.to_bits(), (FRAC_PI_4 * 0.5).tan().to_bits());
}

#[cfg(kani)]
mod proofs {
    use glam::Vec2;

    use super::{
        CameraRig, MANUAL_TILT_MAX_RAD, TILT_FAR, TILT_NEAR, clamp_manual_tilt, pan_clamped,
        view_pan,
    };

    fn any_within(low: f32, high: f32) -> f32 {
        let v: f32 = kani::any();
        kani::assume(v.is_finite() && (low..=high).contains(&v));
        v
    }

    fn any_vec2(low: f32, high: f32) -> Vec2 {
        Vec2::new(any_within(low, high), any_within(low, high))
    }

    fn zoomed(zoom: f32) -> CameraRig {
        CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.0,
            zoom,
        }
    }

    fn assert_pan_stays_in(focus: Vec2, ahead: Vec2, by: Vec2, bounds: [Vec2; 2]) {
        let [min, hi] = [bounds[0], bounds[1].max(bounds[0])];
        let next = pan_clamped(focus, ahead, by, bounds);
        kani::assert(
            next.x.is_finite() && next.y.is_finite(),
            "panned focus is finite",
        );
        kani::assert(
            (min.x..=hi.x).contains(&next.x) && (min.y..=hi.y).contains(&next.y),
            "panned focus stays within [min, max.max(min)]",
        );
    }

    fn assert_still(focus: Vec2, ahead: Vec2, by: Vec2, bounds: [Vec2; 2]) {
        let [min, hi] = [bounds[0], bounds[1].max(bounds[0])];
        if (min.x..=hi.x).contains(&focus.x) && (min.y..=hi.y).contains(&focus.y) {
            let still = pan_clamped(focus, ahead, by, bounds);
            kani::assert(still == focus, "zero pan preserves in-bounds focus");
        }
    }

    #[kani::proof]
    fn camera_zoom_and_tilt_bounds() {
        let z = any_within(-1e6, 1e6);
        let by = any_within(-1e6, 1e6);

        let mut rig = zoomed(z);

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

        let (near, far) = (zoomed(0.0), zoomed(1.0));
        kani::assert(near.tilt() == min_tilt, "zoom 0 gives TILT_NEAR");
        kani::assert(far.tilt() == max_tilt, "zoom 1 gives TILT_FAR");
    }

    #[kani::proof]
    fn camera_pan_stays_on_map() {
        let focus = any_vec2(0.0, 4096.0);
        let ahead = any_vec2(-1.0, 1.0);
        let by = any_vec2(-1e4, 1e4);
        let bounds = [Vec2::ZERO, any_vec2(0.0, 4096.0)];
        assert_pan_stays_in(focus, ahead, by, bounds);
        assert_still(focus, ahead, Vec2::ZERO, bounds);
    }

    #[kani::proof]
    fn manual_orbit_tilt_bounds() {
        let tilt: f32 = kani::any();
        let clamped = clamp_manual_tilt(tilt);

        kani::assert(
            clamped.is_finite() && (0.0..=MANUAL_TILT_MAX_RAD).contains(&clamped),
            "manual tilt clamps finitely into [0 deg, 89.9 deg]",
        );
        kani::assert(
            clamped < std::f32::consts::FRAC_PI_2,
            "manual tilt stays strictly below 90 deg",
        );

        let a: f32 = kani::any();
        let b: f32 = kani::any();
        kani::assume(a.is_finite() && b.is_finite() && a <= b);
        kani::assert(
            clamp_manual_tilt(a) <= clamp_manual_tilt(b),
            "manual tilt clamping is monotonic",
        );
        if (0.0..=MANUAL_TILT_MAX_RAD).contains(&a) {
            kani::assert(
                clamp_manual_tilt(a) == a,
                "in-range manual tilt is preserved exactly",
            );
        }

        kani::assert(clamp_manual_tilt(0.0) == 0.0, "0 deg is exact lower bound");
        kani::assert(clamp_manual_tilt(-1.0) == 0.0, "negative tilt clamps to 0");
        kani::assert(
            clamp_manual_tilt(MANUAL_TILT_MAX_RAD) == MANUAL_TILT_MAX_RAD,
            "89.9 deg is exact upper bound",
        );
        kani::assert(
            clamp_manual_tilt(std::f32::consts::FRAC_PI_2) == MANUAL_TILT_MAX_RAD,
            "overhead 90 deg clamps to 89.9 deg",
        );
        kani::assert(
            clamp_manual_tilt(f32::NAN) == 0.0,
            "NaN tilt falls back to 0",
        );

        let auto_tilt = zoomed(any_within(-1e6, 1e6)).tilt();
        kani::assert(
            clamp_manual_tilt(auto_tilt) == auto_tilt,
            "automatic [35 deg, 70 deg] tilt lies inside manual [0 deg, 89.9 deg] range",
        );
    }

    #[kani::proof]
    fn orbit_pan_stays_in_signed_bounds() {
        let focus = any_vec2(-4096.0, 4096.0);
        let ahead = any_vec2(-1.0, 1.0);
        let (drag, keys) = (any_vec2(-1e4, 1e4), any_vec2(-1e4, 1e4));
        let pixels = any_within(-16384.0, 16384.0);
        let sin_tilt = any_within(-1.0, 1.0);
        let distance = any_within(6.0, 360.0);
        let bounds = [any_vec2(-4096.0, 4096.0), any_vec2(-4096.0, 4096.0)];
        let by = |drag, keys| view_pan(drag, keys, pixels, sin_tilt) * distance;
        assert_pan_stays_in(focus, ahead, by(drag, keys), bounds);
        assert_still(focus, ahead, by(Vec2::ZERO, Vec2::ZERO), bounds);
    }
}

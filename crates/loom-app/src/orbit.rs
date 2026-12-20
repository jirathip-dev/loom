use std::f32::consts::FRAC_PI_4;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Vec2, Vec3};
use loom_render::Eye;

use super::CameraRig;

const MANUAL_TILT_MIN_RAD: f32 = 0.0;
const MANUAL_TILT_MAX_RAD: f32 = 89.9_f32.to_radians();
const TAN_HALF_FOV: f32 = 0.414_213_57;
const MIN_PAN_SIN_TILT: f32 = 0.1;

fn clamp_manual_tilt(tilt: f32) -> f32 {
    if tilt.is_nan() {
        MANUAL_TILT_MIN_RAD
    } else {
        tilt.clamp(MANUAL_TILT_MIN_RAD, MANUAL_TILT_MAX_RAD)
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

#[derive(Clone, Copy)]
struct PanStep {
    focus: Vec2,
    ahead: Vec2,
    drag: Vec2,
    keys: Vec2,
    pixels: f32,
    sin_tilt: f32,
    distance: f32,
    bounds: [Vec2; 2],
}

fn pan_view_step(step: PanStep) -> Vec2 {
    let [min, max] = step.bounds;
    if !min.is_finite() || !max.is_finite() {
        return step.focus;
    }
    let scale = 2.0 * TAN_HALF_FOV / step.pixels.max(1.0);
    let offset = Vec2::new(
        -step.drag.x,
        step.drag.y / step.sin_tilt.max(MIN_PAN_SIN_TILT),
    ) * scale;
    let by = (step.keys + offset) * step.distance;
    let hi = max.max(min);
    let right = Vec2::new(-step.ahead.y, step.ahead.x);
    let next = step.focus + right * by.x + step.ahead * by.y;
    Vec2::new(
        clamp_finite(next.x, step.focus.x, min.x, hi.x),
        clamp_finite(next.y, step.focus.y, min.y, hi.y),
    )
}

impl CameraRig {
    /// Looks down at the focus at a manual angle clamped to 0..=89.9 degrees, independently of zoom.
    #[must_use]
    pub fn eye_at_tilt(&self, height: f32, aspect: f32, tilt: f32) -> Eye {
        let tilt = clamp_manual_tilt(tilt);
        let distance = self.distance();
        let target = Vec3::new(self.focus.x, height, self.focus.y);
        let flat = Vec2::from_angle(self.yaw);
        let back = Vec3::new(tilt.cos() * flat.x, tilt.sin(), tilt.cos() * flat.y);
        Eye {
            view: look_at_mat4(target + back * distance, target, Vec3::Y),
            proj: directx::perspective(FRAC_PI_4, aspect, distance / 50.0, distance * 20.0),
        }
    }

    /// Pans by a screen drag in pixels and a directional displacement in view distances inside signed `[min, max]` bounds.
    pub fn pan_view(&mut self, drag: Vec2, keys: Vec2, pixels: f32, tilt: f32, bounds: [Vec2; 2]) {
        let sin_tilt = clamp_manual_tilt(tilt).sin();
        self.focus = pan_view_step(PanStep {
            focus: self.focus,
            ahead: -Vec2::from_angle(self.yaw),
            drag,
            keys,
            pixels,
            sin_tilt,
            distance: self.distance(),
            bounds,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tan_half_fov_matches_frustum_half_angle() {
        assert_eq!(TAN_HALF_FOV.to_bits(), (FRAC_PI_4 * 0.5).tan().to_bits());
    }

    #[test]
    fn manual_tilt_preserves_zoom_and_stays_finite_overhead() {
        let rig = CameraRig {
            focus: Vec2::ZERO,
            zoom: 0.4,
            yaw: 0.0,
        };
        let overhead = rig.eye_at_tilt(0.0, 1.0, std::f32::consts::FRAC_PI_2);
        assert!(overhead.view.is_finite());
        assert_eq!(overhead.proj, rig.eye(0.0, 1.0).proj);
        let position = overhead.view.inverse().transform_point3(Vec3::ZERO);
        assert!((position.y - rig.distance()).abs() < 0.001);
    }

    #[test]
    fn drag_respects_camera_axes_and_signed_bounds() {
        let mut rig = CameraRig {
            focus: Vec2::ZERO,
            yaw: std::f32::consts::FRAC_PI_2,
            zoom: 0.5,
        };
        let bounds = [Vec2::splat(-10.0), Vec2::splat(10.0)];
        rig.pan_view(Vec2::X * 50.0, Vec2::ZERO, 800.0, 1.0, bounds);
        assert!(rig.focus.x < 0.0 && rig.focus.y.abs() < 0.001);
        rig.pan_view(Vec2::ZERO, Vec2::Y, 800.0, 1.0, bounds);
        assert_eq!(rig.focus.y, -10.0);
    }
}

#[cfg(kani)]
mod proofs {
    use glam::Vec2;

    use super::{
        CameraRig, MANUAL_TILT_MAX_RAD, MANUAL_TILT_MIN_RAD, PanStep, clamp_manual_tilt,
        pan_view_step,
    };

    #[kani::proof]
    fn manual_orbit_tilt_bounds() {
        let tilt: f32 = kani::any();
        let clamped = clamp_manual_tilt(tilt);

        kani::assert(
            clamped.is_finite() && (MANUAL_TILT_MIN_RAD..=MANUAL_TILT_MAX_RAD).contains(&clamped),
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
        if (MANUAL_TILT_MIN_RAD..=MANUAL_TILT_MAX_RAD).contains(&a) {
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

        let z: f32 = kani::any();
        kani::assume(z.is_finite() && z.abs() <= 1e6);
        let rig = CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.0,
            zoom: z,
        };
        let auto_tilt = rig.tilt();
        kani::assert(
            clamp_manual_tilt(auto_tilt) == auto_tilt,
            "automatic [35 deg, 70 deg] tilt lies inside manual [0 deg, 89.9 deg] range",
        );
    }

    #[kani::proof]
    fn orbit_pan_stays_in_signed_bounds() {
        let fx: f32 = kani::any();
        let fy: f32 = kani::any();
        let ax: f32 = kani::any();
        let ay: f32 = kani::any();
        let dx: f32 = kani::any();
        let dy: f32 = kani::any();
        let kx: f32 = kani::any();
        let ky: f32 = kani::any();
        let pixels: f32 = kani::any();
        let sin_tilt: f32 = kani::any();
        let distance: f32 = kani::any();
        let min_x: f32 = kani::any();
        let min_y: f32 = kani::any();
        let max_x: f32 = kani::any();
        let max_y: f32 = kani::any();

        kani::assume(fx.is_finite() && fx.abs() <= 4096.0);
        kani::assume(fy.is_finite() && fy.abs() <= 4096.0);
        kani::assume(ax.is_finite() && (-1.0..=1.0).contains(&ax));
        kani::assume(ay.is_finite() && (-1.0..=1.0).contains(&ay));
        kani::assume(dx.is_finite() && dx.abs() <= 1e4);
        kani::assume(dy.is_finite() && dy.abs() <= 1e4);
        kani::assume(kx.is_finite() && kx.abs() <= 1e4);
        kani::assume(ky.is_finite() && ky.abs() <= 1e4);
        kani::assume(pixels.is_finite() && pixels.abs() <= 16384.0);
        kani::assume(sin_tilt.is_finite() && (-1.0..=1.0).contains(&sin_tilt));
        kani::assume(distance.is_finite() && (6.0..=360.0).contains(&distance));
        kani::assume(min_x.is_finite() && min_x.abs() <= 4096.0);
        kani::assume(min_y.is_finite() && min_y.abs() <= 4096.0);
        kani::assume(max_x.is_finite() && max_x.abs() <= 4096.0);
        kani::assume(max_y.is_finite() && max_y.abs() <= 4096.0);

        let focus = Vec2::new(fx, fy);
        let ahead = Vec2::new(ax, ay);
        let bounds = [Vec2::new(min_x, min_y), Vec2::new(max_x, max_y)];
        let next = pan_view_step(PanStep {
            focus,
            ahead,
            drag: Vec2::new(dx, dy),
            keys: Vec2::new(kx, ky),
            pixels,
            sin_tilt,
            distance,
            bounds,
        });

        let hi_x = max_x.max(min_x);
        let hi_y = max_y.max(min_y);
        kani::assert(
            next.x.is_finite() && next.y.is_finite(),
            "signed pan focus is finite",
        );
        kani::assert(
            (min_x..=hi_x).contains(&next.x) && (min_y..=hi_y).contains(&next.y),
            "signed pan focus stays within [min, max.max(min)]",
        );

        if (min_x..=hi_x).contains(&fx) && (min_y..=hi_y).contains(&fy) {
            let still = pan_view_step(PanStep {
                focus,
                ahead,
                drag: Vec2::ZERO,
                keys: Vec2::ZERO,
                pixels,
                sin_tilt,
                distance,
                bounds,
            });
            kani::assert(still == focus, "zero pan preserves in-bounds focus");
        }
    }
}

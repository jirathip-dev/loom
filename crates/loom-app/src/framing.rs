use super::CameraRig;
use glam::{Vec2, Vec3};
use std::f32::consts::FRAC_PI_4;

impl CameraRig {
    /// Frame a sphere at the current yaw, returning the focus height or None if it cannot fit.
    pub fn frame_sphere(&mut self, centre: Vec3, radius: f32, aspect: f32) -> Option<f32> {
        if !centre.is_finite()
            || !radius.is_finite()
            || radius <= 0.0
            || !aspect.is_finite()
            || aspect <= 0.0
        {
            return None;
        }
        let tan_half_y = (FRAC_PI_4 * 0.5).tan();
        if !(tan_half_y * aspect).recip().is_finite() {
            return None;
        }
        let near = Self { zoom: 0.0, ..*self }.distance();
        let far = Self { zoom: 1.0, ..*self }.distance();
        let half = (tan_half_y * aspect.min(1.0)).atan();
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
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    fn sphere_ndc_extents(rig: &CameraRig, centre: Vec3, radius: f32, aspect: f32) -> (f32, f32) {
        let eye = rig.eye(centre.y, aspect);
        let vp = eye.proj * eye.view;
        let mut max_x = 0.0_f32;
        let mut max_y = 0.0_f32;
        for lat in 0..=24_u16 {
            let theta = PI * f32::from(lat) / 24.0;
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            for lon in 0..48_u16 {
                let phi = TAU * f32::from(lon) / 48.0;
                let offset = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin()) * radius;
                let clip = vp * (centre + offset).extend(1.0);
                assert!(clip.w > 0.0, "sphere point clipped behind camera");
                let ndc = clip.truncate() / clip.w;
                assert!(ndc.is_finite());
                assert!(
                    ndc.x.abs() <= 1.001 && ndc.y.abs() <= 1.001,
                    "sphere escaped frustum: {ndc} at aspect {aspect}"
                );
                assert!(
                    (0.0..=1.0).contains(&ndc.z),
                    "sphere clipped depth: {} at aspect {aspect}",
                    ndc.z
                );
                max_x = max_x.max(ndc.x.abs());
                max_y = max_y.max(ndc.y.abs());
            }
        }
        (max_x, max_y)
    }

    #[test]
    fn actual_sphere_fits_across_aspect_ratios_and_yaws() {
        for centre in [Vec3::Y, Vec3::new(12.5, 4.0, -8.25)] {
            for yaw in [0.0_f32, 1.0, -2.3] {
                let mut square_distance = 0.0_f32;
                let mut narrow_distance = 0.0_f32;
                for aspect in [0.4_f32, 0.5, 0.75, 1.0, 16.0 / 9.0, 2.5] {
                    let mut rig = CameraRig {
                        focus: Vec2::new(-50.0, 30.0),
                        yaw,
                        zoom: 0.9,
                    };
                    let height = rig.frame_sphere(centre, 10.0, aspect);
                    assert_eq!(height, Some(centre.y));
                    assert_eq!(rig.focus, Vec2::new(centre.x, centre.z));
                    assert_eq!(rig.yaw.to_bits(), yaw.to_bits());
                    assert!((0.0..=1.0).contains(&rig.zoom));
                    let (max_x, max_y) = sphere_ndc_extents(&rig, centre, 10.0, aspect);
                    if aspect < 1.0 {
                        assert!(max_x > 0.985, "narrow aspect {aspect} max_x={max_x}");
                        if (aspect - 0.5).abs() < 1e-6 {
                            narrow_distance = rig.distance();
                        }
                    } else {
                        assert!(max_y > 0.985, "wide aspect {aspect} max_y={max_y}");
                        if (aspect - 1.0).abs() < 1e-6 {
                            square_distance = rig.distance();
                        } else {
                            assert!((rig.distance() - square_distance).abs() < 1e-4);
                        }
                    }
                }
                assert!(narrow_distance > square_distance);
            }
        }
    }

    #[test]
    fn zoom_limits_clamp_near_and_fit_far_boundary() {
        let mut near_rig = CameraRig {
            focus: Vec2::ZERO,
            yaw: 0.7,
            zoom: 0.8,
        };
        for radius in [0.01_f32, 0.5] {
            assert_eq!(
                near_rig.frame_sphere(Vec3::new(3.0, 2.0, -4.0), radius, 1.0),
                Some(2.0)
            );
            assert_eq!(near_rig.zoom.to_bits(), 0.0_f32.to_bits());
            let (max_x, max_y) =
                sphere_ndc_extents(&near_rig, Vec3::new(3.0, 2.0, -4.0), radius, 1.0);
            assert!(max_x < 0.5 && max_y < 0.5);
        }

        for (aspect, radius) in [(1.0_f32, 137.0_f32), (0.5, 72.5)] {
            let mut far_rig = CameraRig {
                focus: Vec2::ZERO,
                yaw: -0.4,
                zoom: 0.0,
            };
            assert_eq!(far_rig.frame_sphere(Vec3::ZERO, radius, aspect), Some(0.0));
            assert!((0.99..=1.0).contains(&far_rig.zoom));
            let _ = sphere_ndc_extents(&far_rig, Vec3::ZERO, radius, aspect);
        }
    }

    #[test]
    fn impossible_framing_returns_none_without_mutating_rig() {
        let initial = CameraRig {
            focus: Vec2::new(5.0, -3.0),
            yaw: 1.25,
            zoom: 0.42,
        };
        for (radius, aspect) in [
            (140.0_f32, 1.0_f32),
            (500.0, 16.0 / 9.0),
            (1.0, 1e-6),
            (1e-39, 1e-40),
        ] {
            let mut rig = initial;
            assert!(rig.frame_sphere(Vec3::Y, radius, aspect).is_none());
            assert_eq!(rig, initial);
        }

        let mut wide = initial;
        assert_eq!(wide.frame_sphere(Vec3::Y, 80.0, 1.0), Some(1.0));
        let before_narrow = wide;
        assert!(wide.frame_sphere(Vec3::Y, 80.0, 0.5).is_none());
        assert_eq!(wide, before_narrow);
    }

    #[test]
    fn invalid_inputs_return_none_without_mutating_rig() {
        let initial = CameraRig {
            focus: Vec2::new(2.0, 9.0),
            yaw: -0.8,
            zoom: 0.3,
        };
        for centre in [
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
        ] {
            let mut rig = initial;
            assert!(rig.frame_sphere(centre, 5.0, 1.0).is_none());
            assert_eq!(rig, initial);
        }
        for radius in [0.0, -0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut rig = initial;
            assert!(rig.frame_sphere(Vec3::Y, radius, 1.0).is_none());
            assert_eq!(rig, initial);
        }
        for aspect in [0.0, -0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut rig = initial;
            assert!(rig.frame_sphere(Vec3::Y, 5.0, aspect).is_none());
            assert_eq!(rig, initial);
        }
    }

    #[test]
    fn transition_crosses_yaw_seam_and_handles_edges() {
        let a = CameraRig {
            focus: Vec2::ZERO,
            yaw: 3.1,
            zoom: 0.0,
        };
        let b = CameraRig {
            focus: Vec2::ONE,
            yaw: -3.1,
            zoom: 1.0,
        };
        for p in [-1.0, 0.0, f32::NAN, f32::NEG_INFINITY] {
            assert_eq!(a.transition(b, p), a);
        }
        for p in [1.0, 2.5, f32::INFINITY] {
            assert_eq!(a.transition(b, p), b);
        }
        let mid = a.transition(b, 0.5);
        assert!(mid.yaw.cos() < -0.999);
        assert_eq!(mid.focus, Vec2::splat(0.5));
        assert_eq!(mid.zoom, 0.5);
        let reverse_mid = b.transition(a, 0.5);
        assert!(reverse_mid.yaw.cos() < -0.999);
        let wrapped = CameraRig {
            yaw: 3.1 + 4.0 * TAU,
            ..a
        }
        .transition(b, 0.5);
        assert!(wrapped.yaw.cos() < -0.999);
        assert!((wrapped.yaw - (3.1 + 4.0 * TAU)).abs() < 0.1);
        let huge = CameraRig {
            yaw: -f32::MAX,
            ..a
        }
        .transition(CameraRig { yaw: f32::MAX, ..b }, 0.5);
        assert!(huge.yaw.is_finite());
    }
}

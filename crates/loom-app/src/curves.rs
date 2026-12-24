use std::f32::consts::{FRAC_PI_2, PI};

fn is_sine(angle: f32, sine: f32) -> bool {
    if angle.is_finite() {
        (-1.0..=1.0).contains(&sine) && !(angle > 0.0 && angle <= FRAC_PI_2 && sine <= 0.0)
    } else {
        sine.is_nan()
    }
}

fn is_cosine(angle: f32, cosine: f32) -> bool {
    if angle.is_finite() {
        (-1.0..=1.0).contains(&cosine)
    } else {
        cosine.is_nan()
    }
}

fn is_turn(y: f32, x: f32, turn: f32) -> bool {
    if y.is_nan() || x.is_nan() {
        turn.is_nan()
    } else {
        (-PI..=PI).contains(&turn)
    }
}

fn is_arc_tangent(slope: f32, angle: f32) -> bool {
    slope.is_nan() || slope <= 0.0 || (angle > 0.0 && angle <= FRAC_PI_2)
}

fn is_log(x: f32, log: f32) -> bool {
    !(x >= 1.0 && x.is_finite()) || ((0.0..=89.0).contains(&log) && (x < 2.0 || log > 0.5))
}

fn is_power(base: f32, share: f32, power: f32) -> bool {
    !(base >= 1.0 && base.is_finite() && (0.0..=1.0).contains(&share))
        || (1.0..=base).contains(&power)
}

#[cfg(test)]
#[test]
fn the_platforms_curves_keep_the_contracts_the_proofs_assume() {
    let mut values = vec![
        0.0,
        f32::MAX,
        f32::INFINITY,
        f32::NAN,
        PI,
        FRAC_PI_2,
        1.0,
        2.0,
    ];
    values.extend((0..=u32::MAX >> 1).step_by(1 << 21).map(f32::from_bits));
    values.extend(values.clone().iter().map(|v| -v));
    for &x in &values {
        assert!(is_sine(x, x.sin()), "sin {x}");
        assert!(is_cosine(x, x.cos()), "cos {x}");
        assert!(is_arc_tangent(x, x.atan()), "atan {x}");
        assert!(is_log(x, x.ln()), "ln {x}");
        for &y in &values {
            assert!(is_turn(y, x, y.atan2(x)), "atan2 {y} {x}");
        }
    }
    for step in 0..=u16::MAX {
        let share = f32::from(step) / f32::from(u16::MAX);
        for base in [1.0_f32, 1.000_000_1, 2.0, 60.0, 1e6, f32::MAX] {
            assert!(is_power(base, share, base.powf(share)), "{base} to {share}");
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{PI, is_arc_tangent, is_cosine, is_log, is_power, is_sine, is_turn};
    use crate::CameraRig;
    use glam::{Vec2, Vec3};

    fn any_where(holds: impl Fn(f32) -> bool) -> f32 {
        let value = kani::any();
        kani::assume(holds(value));
        value
    }

    fn any_sine(angle: f32) -> f32 {
        any_where(|sine| is_sine(angle, sine))
    }

    fn any_cosine(angle: f32) -> f32 {
        any_where(|cosine| is_cosine(angle, cosine))
    }

    fn any_turn(y: f32, x: f32) -> f32 {
        any_where(|turn| is_turn(y, x, turn))
    }

    fn any_arc_tangent(slope: f32) -> f32 {
        any_where(|angle| is_arc_tangent(slope, angle))
    }

    fn any_log(x: f32) -> f32 {
        any_where(|log| is_log(x, log))
    }

    fn any_power(base: f32, share: f32) -> f32 {
        any_where(|power| is_power(base, share, power))
    }

    fn rig(yaw: f32, zoom: f32) -> CameraRig {
        CameraRig {
            focus: Vec2::ZERO,
            yaw,
            zoom,
        }
    }

    #[kani::proof]
    #[kani::stub(f32::sin, any_sine)]
    #[kani::stub(f32::cos, any_cosine)]
    #[kani::stub(f32::atan2, any_turn)]
    fn easing_never_turns_more_than_half_a_circle() {
        let end = any_where(f32::is_finite);
        let progress = f32::from(kani::any::<u8>()) / 256.0;
        let out = rig(0.0, 0.0).transition(rig(end, 0.0), progress);
        assert!(out.yaw.abs() <= PI);
    }

    #[kani::proof]
    #[kani::stub(f32::powf, any_power)]
    fn the_camera_is_always_between_its_nearest_and_its_farthest() {
        let zoom = any_where(|zoom| !zoom.is_nan());
        assert!((6.0..=360.0).contains(&rig(0.0, zoom).distance()));
    }

    #[kani::proof]
    #[kani::stub(f32::atan, any_arc_tangent)]
    #[kani::stub(f32::sin, any_sine)]
    #[kani::stub(f32::ln, any_log)]
    fn a_framed_sphere_leaves_a_zoom_the_camera_has() {
        let before = rig(1.0, 0.5);
        let mut framed = before;
        let centre = Vec3::new(kani::any(), kani::any(), kani::any());
        match framed.frame_sphere(centre, kani::any(), kani::any()) {
            Some(height) => {
                assert!(height == centre.y);
                assert!(framed.focus == Vec2::new(centre.x, centre.z));
                assert!((0.0..=1.0).contains(&framed.zoom));
                assert!(framed.yaw == before.yaw);
            }
            None => assert!(framed == before),
        }
    }
}

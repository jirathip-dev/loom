use glam::Vec3;

const SQUARES_FIT: std::ops::RangeInclusive<f32> = 1e-18..=1e18;
const LEAST_LONGEST_SIDE: f32 = 0.577;

fn is_direction(v: Vec3, direction: Option<Vec3>) -> bool {
    let side = |v: Vec3| v.x.abs().max(v.y.abs()).max(v.z.abs());
    let Some(d) = direction else {
        return v.is_nan() || !SQUARES_FIT.contains(&side(v));
    };
    let along = |v: f32, d: f32| if v < 0.0 { d <= 0.0 } else { d >= 0.0 };
    let forward = along(v.x, d.x) && along(v.y, d.y) && along(v.z, d.z);
    !v.is_nan() && v != Vec3::ZERO && d.is_finite() && forward && {
        let longest = if SQUARES_FIT.contains(&side(v)) {
            LEAST_LONGEST_SIDE..=1.000_001
        } else {
            0.0..=f32::MAX
        };
        longest.contains(&side(d))
    }
}

#[cfg(test)]
#[test]
fn glams_normal_keeps_the_contract_the_proofs_assume() {
    let mut sides = vec![0.0, f32::from_bits(1), f32::MAX, f32::INFINITY, f32::NAN];
    for exponent in -45..=38 {
        for lead in [1.0_f32, 9.999_999] {
            sides.push(lead * 10.0_f32.powi(exponent));
        }
    }
    for &x in &sides {
        for &y in &sides {
            for &z in &sides {
                let v = Vec3::new(x, -y, z);
                let direction = v.try_normalize();
                assert!(is_direction(v, direction), "{v} points {direction:?}");
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::is_direction;
    use crate::{Eye, Ray};
    use glam::{Mat4, Vec2, Vec3, Vec4};

    fn any_direction(v: Vec3) -> Option<Vec3> {
        let d = Vec3::new(kani::any(), kani::any(), kani::any());
        let direction = kani::any::<bool>().then_some(d);
        kani::assume(is_direction(v, direction));
        direction
    }

    #[kani::proof]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec3::try_normalize, any_direction)]
    fn a_ray_starts_at_its_near_point_and_its_direction_is_never_over_one() {
        let side = || {
            let value: f32 = kani::any();
            kani::assume(value.abs() <= 1e17);
            value
        };
        let near = Vec3::new(side(), side(), side());
        let far = Vec3::new(side(), side(), side());
        let gap = far - near;
        match Ray::between(near, far) {
            Some(ray) => {
                assert!(ray.from == near && near != far);
                if gap.abs().max_element() >= 1e-18 {
                    assert!(ray.along.abs().max_element() <= 1.000_001);
                }
            }
            None => assert!(gap.abs().max_element() < 1e-18),
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec3::try_normalize, any_direction)]
    fn every_pixel_of_a_screen_has_a_ray_that_looks_forward() {
        let eye = Eye {
            view: Mat4::IDENTITY,
            proj: Mat4::from_cols(
                Vec4::X,
                Vec4::Y,
                Vec4::new(0.0, 0.0, -2.0, -1.0),
                Vec4::Z * -2.0,
            ),
        };
        let pixel = Vec2::new(kani::any::<u8>().into(), kani::any::<u8>().into());
        let ray = Ray::from_screen(&eye, pixel, Vec2::splat(256.0));
        let ray = ray.expect("a pixel on the screen has a ray");
        assert!(ray.from.is_finite());
        assert!(ray.along.z <= 0.0);
        assert!(ray.along.abs().max_element() <= 1.000_001);
    }
}

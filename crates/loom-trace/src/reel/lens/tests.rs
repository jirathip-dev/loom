use super::sight;
use crate::take::FARTHEST;
use loom_film::Camera;
use loom_render::{Eye, Mat4, Vec3};

const SHAPE: f32 = 1.5;

fn close(got: f32, wanted: f32, by: f32, what: &str) {
    assert!((got - wanted).abs() <= by, "{what}: {got}, not {wanted}");
}

fn parallel([aside, slant]: [f32; 2]) -> Mat4 {
    let (near, far) = (-2.0, 60.0);
    let deep = 1.0 / (near - far);
    Mat4::from_cols_array_2d(&[
        [0.25, 0.0, 0.0, 0.0],
        [0.0, 0.5, slant * deep, 0.0],
        [0.0, 0.0, deep, 0.0],
        [aside, 0.0, near * deep, 1.0],
    ])
}

#[test]
fn a_camera_keeps_its_lens_wherever_it_stands() {
    for place in [0.0, 100.0, 10_000.0, -80_000.0] {
        for way in [
            Vec3::new(0.3, -0.2, -1.0),
            Vec3::Y,
            Vec3::new(-1.0, 0.1, 0.4),
        ] {
            let at = Vec3::splat(place);
            let camera = Camera::new(at, at + way * 8.0);
            let own = sight(&camera.eye(SHAPE));
            let what = format!("{way} from {place}");
            let tall = (camera.view / 2.0).tan();
            assert!(!own.skewed && !own.lens.parallel, "{what}");
            close(own.lens.near, 0.1, 1e-5, &what);
            close(own.lens.far, 1000.0, 1.5, &what);
            close(own.lens.tall, tall, 1e-6, &what);
            close(own.wide, tall * SHAPE, 1e-6, &what);
            let ulp = f32::EPSILON * place.abs().max(1.0) * 4.0;
            let off = Vec3::from_array(own.lens.at) - at;
            close(off.length(), 0.0, ulp, &what);
            let ahead = Vec3::from_array(own.lens.ahead).dot((camera.target - at).normalize());
            close(ahead, 1.0, 1e-6, &what);
        }
    }
}

#[test]
fn a_parallel_eye_keeps_its_lens_wherever_it_stands() {
    let view = Camera::new(Vec3::splat(1e4), Vec3::ZERO).eye(SHAPE).view;
    for view in [Mat4::IDENTITY, view] {
        let proj = parallel([0.0; 2]);
        let own = sight(&Eye { view, proj });
        assert!(own.lens.parallel && !own.skewed);
        close(own.lens.near, -2.0, 1e-4, "near");
        close(own.lens.far, 60.0, 1e-3, "far");
        close(own.lens.tall, 2.0, 1e-5, "tall");
        close(own.wide, 4.0, 1e-5, "wide");
    }
}

#[test]
fn a_projection_with_no_end_sees_as_far_as_there_is() {
    let mut eye = Camera::new(Vec3::ZERO, Vec3::NEG_Z).eye(SHAPE);
    (eye.proj.z_axis.z, eye.proj.w_axis.z) = (-1.0, -0.1);
    let own = sight(&eye);
    assert!(!own.skewed);
    close(own.lens.far, FARTHEST, 0.0, "far");
}

#[test]
fn an_eye_that_no_lens_is_like_is_skewed() {
    let plain = Camera::new(Vec3::ONE, Vec3::ZERO).eye(SHAPE);
    let proj = |change: fn(&mut Mat4)| {
        let mut proj = plain.proj;
        change(&mut proj);
        proj
    };
    assert!(!sight(&plain).skewed);
    for (what, proj) in [
        ("its middle aside", proj(|own| own.z_axis.x += 0.2)),
        ("leaning", proj(|own| own.y_axis.x += 0.2)),
        ("upside down", proj(|own| own.y_axis.y *= -1.0)),
        ("from beside the eye", proj(|own| own.w_axis.x += 0.2)),
        ("a slanted end", proj(|own| own.y_axis.z += 0.2)),
        ("nowhere", proj(|own| own.x_axis.x = f32::NAN)),
        ("parallel, aside", parallel([0.2, 0.0])),
        ("parallel, a slanted end", parallel([0.0, 0.2])),
    ] {
        assert!(sight(&Eye { proj, ..plain }).skewed, "{what}");
    }
}

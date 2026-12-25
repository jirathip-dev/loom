use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{Eye, Mat4, Vec3};

fn eye() -> Eye {
    Eye {
        view: look_at_mat4(Vec3::new(2.0, 3.0, 9.0), Vec3::new(1.0, 1.0, 0.0), Vec3::Y),
        proj: directx::perspective(0.9, 1.6, 0.1, 60.0),
    }
}

fn shows(eye: &Eye, at: Vec3) -> bool {
    let clip = eye.proj * eye.view * at.extend(1.0);
    clip.x.abs() <= clip.w && clip.y.abs() <= clip.w && (0.0..=clip.w).contains(&clip.z)
}

#[test]
fn a_point_is_seen_exactly_when_it_shows() {
    let (mut seen, mut hidden) = (0, 0);
    for i in 0..8_000_u16 {
        let along = |step: u16, span: f32| (f32::from(i / step % 20) / 19.0 - 0.5) * span;
        let at = Vec3::new(along(1, 40.0), along(20, 30.0), along(400, 180.0));
        let want = shows(&eye(), at);
        assert_eq!(eye().sees(at, 0.0), want, "{at}");
        if want { seen += 1 } else { hidden += 1 }
    }
    assert!(seen > 100 && hidden > 100, "{seen} {hidden}");
}

#[test]
fn a_ball_that_reaches_into_view_is_seen() {
    let eye = eye();
    let outside = Vec3::new(1.0, 1.0, 12.0);
    assert!(!eye.sees(outside, 0.5));
    assert!(eye.sees(outside, 4.0));
    let [cube, broken] = [Mat4::IDENTITY, Mat4::NAN].map(|view| Eye { view, proj: view });
    assert!(cube.sees(Vec3::new(2.0, 0.0, 0.5), 1.0), "it touches");
    assert!(broken.sees(Vec3::ZERO, 1.0));
    assert!(eye.sees(Vec3::splat(f32::NAN), 1.0));
}

#[test]
fn a_ball_with_a_broken_number_is_seen() {
    let eye = eye();
    let outside = Vec3::new(1.0, 1.0, 12.0);
    for broken in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(eye.sees(outside, broken), "{broken}");
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let centre = Vec3::select(axis.cmpgt(Vec3::ZERO), Vec3::splat(broken), outside);
            assert!(eye.sees(centre, 0.5), "{centre}");
        }
        let mut view = eye.view;
        view.w_axis.x = broken;
        assert!(Eye { view, ..eye }.sees(outside, 0.5), "{broken}");
    }
}

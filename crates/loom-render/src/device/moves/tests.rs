use super::{Reach, SameKind, Stood, farthest};
use crate::device::face::Ball;
use crate::scene::BLINK_REACH;
use crate::{Eye, Instance};
use glam::{Mat4, Vec3};

fn at(x: f32) -> Instance {
    Instance::new(Mat4::from_translation(Vec3::X * x), [1.0; 4])
}

fn ball(x: f32, radius: f32) -> Ball {
    Ball {
        centre: Vec3::X * x,
        radius,
        top: 0.0,
    }
}

fn found(was: &[f32], radius: f32, nth: usize, now: f32) -> Option<usize> {
    let last = Stood {
        placed: was.iter().map(|x| at(*x)).collect(),
        balls: was.iter().map(|x| ball(*x, radius)).collect(),
        ..Stood::default()
    };
    let mut kin = SameKind {
        was: (0..was.len()).collect(),
        places: None,
    };
    kin.find(&last, nth, &at(now), &ball(now, radius))
}

#[test]
fn an_instance_is_found_where_it_was_in_the_list_or_near_there() {
    let row: Vec<f32> = (0..40_u8).map(f32::from).collect();
    assert_eq!(found(&[5.0, 5.0], 0.1, 1, 5.0), Some(1), "two in one place");
    assert_eq!(found(&row, 0.3, 7, 7.2), Some(7), "it moved");
    assert_eq!(found(&row, 0.3, 7, 8.2), Some(8), "one before it is gone");
    assert_eq!(found(&row, 0.3, 7, 6.2), Some(6), "one before it is new");
    assert_eq!(found(&row, 0.3, 0, 39.0), Some(39), "a still one");
    assert_eq!(found(&row, 0.1, 7, 7.5), None, "past its own width");
    assert_eq!(found(&row, 0.25, 7, 7.5), Some(7), "just its own width");
    assert_eq!(
        found(&row, 90.0, 20, 0.5),
        Some(12),
        "the first listed about"
    );
    assert_eq!(found(&row, 90.0, 20, 38.5), Some(28), "and the last");
    assert_eq!(found(&row, 90.0, 50, 38.5), None, "nothing about there");
    assert_eq!(found(&[], 1.0, 0, 0.0), None);
}

#[test]
fn how_far_an_instance_went_counts_its_place_its_lean_and_its_blink() {
    let still = at(0.0);
    let scaled = |by: f32| Instance::new(Mat4::from_scale(Vec3::splat(by)), [1.0; 4]);
    let leant = |wobble: f32, sway: f32| Instance {
        wobble,
        sway,
        ..still
    };
    let blinks = Instance {
        blink: 1.0,
        ..still
    };
    let swayed = Instance {
        sway: 0.1,
        ..scaled(3.0)
    };
    for (what, now, was, want) in [
        ("still", still, still, 0.0),
        ("across", at(3.0), still, 3.0),
        ("grown", scaled(1.5), still, 1.0),
        ("leaning", leant(0.0, 0.1), still, 0.4),
        (
            "leaning the other way",
            leant(0.0, 0.1),
            leant(std::f32::consts::PI, 0.1),
            0.8,
        ),
        ("a large one leaning", swayed, scaled(3.0), 1.2),
        (
            "grown as it leant",
            Instance {
                sway: 0.1,
                ..scaled(2.0)
            },
            leant(0.0, 0.1),
            2.4,
        ),
        ("blinking", blinks, still, BLINK_REACH),
        ("opening", still, blinks, BLINK_REACH),
    ] {
        let by = farthest(&now, &was, 2.0);
        assert!((by - want).abs() < 1e-5, "{what}: {by}, not {want}");
    }
}

#[test]
fn a_move_shows_from_a_thirty_second_of_a_pixel_at_its_nearest() {
    let proj = glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.1, 100.0);
    let view = Mat4::from_translation(Vec3::Z * -10.0);
    let reach = Reach::new(&Eye { view, proj }, 200);
    let pixel = |far: f32| 2.0 * 0.5_f32.tan() * far / 200.0;
    for (radius, far) in [(0.0, 10.0), (4.0, 6.0)] {
        let shows = |by: f32| reach.shows(by * pixel(far) / 32.0, &ball(0.0, radius));
        assert!(!shows(0.0) && !shows(0.98) && shows(1.02), "{radius}");
    }
    assert!(reach.shows(1e-3, &ball(0.0, 50.0)), "around the eye");
    assert!(!reach.shows(0.0, &ball(0.0, 50.0)));
    assert!(!reach.shows(f32::NAN, &ball(0.0, 1.0)));
}

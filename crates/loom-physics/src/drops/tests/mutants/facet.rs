use crate::drops::facet::{Seen, entered, front, near, seen};
use glam::Vec3;

fn plate(high: f32, aside: f32) -> [Vec3; 3] {
    let at = |x: f32, z: f32| Vec3::new(x - aside, high, z - aside);
    [at(0.0, 0.0), at(0.0, 4.0), at(4.0, 0.0)]
}

#[test]
fn a_point_goes_in_through_the_front_only_and_where_that_is() {
    let down = Vec3::NEG_Y * 2.0;
    for (high, aside, by, right) in [
        (-1.0, 1.0, down, Some(0.5)),
        (-2.0, 1.0, down, Some(1.0)),
        (-0.5, 1.0, down, Some(0.25)),
        (-2.5, 1.0, down, None),
        (-1.0, 1.0, -down, None),
        (1.0, 1.0, -down, None),
        (1.0, 1.0, down, None),
        (0.0, 1.0, down, Some(0.0)),
        (1e-5, 1.0, down, Some(0.0)),
        (1.1e-5, 1.0, down, None),
        (-1.0, 1.0, Vec3::X, None),
        (0.0, 1.0, Vec3::X, None),
        (-1.0, 3.0, down, None),
        (-1.0, -1.0, down, None),
        (-1.0, -1.0, Vec3::new(4.0, -2.0, 4.0), Some(0.5)),
        (-1.0, 0.0, down, Some(0.5)),
    ] {
        let told = entered(plate(high, aside), by);
        assert_eq!(told, right, "{high} {aside} {by}");
    }
}

#[test]
fn a_point_sees_what_of_a_triangle_is_nearest_and_from_which_side() {
    let all = plate(-2.0, 1.0);
    assert_eq!(front(all), Vec3::Y);
    let right = Seen {
        shares: [0.5, 0.25, 0.25],
        far: 2.0,
        way: Vec3::Y,
        before: 2.0,
    };
    assert_eq!(seen(all, near(all)), right);
    let below = plate(2.0, 1.0);
    let told = seen(below, near(below));
    assert_eq!((told.before, told.way), (-2.0, Vec3::NEG_Y));
    let on = plate(0.0, 1.0);
    let told = seen(on, near(on));
    assert_eq!((told.far, told.way), (0.0, Vec3::Y));
    assert!(told.before.is_sign_positive());
}

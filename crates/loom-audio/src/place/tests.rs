use super::*;

fn falloff(place: &Place) -> f32 {
    Listener::default().hears(Some(place)).falloff
}

fn many(x: f64, spread: f64, reach: [f32; 2]) -> Option<Place> {
    Place::of_many([x, 0.0, 0.0], spread, reach)
}

#[test]
fn the_middle_of_many_is_silent_from_where_they_are_all_past_far() {
    for (near, far) in [
        (1.0, 30.0),
        (29.0, 30.0),
        (29.95, 30.0),
        (30.0, 30.0),
        (30.0, 2.0),
    ] {
        let edge = (30.0_f64 * 30.0 - 9.0).sqrt();
        let heard = |x| falloff(&many(x, 9.0, [near, far]).unwrap());
        assert_eq!(heard(edge + 0.001), 0.0, "{near} {far}");
        assert!(heard(edge - 0.1) > 0.0, "{near} {far}");
    }
    assert_eq!(falloff(&many(0.9, 9.0, [1.0, 30.0]).unwrap()), 1.0);
}

#[test]
fn the_middle_of_many_in_one_place_is_that_place_and_a_broken_one_stays_so() {
    for (near, far) in [(1.0, 30.0), (0.0, 0.0), (2.0, f32::MAX)] {
        let Place {
            at,
            near: n,
            far: f,
        } = many(5.0, 0.0, [near, far]).unwrap();
        assert_eq!((at, n, f), ([5.0, 0.0, 0.0], near, far));
    }
    for far in [0.0, 1.0, 3.0] {
        assert!(
            many(0.0, 9.0, [0.1, far]).is_none(),
            "nothing left of {far}"
        );
    }
    assert!(many(0.0, 9.0, [0.1, 3.01]).is_some());
    for reach in [[f32::NAN, 2.0], [1.0, f32::NAN], [1.0, f32::INFINITY]] {
        assert!(!many(0.0, 9.0, reach).unwrap().valid());
    }
}

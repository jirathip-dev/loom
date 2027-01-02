use loom_solid::{Axis, Solid};

use crate::{prints, sizes};

const LOW: [f64; 3] = [1.0, 2.0, 3.0];
const HIGH: [f64; 3] = [2.0, 4.0, 6.0];

fn block() -> Solid {
    Solid::block(LOW, HIGH).unwrap()
}

#[test]
fn a_quarter_turn_goes_counter_clockwise_for_an_eye_that_the_axis_points_at() {
    for (axis, low, high) in [
        (Axis::X, [1.0, -6.0, 2.0], [2.0, -3.0, 4.0]),
        (Axis::Y, [3.0, 2.0, -2.0], [6.0, 4.0, -1.0]),
        (Axis::Z, [-4.0, 1.0, 3.0], [-2.0, 2.0, 6.0]),
    ] {
        let turned = block().turned(axis);
        assert_eq!(sizes(&turned), (6.0, [low, high]), "{axis:?}");
        prints(&turned);
        let back = turned.turned(axis).turned(axis).turned(axis);
        assert_eq!(sizes(&back), (6.0, [LOW, HIGH]));
        prints(&back);
    }
}

#[test]
fn a_mirror_shows_a_solid_from_its_outside_too() {
    for (axis, low, high) in [
        (Axis::X, [-2.0, 2.0, 3.0], [-1.0, 4.0, 6.0]),
        (Axis::Y, [1.0, -4.0, 3.0], [2.0, -2.0, 6.0]),
        (Axis::Z, [1.0, 2.0, -6.0], [2.0, 4.0, -3.0]),
    ] {
        let mirrored = block().mirrored(axis);
        assert_eq!(sizes(&mirrored), (6.0, [low, high]), "{axis:?}");
        prints(&mirrored);
    }
}

#[test]
fn a_solid_is_moved_by_what_was_asked() {
    let moved = block().moved([10.0, -20.5, 0.25]).unwrap();
    assert_eq!(
        sizes(&moved),
        (6.0, [[11.0, -18.5, 3.25], [12.0, -16.5, 6.25]])
    );
    prints(&moved);
}

#[test]
fn a_small_solid_far_away_holds_as_much_as_near_by() {
    let pin = Solid::bar([0.0; 3], [0.01, 0.02, 0.03], [0.01, 0.005], 7).unwrap();
    let far = pin.moved([1000.0, -1000.0, 1000.0]).unwrap();
    assert!((far.volume() / pin.volume() - 1.0).abs() < 1e-9);
}

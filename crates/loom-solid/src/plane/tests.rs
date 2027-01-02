use std::cmp::Ordering;

use proptest::prelude::*;

use super::{Big, Corner, MOST, Planes, cross, dot, doubt_of_sum, sure};
use crate::{
    axis::{Axis, each},
    number,
};

const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
fn corner(place: [i64; 3], over: i64) -> Corner {
    Corner::new(
        [0; 3],
        place.map(|part| Big::new(i128::from(part))),
        Big::new(i128::from(over)),
    )
}
fn near() -> impl Strategy<Value = ([i64; 3], i64)> {
    let out = prop_oneof![
        Just(0_i64),
        Just(i64::from(MOST) - 8),
        any::<bool>().prop_map(|up| if up { 4096 } else { -4096 })
    ];
    let over = prop_oneof![Just(1_i64), 1..1_000_000_000_i64];
    (
        out,
        over,
        prop::array::uniform3(-4..5_i64),
        prop::array::uniform3(-1..2_i64),
    )
        .prop_map(|(out, over, step, off)| {
            (
                each(|axis| (out + axis.of(&step)) * over + axis.of(&off)),
                over,
            )
        })
}

proptest! {
    #[test]
    fn prop_a_plane_through_three_places_tells_its_two_sides_apart(
        grid in prop::array::uniform3(prop::array::uniform3(-(MOST / 2)..MOST / 2)), small in 0..24_u32, far in any::<bool>(),
        over in 1..2000_i64, share in [-900..900_i64, -900..900_i64], off in prop::array::uniform3(-1..2_i64),
    ) {
        let by = if far { MOST / 2 } else { 0 };
        let [a, b, c] = grid.map(|place| place.map(|part| i64::from((part >> small) + by)));
        let way = |to: [i64; 3]| each(|axis| axis.of(&to) - axis.of(&a));
        let normal = cross(way(b), way(c)).map(number::narrow);
        prop_assume!(normal != [0; 3]);
        let mut planes = Planes::default();
        let side = planes.add(normal, -dot(normal, a));
        let place = each(|axis| axis.of(&a) * over + share[0] * axis.of(&way(b)) + share[1] * axis.of(&way(c)) + axis.of(&off));
        let front = planes.front(side.id, &Corner { planes: [7; 3], ..corner(place, over) });
        prop_assert_eq!(i128::from(if side.back { -front } else { front }), dot(normal, off).signum());
        prop_assert_eq!(planes.front(side.id, &Corner { planes: [7, side.id, 7], ..corner(place, over) }), 0);
    }

    #[test]
    fn prop_one_plane_has_one_number_however_it_is_written(
        normal in prop::array::uniform3(-9..10_i64), offset in -99..100_i128, by in 1..50_i64,
    ) {
        prop_assume!(normal != [0; 3]);
        let mut planes = Planes::default();
        let side = planes.add(normal, offset);
        let many = planes.add(normal.map(|part| part * by), offset * i128::from(by));
        let back = planes.add(normal.map(|part| -part * by), -offset * i128::from(by));
        prop_assert_eq!((many, back), (side, side.turned()));
        prop_assert_eq!(side.turned().turned(), side);
        prop_assert_eq!(side.back, normal.into_iter().find(|part| *part != 0).unwrap() < 0);
        let other = planes.add(normal, offset + 1);
        prop_assert_ne!(other.id, side.id);
        let kept = planes.get(side.id);
        let whole = |factor: i64| kept.normal.map(|part| part * factor) == normal && kept.offset * i128::from(factor) == offset;
        prop_assert!((-99..100).any(whole));
        prop_assert!((2..100).all(|by| kept.offset % i128::from(by) != 0 || kept.normal.iter().any(|part| part % by != 0)));
    }

    #[test]
    fn prop_corners_lie_along_an_axis_as_their_fractions_do((one, over) in near(), (other, other_over) in near()) {
        let (here, there) = (corner(one, over), corner(other, other_over));
        let order = |axis: Axis| (i128::from(axis.of(&one)) * i128::from(other_over)).cmp(&(i128::from(axis.of(&other)) * i128::from(over)));
        for axis in AXES {
            prop_assert_eq!(here.along(&there, axis), order(axis));
        }
        prop_assert_eq!(here.same(&there), each(order) == [Ordering::Equal; 3]);
        prop_assert!(here.same(&corner(one.map(|part| part * 3), over * 3)));
    }
}

#[test]
fn a_float_is_believed_only_beyond_its_doubt() {
    for (value, want) in [
        (1.0, Some(1)),
        (-1.0, Some(-1)),
        (0.5, None),
        (-0.5, None),
        (0.0, None),
    ] {
        assert_eq!(sure(value, 0.5), want);
    }
    assert_eq!(sure(0.0, 0.0), None);
}

#[test]
fn doubt_grows_with_the_numbers_that_are_added() {
    let near = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-12;
    let ways = [1.0, -2.0, 4.0, -8.0];
    assert!(near(doubt_of_sum(ways), 15.0 * 2.0_f64.powi(-48)) && doubt_of_sum([0.0; 4]) <= 0.0);
}

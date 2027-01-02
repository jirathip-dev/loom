use std::f64::consts::TAU;

use loom_solid::{Axis, Solid, circle};

use crate::{near, prints, sizes};

fn round_area(radius: f64, parts: u32) -> f64 {
    let parts = f64::from(parts);
    parts / 2.0 * radius * radius * (TAU / parts).sin()
}

#[test]
fn a_block_lies_between_its_two_corners_whichever_comes_first() {
    for (one, other) in [
        ([1.0, 2.0, 3.0], [4.0, 6.0, 8.0]),
        ([4.0, 2.0, 8.0], [1.0, 6.0, 3.0]),
    ] {
        let block = Solid::block(one, other).unwrap();
        assert_eq!(sizes(&block), (60.0, [[1.0, 2.0, 3.0], [4.0, 6.0, 8.0]]));
        assert_eq!(block.mesh().unwrap().faces().len(), 12);
        prints(&block);
    }
}

#[test]
fn an_outline_lies_as_an_eye_sees_it_that_the_axis_points_at() {
    let outline = [[1.0, 10.0], [3.0, 10.0], [3.0, 15.0], [1.0, 15.0]];
    for (axis, low, high) in [
        (Axis::X, [20.0, 1.0, 10.0], [27.0, 3.0, 15.0]),
        (Axis::Y, [10.0, 20.0, 1.0], [15.0, 27.0, 3.0]),
        (Axis::Z, [1.0, 10.0, 20.0], [3.0, 15.0, 27.0]),
    ] {
        let pulled = Solid::pulled(&outline, axis, 27.0, 20.0).unwrap();
        assert_eq!(sizes(&pulled), (70.0, [low, high]));
        prints(&pulled);
    }
}

#[test]
fn a_bar_holds_its_round_area_times_its_length() {
    for parts in [3, 7, 64, 128] {
        let want = round_area(2.5, parts) * 9.0;
        let pulled = Solid::pulled(&circle([3.0, -2.0], 2.5, parts), Axis::Y, -1.0, 8.0).unwrap();
        let bar = Solid::bar([-2.0, -1.0, 3.0], [-2.0, 8.0, 3.0], [2.5; 2], parts).unwrap();
        for solid in [pulled, bar] {
            assert!(
                near(solid.volume(), want),
                "{parts} parts: {} and {want}",
                solid.volume()
            );
            prints(&solid);
        }
    }
}

#[test]
fn a_slanted_cone_holds_a_third_of_what_lies_round_it() {
    let (from, to) = ([1.0, 2.0, 3.0], [7.0, -1.0, 5.0]);
    let long = 7.0;
    for radii in [[2.0, 0.0], [0.0, 2.0], [2.0, 0.5]] {
        let cone = Solid::bar(from, to, radii, 48).unwrap();
        let [first, last] = radii;
        let want = round_area(1.0, 48) * long * (first * first + first * last + last * last) / 3.0;
        assert!(near(cone.volume(), want), "{} and {want}", cone.volume());
        prints(&cone);
    }
}

#[test]
fn a_ring_is_spun_with_its_hole() {
    let outline = [[-1.0, 4.0], [1.0, 4.0], [1.0, 6.0], [-1.0, 6.0]];
    let ring = Solid::spun(&outline, Axis::Z, [10.0, 20.0], 64).unwrap();
    let want = 2.0 * (round_area(6.0, 64) - round_area(4.0, 64));
    assert!(near(ring.volume(), want), "{} and {want}", ring.volume());
    assert_eq!(
        ring.bounds().unwrap(),
        [[4.0, 14.0, -1.0], [16.0, 26.0, 1.0]]
    );
    prints(&ring);
}

#[test]
fn a_spool_that_touches_its_axis_is_closed_at_both_ends() {
    let outline = [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [5.0, 3.0], [0.0, 5.0]];
    let spool = Solid::spun(&outline, Axis::X, [1.0, 2.0], 32).unwrap();
    let half = 5.0 * (25.0 + 15.0 + 9.0) / 3.0;
    assert!(near(spool.volume(), round_area(1.0, 32) * 2.0 * half));
    prints(&spool);
}

#[test]
fn no_solid_at_all_is_empty() {
    let none = Solid::default();
    assert!(none.is_empty() && none.bounds().is_none());
    assert!(none.volume() == 0.0 && none.mesh().unwrap().faces().is_empty());
    assert!(!Solid::block([0.0; 3], [1.0; 3]).unwrap().is_empty());
}

use loom_solid::{Axis, Solid, SolidError};
use proptest::prelude::*;

use crate::{
    print::{crossings, is_sound},
    prints,
};

const STEP: f64 = 1.0 / 65_536.0;
const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
type Shape = fn(f64, f64) -> Vec<[f64; 2]>;

fn recesses_from_both_sides(wall: f64, lean: f64) -> Vec<[f64; 2]> {
    let low = 5.0 - wall;
    vec![
        [0.0, 1.0],
        [10.0, 1.0],
        [10.0, 4.0],
        [5.0 + lean, 4.0],
        [5.0, 8.0],
        [10.0, 8.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 7.0],
        [low + lean / 4.0, 7.0],
        [low + lean * 1.25, 3.0],
        [0.0, 3.0],
    ]
}

fn hook_over_ledge(gap: f64, lean: f64) -> Vec<[f64; 2]> {
    let high = 5.0 + gap;
    vec![
        [0.0, 1.0],
        [2.0, 1.0],
        [2.0, 4.0],
        [5.0 + lean, 4.0],
        [5.0, 8.0],
        [3.0, 8.0],
        [3.0, 9.0],
        [7.0, 9.0],
        [7.0, 7.0],
        [high + lean / 4.0, 7.0],
        [high + lean * 1.25, 3.0],
        [8.0, 3.0],
        [8.0, 11.0],
        [0.0, 11.0],
    ]
}

const SHAPES: [Shape; 2] = [recesses_from_both_sides, hook_over_ledge];

fn spun(shape: Shape, apart: f64, lean: f64, axis: Axis) -> Solid {
    Solid::spun(&shape(apart, lean), axis, [0.0; 2], 64).unwrap()
}

fn along(axis: Axis, by: f64) -> [f64; 3] {
    AXES.map(|one| if one == axis { by } else { 0.0 })
}

#[test]
fn recesses_that_a_print_file_would_join_are_refused() {
    let depth = 5.0 - 1.0 / 65_536.0;
    let outline = [
        [0., 1.],
        [10., 1.],
        [10., 4.],
        [5., 4.],
        [5., 8.],
        [10., 8.],
        [10., 10.],
        [0., 10.],
        [0., 7.],
        [depth, 7.],
        [depth, 3.],
        [0., 3.],
    ];
    let solid = Solid::spun(&outline, Axis::Z, [0.; 2], 64).unwrap();
    prints(&solid);
    let far = solid.moved([0., 0., 600.]).unwrap();
    assert_eq!(far.mesh().err(), Some(SolidError::TooFine));
}

#[test]
fn faces_with_other_rims_are_kept_apart_or_refused_along_each_axis() {
    for shape in SHAPES {
        for axis in AXES {
            for steps in [1.0, 2.0, 4.0, 8.0, 100.0] {
                let solid = spun(shape, steps * STEP, 0.0, axis);
                prints(&solid);
                prints(&solid.moved(along(axis, 200.0)).unwrap());
                for by in [600.0, -700.0] {
                    for far in [solid.moved(along(axis, by)), solid.moved([by; 3])] {
                        let far = far.unwrap();
                        if steps < 4.0 {
                            let error = far.mesh().err();
                            assert_eq!(error, Some(SolidError::TooFine), "{steps} {axis:?} {by}");
                        } else {
                            let mesh = far.mesh().unwrap();
                            is_sound(&mesh.stl(), mesh.volume());
                        }
                    }
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn prop_faces_with_other_rims_never_come_out_on_or_through_each_other(
        which in 0..2_usize, steps in 1..24_u32, lean in prop_oneof![Just(0.0), -1.0..1.0_f64],
        by in prop::array::uniform3(-1000.0..1000.0_f64), ways in prop::collection::vec((0.0..std::f64::consts::TAU, 1.1..9.9_f64), 32),
    ) {
        let solid = spun(SHAPES[which], f64::from(steps) * STEP, lean, Axis::Z);
        let moved = solid.moved(by).unwrap();
        match moved.mesh() {
            Ok(mesh) => {
                let stl = mesh.stl();
                is_sound(&stl, mesh.volume());
                for (way, far) in ways {
                    let hits = crossings(&stl, [by[0] + far * way.cos(), by[1] + far * way.sin()]);
                    prop_assert!(hits.len().is_multiple_of(2));
                    for (at, two) in hits.windows(2).enumerate() {
                        prop_assert!(two[0].0 < two[1].0, "{:?}", hits);
                        prop_assert_eq!([two[0].1, two[1].1], [at % 2 == 0, at % 2 == 1]);
                    }
                }
            }
            Err(error) => prop_assert!(error == SolidError::TooFine && steps < 16, "{} steps", steps),
        }
    }
}

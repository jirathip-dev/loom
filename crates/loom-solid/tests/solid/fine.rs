use loom_solid::{Axis, Mesh, Solid, SolidError};
use proptest::prelude::*;

use crate::{near, print::is_sound, prints};

const STEP: f64 = 1.0 / 65_536.0;
const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
type Shape = fn(f64) -> Vec<[f64; 2]>;

fn bridge(gap: f64) -> Vec<[f64; 2]> {
    let (left, right) = (5.0 - gap, 5.0);
    vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [right, 5.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [left, 5.0],
    ]
}

fn slit(gap: f64) -> Vec<[f64; 2]> {
    let (left, right) = (5.0 - gap, 5.0);
    vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [right, 10.0],
        [right, 2.0],
        [left, 2.0],
        [left, 10.0],
        [0.0, 10.0],
    ]
}

fn mouth(gap: f64) -> Vec<[f64; 2]> {
    let (left, right) = (5.0 - gap, 5.0);
    vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [right, 10.0],
        [7.0, 2.0],
        [3.0, 2.0],
        [left, 10.0],
        [0.0, 10.0],
    ]
}

fn flange(gap: f64) -> Vec<[f64; 2]> {
    let (left, right) = (5.0 - gap, 5.0);
    vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [right, 4.0],
        [right, 10.0],
        [left, 10.0],
        [left, 4.0],
        [0.0, 4.0],
    ]
}

const SHAPES: [Shape; 4] = [bridge, slit, mouth, flange];

fn made(shape: Shape, steps: u32, axis: Axis, by: [f64; 2]) -> Solid {
    let outline: Vec<[f64; 2]> = shape(f64::from(steps) * STEP)
        .iter()
        .map(|[x, y]| [x + by[0], y + by[1]])
        .collect();
    Solid::pulled(&outline, axis, 0.0, 3.0).unwrap()
}

fn pin(from: [f64; 3], to: [f64; 3], parts: u32) -> Mesh {
    let pin = Solid::bar(from, to, [0.5; 2], parts).unwrap();
    prints(&pin);
    pin.mesh().unwrap()
}

#[test]
fn a_thin_pin_far_from_the_origin_looks_outward_everywhere() {
    for parts in [64, 128, 512] {
        for (from, to) in [
            ([600.0, 600.0, 0.0], [600.0, 600.0, 10.0]),
            ([600.0, 0.0, 600.0], [600.0, 10.0, 600.0]),
            ([1000.0, -1000.0, 300.0], [1000.0, -1000.0, 310.0]),
            ([600.0, 600.0, 0.0], [604.0, 597.0, 10.0]),
        ] {
            let mesh = pin(from, to, parts);
            let middle = [0, 1, 2].map(|axis| f64::midpoint(from[axis], to[axis]));
            for part in mesh.stl()[84..].chunks(50) {
                let numbers: Vec<f64> = part
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|x| f64::from(f32::from_le_bytes(*x)))
                    .collect();
                let outward: f64 = (0..3)
                    .map(|k| numbers[k] * (numbers[3 + k] - middle[k]))
                    .sum();
                assert!(outward > 0.4, "{parts} parts: {numbers:?}");
            }
        }
    }
}

#[test]
fn a_part_of_one_step_is_kept_where_a_print_file_holds_each_step() {
    for shape in SHAPES {
        for steps in [1, 2, 5, 6, 7, 8, 100] {
            for axis in AXES {
                for by in [[0.0; 2], [200.0, -250.0]] {
                    let solid = made(shape, steps, axis, by);
                    prints(&solid);
                    assert_eq!(solid.mesh().unwrap().places().len(), 2 * shape(1.0).len());
                }
            }
        }
    }
}

#[test]
fn a_part_that_a_print_file_would_close_is_refused_far_away_and_kept_near_by() {
    for shape in SHAPES {
        for axis in AXES {
            for by in [[600.0, 0.0], [-900.0, 600.0]] {
                let solid = made(shape, 1, axis, by);
                assert_eq!(
                    solid.mesh().err(),
                    Some(SolidError::TooFine),
                    "{:?} {axis:?} {by:?}",
                    shape(1.0)
                );
                for steps in [4, 8, 100] {
                    prints(&made(shape, steps, axis, by));
                }
            }
            let near_by = made(shape, 1, axis, [0.0; 2]);
            prints(&near_by);
            assert!(near_by.moved([700.0; 3]).unwrap().mesh().is_err());
        }
    }
}

#[test]
fn a_plate_of_one_step_is_refused_only_where_a_print_file_would_flatten_it() {
    for axis in AXES {
        let plate = |from: f64, steps: f64| {
            Solid::pulled(
                &[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]],
                axis,
                from,
                from + steps * STEP,
            )
            .unwrap()
        };
        for steps in [1.0, 6.0, 7.0] {
            assert_eq!(plate(20.0, steps).mesh().unwrap().faces().len(), 12);
        }
        assert_eq!(plate(1000.0, 1.0).mesh().err(), Some(SolidError::TooFine));
        prints(&plate(1000.0, 4.0));
    }
    let speck = Solid::block([1000.0; 3], [1000.0 + STEP; 3]).unwrap();
    assert_eq!(speck.mesh().err(), Some(SolidError::TooFine));
}

#[test]
fn a_solid_without_anything_has_a_mesh_without_anything() {
    assert_eq!(Solid::default().mesh(), Ok(Mesh::default()));
}

#[test]
fn a_tube_with_a_thin_wall_is_whole_or_refused() {
    let tube = |wall: f64, by: f64| {
        let ring = [[0.0, 5.0], [8.0, 5.0], [8.0, 5.0 + wall], [0.0, 5.0 + wall]];
        Solid::spun(&ring, Axis::Z, [by; 2], 64).unwrap()
    };
    for wall in [0.001, 0.01, 0.4] {
        prints(&tube(wall, 0.0));
        let far = tube(wall, 800.0);
        let mesh = far.mesh().unwrap();
        is_sound(&mesh.stl(), mesh.volume());
        let off = mesh.volume() - far.volume();
        assert!(off.abs() < 0.01, "{off} more than {}", far.volume());
    }
    assert_eq!(
        tube(2.0 * STEP, 800.0).mesh().err(),
        Some(SolidError::TooFine)
    );
}

#[test]
fn something_round_and_a_step_thin_never_comes_out_touching_itself() {
    let mut refused = [0, 0];
    for parts in (3..130).step_by(9) {
        for size in [1, 4, 7, 11] {
            let far = f64::from(size) * 0.37;
            for lean in [0.0, 2.0] {
                let ring = |wall: f64| {
                    [
                        [0.0, far],
                        [8.0, far + lean],
                        [8.0, far + lean + wall],
                        [0.0, far + wall],
                    ]
                };
                let tube = |wall: f64| Solid::spun(&ring(wall), Axis::Z, [0.1; 2], parts);
                match tube(STEP).and_then(|tube| tube.mesh()) {
                    Ok(mesh) => assert!(mesh.report().is_clean(), "{parts} parts, {far} mm"),
                    Err(_) => refused[0] += 1,
                }
                assert!(
                    tube(2.0 * STEP)
                        .unwrap()
                        .mesh()
                        .unwrap()
                        .report()
                        .is_clean()
                );
            }
            for long in [0.6, 1.0, 2.0] {
                let disc = Solid::bar([0.1; 3], [0.1 + long * STEP; 3], [far; 2], parts);
                match disc.and_then(|disc| disc.mesh()) {
                    Ok(mesh) => assert!(mesh.report().is_clean(), "{parts} parts, {long} steps"),
                    Err(_) => refused[1] += 1,
                }
            }
        }
    }
    assert!(refused.iter().all(|count| *count > 0), "{refused:?}");
    let shared = [[0.0, 1.0], [8.0, 1.0], [8.0, 1.0 + STEP], [0.0, 1.0 + STEP]];
    assert_eq!(
        Solid::spun(&shared, Axis::Z, [0.1; 2], 64).err(),
        Some(SolidError::Round)
    );
    let point = [[0.0, 0.0], [5.0, 0.0], [5.0, 3.0]];
    prints(&Solid::spun(&point, Axis::Z, [0.0; 2], 64).unwrap());
}

proptest! {
    #[test]
    fn prop_a_narrow_part_anywhere_is_printed_whole_or_refused(
        which in 0..4_usize, steps in 1..14_u32, axis in prop_oneof![Just(Axis::X), Just(Axis::Y), Just(Axis::Z)],
        by in [-1000.0..1000.0_f64, -1000.0..1000.0_f64], lean in -3.0..3.0_f64,
    ) {
        let outline: Vec<[f64; 2]> = SHAPES[which](f64::from(steps) * STEP)
            .iter()
            .map(|[x, y]| [x + lean * y / 10.0 + by[0], y + by[1]])
            .collect();
        prop_assume!(outline.iter().flatten().all(|x| x.abs() < 1024.0));
        let solid = Solid::pulled(&outline, axis, 0.0, 3.0);
        prop_assume!(steps > 2 || solid.is_ok());
        let solid = solid.unwrap();
        let far = outline.iter().flatten().any(|x| x.abs() > 256.0);
        match solid.mesh() {
            Ok(mesh) => {
                is_sound(&mesh.stl(), mesh.volume());
                prop_assert!((mesh.volume() - solid.volume()).abs() < 0.02);
            }
            Err(error) => prop_assert!(error == SolidError::TooFine && far && steps < 9, "{steps} steps"),
        }
    }

    #[test]
    fn prop_a_pin_anywhere_is_printed_whole(
        from in prop::array::uniform3(-990.0..990.0_f64), way in prop::array::uniform3(-20.0..20.0_f64),
        radii in [0.1..2.0_f64, 0.1..2.0_f64], parts in 3..200_u32,
    ) {
        let to = [0, 1, 2].map(|axis| from[axis] + way[axis]);
        let pin = Solid::bar(from, to, radii, parts).unwrap();
        let mesh = pin.mesh().unwrap();
        is_sound(&mesh.stl(), mesh.volume());
        prop_assert!((mesh.volume() - pin.volume()).abs() < 0.05, "{} and {}", mesh.volume(), pin.volume());
        prop_assert!(near(pin.volume(), pin.turned(Axis::X).volume()));
    }
}

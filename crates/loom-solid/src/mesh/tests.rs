use proptest::collection::vec;
use proptest::prelude::*;

use super::{Mesh, Report};
use crate::{
    axis::Axis,
    solid::{Solid, SolidError},
};

const WIDE: i32 = 8 << 16;
type Sheet = [[i32; 2]; 2];
fn sheets(cuts: &[(usize, bool, i32)]) -> Vec<Sheet> {
    let mut all = vec![[[0; 2], [WIDE; 2]]];
    for &(which, upright, at) in cuts {
        let [low, high] = all.swap_remove(which % all.len());
        let axis = usize::from(upright);
        let at = (at << 16).clamp(low[axis], high[axis]);
        let (mut end, mut start) = (high, low);
        (end[axis], start[axis]) = (at, at);
        all.extend(
            [[low, end], [start, high]]
                .into_iter()
                .filter(|[low, high]| low[axis] < high[axis]),
        );
    }
    all
}
fn block(sides: &[Vec<(usize, bool, i32)>]) -> Solid {
    let mut solid = Solid::default();
    for (number, cuts) in sides.iter().enumerate() {
        let axis = [Axis::X, Axis::Y, Axis::Z][number / 2];
        for [[left, low], [right, high]] in sheets(cuts) {
            let along = if number % 2 == 0 { 0 } else { WIDE };
            let mut ring = [[left, low], [right, low], [right, high], [left, high]]
                .map(|place| axis.place(place, along));
            if number % 2 == 0 {
                ring.reverse();
            }
            solid.face(&ring);
        }
    }
    solid
}

proptest! {
    #[test]
    fn prop_a_block_is_laid_with_twelve_triangles_however_its_sides_are_cut_up(
        sides in vec(vec((any::<usize>(), any::<bool>(), 1..8_i32), 0..12), 6),
    ) {
        let solid = block(&sides);
        let mesh = solid.mesh().unwrap();
        prop_assert_eq!(mesh.report(), Report::default());
        prop_assert_eq!((mesh.faces.len(), mesh.places.len()), (12, 8));
        prop_assert!((solid.volume() - 512.0).abs() < 1e-9 && (mesh.volume() - 512.0).abs() < 1e-9);
    }
}

#[test]
fn a_skin_with_a_hole_is_told_from_a_closed_one() {
    let sides = vec![Vec::new(); 5];
    assert_eq!(
        block(&sides).mesh().unwrap().report(),
        Report {
            open: 4,
            ..Report::default()
        }
    );
}

#[test]
fn two_sheets_back_to_back_enclose_nothing_and_are_refused() {
    let mut solid = block(&vec![Vec::new(); 6]);
    let fin = [[20 << 16, 0, 0], [21 << 16, 0, 0], [21 << 16, 0, 1 << 16]];
    solid.face(&fin);
    solid.face(&[fin[2], fin[1], fin[0]]);
    assert_eq!(solid.mesh(), Err(SolidError::TooFine));
}

fn two_cubes(at: i32, apart: i32) -> Solid {
    let mut solid = Solid::default();
    let wide = 1 << 16;
    for low in [at, at + wide + apart] {
        let high = low + wide;
        for axis in [Axis::X, Axis::Y] {
            let (along, across) = ([low, high], [low, high]);
            for (number, along) in along.into_iter().enumerate() {
                let [[one, other], [near, far]] = match axis {
                    Axis::X => [across, [0, wide]],
                    _ => [[0, wide], across],
                };
                let mut ring = [[one, near], [other, near], [other, far], [one, far]]
                    .map(|place| axis.place(place, along));
                if number == 0 {
                    ring.reverse();
                }
                solid.face(&ring);
            }
        }
        let floor = [[low, low], [low, high], [high, high], [high, low]];
        solid.face(&floor.map(|[x, y]| [x, y, 0]));
        solid.face(&[0, 3, 2, 1].map(|at: usize| [floor[at][0], floor[at][1], wide]));
    }
    solid
}

#[test]
fn an_edge_that_truly_has_four_sides_is_told_and_one_that_rounding_made_is_refused() {
    let report = |crowded| Report {
        crowded,
        ..Report::default()
    };
    for far in [0, 600 << 16] {
        let told = |apart| two_cubes(far, apart).mesh().map(|mesh| mesh.report());
        assert_eq!((told(0), told(4)), (Ok(report(1)), Ok(report(0))));
        let one_step = if far == 0 {
            Ok(report(0))
        } else {
            Err(SolidError::TooFine)
        };
        assert_eq!(told(1), one_step);
    }
}

#[test]
fn two_tips_that_rounding_brings_together_are_refused() {
    let tips = |at: i32, apart: i32| {
        let mut solid = Solid::default();
        for (from, to) in [(at, at - WIDE), (at + apart, at + apart + WIDE)] {
            let (tip, side) = ([from; 3], from + 2 * (to - from));
            let lid = [[side, to, to], [to, side, to], [to, to, side]];
            let [a, b, c] = lid;
            for mut ring in [[a, b, c], [tip, b, a], [tip, c, b], [tip, a, c]] {
                if to < from {
                    ring.reverse();
                }
                solid.face(&ring);
            }
        }
        solid.mesh().map(|mesh| mesh.report().is_clean())
    };
    for (at, want) in [(0, [true, true, true]), (600 << 16, [true, false, true])] {
        let told = [0, 1, 4].map(|apart| tips(at, apart));
        assert_eq!(
            told,
            want.map(|kept| kept.then_some(true).ok_or(SolidError::TooFine))
        );
    }
}

#[test]
fn a_tip_over_a_face_is_kept_off_it_or_refused() {
    let tip = |at: i32, apart: i32| {
        let mut solid = block(&vec![Vec::new(); 6]);
        let low = [at + (3 << 16), at + (3 << 16), at + WIDE + apart];
        let [x, y, z] = low;
        let up = z + WIDE;
        let lid = [[x, y, up], [x + WIDE, y, up], [x, y + WIDE, up]];
        solid = solid.moved([f64::from(at >> 16); 3]).unwrap();
        solid.face(&lid);
        for [one, next] in [[0, 1], [1, 2], [2, 0]] {
            solid.face(&[low, lid[next], lid[one]]);
        }
        solid.mesh().map(|mesh| mesh.report().is_clean())
    };
    let refused = Err(SolidError::TooFine);
    assert_eq!(
        [0, 1, 4].map(|apart| tip(0, apart)),
        [refused, Ok(true), Ok(true)]
    );
    assert_eq!(
        [0, 1, 4].map(|apart| tip(600 << 16, apart)),
        [refused, refused, Ok(true)]
    );
}

fn fins(at: i32, apart: i32) -> Solid {
    let mut solid = Solid::default();
    let half = WIDE / 2;
    for (one, other, low, high) in [
        ([WIDE, -WIDE], [WIDE, 0], 0, WIDE),
        ([half, apart], [half, WIDE], WIDE / 4, half),
    ] {
        let ring = [[0; 2], one, other].map(|[x, y]| [at + x, at + y]);
        solid.face(&ring.map(|[x, y]| [x, y, high]));
        solid.face(&[2, 1, 0].map(|k: usize| [ring[k][0], ring[k][1], low]));
        for (k, [x, y]) in ring.into_iter().enumerate() {
            let [u, v] = ring[(k + 1) % 3];
            solid.face(&[[x, y, low], [u, v, low], [u, v, high], [x, y, high]]);
        }
    }
    solid
}

#[test]
fn a_gap_that_rounding_closes_beside_an_edge_of_four_sides_is_refused() {
    let crowded = Report {
        crowded: 1,
        ..Report::default()
    };
    for (at, apart, kept) in [(0, 1, true), (600 << 16, 4, true), (600 << 16, 1, false)] {
        let told = fins(at, apart).mesh().map(|mesh| mesh.report());
        assert_eq!(told, kept.then_some(crowded).ok_or(SolidError::TooFine));
    }
}

#[test]
fn a_sheet_that_ends_in_the_open_keeps_its_corners() {
    let mut sheet = Solid::default();
    sheet.face(&[[0; 3], [WIDE, 0, 0], [WIDE, WIDE, 0], [0, WIDE, 0]]);
    let mesh = sheet.mesh().unwrap();
    assert_eq!(
        (mesh.report(), mesh.faces.len()),
        (
            Report {
                open: 4,
                ..Report::default()
            },
            2
        )
    );
}

fn waist(at: i32, short: i32) -> Solid {
    let small = [[at, 0], [at + short, 0], [at + (4 << 16), 9 << 16]];
    let wide = [[-8, -8], [16, -8], [8, 20]].map(|[x, y]| [at + (x << 16), y << 16]);
    let mut solid = Solid::default();
    for (end, up) in [(WIDE, true), (-WIDE, false)] {
        let mut lid = wide.map(|[x, y]| [x, y, end]);
        let sides = [[0, 1], [1, 2], [2, 0]];
        for [one, next] in sides {
            let [a, b] = [one, next].map(|at: usize| [small[at][0], small[at][1], 0]);
            let mut halves = [[a, b, lid[next]], [a, lid[next], lid[one]]];
            if !up {
                for half in &mut halves {
                    half.reverse();
                }
            }
            for half in &halves {
                solid.face(half);
            }
        }
        if !up {
            lid.reverse();
        }
        solid.face(&lid);
    }
    solid
}

#[test]
fn a_waist_that_rounding_closes_on_one_side_is_refused() {
    for (at, short, kept) in [(0, 1, true), (600 << 16, 4, true), (600 << 16, 1, false)] {
        let mesh = waist(at, short).mesh();
        assert_eq!(
            mesh.map(|mesh| mesh.report().is_clean()).ok(),
            kept.then_some(true)
        );
    }
}

#[test]
fn a_sliver_that_rounding_turns_over_is_refused() {
    let sliver = [[0; 3], [-781, -1000, 913], [-390, -500, 457]];
    for (at, open) in [(0, Some(3)), (600 << 16, None)] {
        let mut sheet = Solid::default();
        sheet.face(&sliver.map(|place| place.map(|x| x + at)));
        assert_eq!(sheet.mesh().map(|mesh| mesh.report().open).ok(), open);
    }
}

#[test]
fn a_face_that_crosses_itself_is_refused() {
    let mut solid = Solid::default();
    solid.face(&[[0; 3], [WIDE, WIDE, 0], [WIDE, 0, 0], [0, WIDE * 2, 0]]);
    assert_eq!(solid.mesh(), Err(SolidError::TooFine));
}

#[test]
fn a_rim_that_touches_its_own_edge_counts_with_the_flat_ear_it_forces() {
    for (up, forced) in [(0, 3), (1, 0)] {
        let mut solid = Solid::default();
        solid.face(&[
            [0; 3],
            [WIDE, 0, 0],
            [WIDE, WIDE, 0],
            [WIDE / 2, up, 0],
            [0, WIDE, 0],
        ]);
        let face = &solid.faces[0];
        let edges = (0..5).map(|at| (face.side, [at, (at + 1) % 5])).collect();
        assert_eq!(solid.laid(&face.corners, edges).forced, forced);
    }
}

#[test]
fn a_report_counts_each_kind_of_fault() {
    let whole = Solid::block([0.0; 3], [1.0; 3]).unwrap().mesh().unwrap();
    assert!(whole.report().is_clean());
    let with = |change: &dyn Fn(&mut Mesh)| {
        let mut mesh = whole.clone();
        change(&mut mesh);
        assert!(!mesh.report().is_clean());
        mesh.report()
    };
    let holed = with(&|mesh| {
        mesh.faces.pop();
    });
    assert_eq!((holed.open, holed.crowded), (3, 0));
    let doubled = with(&|mesh| mesh.faces.extend_from_within(..));
    assert_eq!((doubled.open, doubled.crowded), (0, 18));
    let thin = with(&|mesh| {
        let [a, b, _] = mesh.faces[0];
        mesh.faces.push([a, b, b]);
    });
    assert_eq!(thin.flat, 1);
    assert_eq!(with(&|mesh| mesh.forced = 2).forced, 2);
}

#[test]
fn three_places_in_one_line_are_a_flat_triangle() {
    let mesh = |x: f64| Mesh {
        places: vec![[1.0, 1.0, 1.0], [2.0, 3.0, 4.0], [3.0 + x, 5.0, 7.0]].into(),
        faces: vec![[0, 1, 2]],
        forced: 0,
    };
    assert_eq!([0.0, 1e-6].map(|x| mesh(x).report().flat), [1, 0]);
    for faces in [[[0, 1, 2], [1, 0, 3]], [[1, 0, 3], [0, 1, 2]]] {
        let mut beside = mesh(0.0);
        beside.places.all.push([1.0, 1.0, 9.0]);
        beside.faces = faces.to_vec();
        assert_eq!((beside.report().flat, beside.report().folded), (1, 0));
    }
}

#[test]
fn two_triangles_are_folded_if_they_lie_on_each_other() {
    for (place, folded) in [
        ([1.0, 2.0, 0.0], 1),
        ([1.0, -2.0, 0.0], 0),
        ([1.0, 2.0, 0.1], 0),
        ([1.0, 2.0, -0.1], 0),
    ] {
        let places = [[0.0; 3], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0], place];
        for turn in 0..3 {
            let mesh = Mesh {
                places: places
                    .map(|[x, y, z]| {
                        let mut place = [x + 5.0, y + 7.0, z + 9.0];
                        place.rotate_left(turn);
                        place
                    })
                    .to_vec()
                    .into(),
                faces: vec![[0, 1, 2], [1, 0, 3]],
                forced: 0,
            };
            assert_eq!(mesh.report().folded, folded, "{place:?}");
            assert_eq!(mesh.report().crossed, 0, "{place:?}");
        }
    }
}

#[test]
fn each_pair_of_triangles_that_cross_is_counted_once() {
    let upright = |up: f64| {
        [
            [1.0, 1.0, up - 1.0],
            [1.0, 2.0, up + 1.0],
            [2.0, 1.0, up + 1.0],
        ]
    };
    for (ups, crossed) in [([0.0, 5.0], 1), ([0.5, 1.5], 2), ([3.0, 5.0], 0)] {
        let floor = [[0.0; 3], [9.0, 0.0, 0.0], [0.0, 9.0, 0.0]];
        let shifted = upright(ups[1]).map(|[x, y, z]| [x + 1.5, y + 1.5, z - 1.0]);
        let mesh = Mesh {
            places: [floor, upright(ups[0]), shifted]
                .as_flattened()
                .to_vec()
                .into(),
            faces: vec![[0, 1, 2], [3, 4, 5], [6, 7, 8]],
            forced: 0,
        };
        assert_eq!((mesh.report().crossed, mesh.report().folded), (crossed, 0));
    }
}

#[test]
fn a_fold_is_found_on_an_edge_of_any_number_of_triangles() {
    let mesh = Mesh {
        places: vec![
            [0.0; 3],
            [0.0, 0.0, 3.0],
            [3.0, 0.0, 0.0],
            [2.0, 0.0, 1.0],
            [0.0, 3.0, 0.0],
            [-3.0, 0.0, 0.0],
        ]
        .into(),
        faces: vec![[0, 1, 2], [1, 0, 3], [0, 1, 4], [1, 0, 5]],
        forced: 0,
    };
    let report = mesh.report();
    assert_eq!((report.folded, report.crossed, report.crowded), (1, 0, 1));
}

#[test]
fn a_triangle_that_names_a_place_that_is_gone_stops_the_program() {
    let mut mesh = Solid::block([10.0; 3], [20.0; 3]).unwrap().mesh().unwrap();
    mesh.places.all.pop();
    let asked: [fn(&Mesh); 3] = [
        |mesh| drop(mesh.stl()),
        |mesh| assert!(mesh.volume() > 0.0),
        |mesh| assert!(mesh.report().is_clean()),
    ];
    for ask in asked {
        let stopped = std::panic::catch_unwind(|| ask(&mesh)).unwrap_err();
        let why = stopped.downcast::<String>().unwrap();
        assert!(why.contains("index out of bounds"), "{why}");
    }
}

#[test]
fn an_edge_is_crowded_from_the_third_triangle_on() {
    let places = vec![
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [-0.0, -1.0, 0.0],
        [-0.0; 3],
    ];
    let report = |faces: &[[u32; 3]]| {
        Mesh {
            places: places.clone().into(),
            faces: faces.to_vec(),
            forced: 0,
        }
        .report()
    };
    assert_eq!(
        report(&[[0, 1, 2], [1, 5, 3]]),
        Report {
            open: 4,
            ..Report::default()
        }
    );
    assert_eq!(
        report(&[[0, 1, 2], [1, 5, 3], [0, 1, 4]]),
        Report {
            open: 7,
            crowded: 1,
            ..Report::default()
        }
    );
}

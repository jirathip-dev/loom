use loom_solid::{Axis, Solid};

use crate::{near, prints};

fn flat(outline: &[[f64; 2]]) -> Solid {
    Solid::pulled(outline, Axis::Z, 0.0, 2.0).unwrap()
}

#[test]
fn an_outline_with_dents_is_filled_to_its_edges_and_no_farther() {
    let corner = [
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let comb = [
        [0.0, 0.0],
        [7.0, 0.0],
        [7.0, 3.0],
        [6.0, 3.0],
        [6.0, 1.0],
        [5.0, 1.0],
        [5.0, 3.0],
        [4.0, 3.0],
        [4.0, 1.0],
        [3.0, 1.0],
        [3.0, 3.0],
        [0.0, 3.0],
    ];
    for (outline, area) in [(&corner[..], 6.0), (&comb[..], 17.0)] {
        let way_back: Vec<[f64; 2]> = outline.iter().rev().copied().collect();
        for outline in [outline, &way_back] {
            let solid = flat(outline);
            assert!(
                near(solid.volume(), 2.0 * area),
                "{} and {area}",
                solid.volume()
            );
            prints(&solid);
        }
    }
}

#[test]
fn a_place_that_does_nothing_is_left_out_of_an_outline() {
    let plain = flat(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let busy = flat(&[
        [0.0, 0.0],
        [1.0, 0.0],
        [3.0, 0.0],
        [4.0, 0.0],
        [4.0, 0.0],
        [4.0, 4.0],
        [0.0, 4.0],
        [0.0, 2.0],
        [0.0, 0.0],
    ]);
    assert_eq!(
        busy.mesh().unwrap().faces().len(),
        plain.mesh().unwrap().faces().len()
    );
    assert!(near(busy.volume(), plain.volume()));
}

#[test]
fn a_flat_end_is_laid_with_as_few_triangles_as_its_corners_allow() {
    let outline = [
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    assert_eq!(flat(&outline).mesh().unwrap().faces().len(), 2 * 4 + 6 * 2);
}

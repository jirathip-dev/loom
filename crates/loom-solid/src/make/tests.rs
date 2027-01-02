use proptest::prelude::*;

use super::circle;
use crate::{
    axis::Axis,
    plane::Corner,
    solid::{Solid, SolidError},
};

fn prism(parts: u32) -> Solid {
    Solid::pulled(&circle([1.0, 2.0], 3.0, parts), Axis::Z, 0.0, 5.0).unwrap()
}
fn is_sound(solid: &Solid) -> bool {
    let front = |id: u32, corner: &Corner| {
        let unnamed = corner.placed([u32::MAX; 3], |place, _| place);
        solid.planes.front(id, &unnamed)
    };
    solid.faces.iter().all(|face| {
        face.corners.iter().all(|corner| {
            let inside = face
                .edges
                .iter()
                .all(|edge| front(edge.id, corner) * if edge.back { -1 } else { 1 } <= 0);
            inside
                && corner.planes.contains(&face.side.id)
                && corner.planes.iter().all(|&id| front(id, corner) == 0)
        }) && face
            .edges
            .iter()
            .zip(face.corners.pairs())
            .all(|(edge, (from, to))| {
                from.planes.contains(&edge.id) && to.planes.contains(&edge.id)
            })
    })
}

proptest! {
    #[test]
    fn prop_each_face_lies_behind_its_edges_however_the_solid_is_turned(
        from in prop::array::uniform3(-9.0..9.0_f64), to in prop::array::uniform3(-9.0..9.0_f64), radii in [0.5..4.0_f64, 0.5..4.0_f64],
        parts in 3..12_u32,
    ) {
        let ring = [[0.0, 1.0], [4.0, 1.0], [4.0, 3.0], [2.0, 1.5], [0.0, 3.0]];
        for solid in [Solid::bar(from, to, radii, parts).unwrap(), Solid::spun(&ring, Axis::Y, [from[0], from[1]], parts).unwrap(), prism(parts)] {
            prop_assert!(is_sound(&solid));
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                prop_assert!(is_sound(&solid.turned(axis)) && is_sound(&solid.mirrored(axis)) && is_sound(&solid.moved(to).unwrap()));
            }
        }
    }
}

#[test]
fn a_flat_side_is_one_face() {
    assert_eq!(prism(12).faces.len(), 14);
    let ring = [[-1.0, 4.0], [1.0, 4.0], [1.0, 6.0], [-1.0, 6.0]];
    assert_eq!(
        Solid::spun(&ring, Axis::Z, [0.0; 2], 8)
            .unwrap()
            .faces
            .len(),
        4 * 8
    );
}

#[test]
fn a_place_in_the_middle_of_an_edge_makes_no_face_of_its_own() {
    let busy = [
        [0.0, 1.0],
        [2.0, 1.0],
        [3.0, 1.0],
        [4.0, 1.0],
        [4.0, 5.0],
        [2.0, 3.0],
    ];
    let made = [
        Solid::pulled(&busy, Axis::Z, 0.0, 1.0),
        Solid::spun(&busy, Axis::Z, [0.0; 2], 8),
    ];
    let plain = [[0.0, 1.0], [4.0, 1.0], [4.0, 5.0]];
    let want = [
        Solid::pulled(&plain, Axis::Z, 0.0, 1.0),
        Solid::spun(&plain, Axis::Z, [0.0; 2], 8),
    ];
    let count = |solid: Result<Solid, SolidError>| solid.unwrap().faces.len();
    assert_eq!(made.map(count), want.map(count));
}

#[test]
fn a_circle_starts_to_the_right_of_its_centre_and_goes_up() {
    let places = circle([10.0, 20.0], 2.0, 8);
    let half = 2.0_f64.sqrt();
    let want = [
        [2.0, 0.0],
        [half, half],
        [0.0, 2.0],
        [-half, half],
        [-2.0, 0.0],
        [-half, -half],
        [0.0, -2.0],
        [half, -half],
    ];
    for (place, want) in places.iter().zip(want) {
        assert!(
            (place[0] - 10.0 - want[0]).abs() + (place[1] - 20.0 - want[1]).abs() < 1e-12,
            "{place:?}"
        );
    }
}

#[test]
fn a_hoop_needs_edges_of_four_steps_of_the_grid() {
    let least = 4.0 * 64.0 / std::f64::consts::TAU / 65_536.0;
    let bar = |radius: f64| Solid::bar([0.0; 3], [0.0, 0.0, 1.0], [radius; 2], 64).err();
    assert_eq!(
        (bar(least * 1.01), bar(least * 0.99)),
        (None, Some(SolidError::Round))
    );
}

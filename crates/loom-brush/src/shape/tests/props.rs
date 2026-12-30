use super::*;
use crate::shape::{basic::tinted, sheet, wild};
use proptest::prelude::*;

fn is_whole(mesh: &Mesh) -> bool {
    let (vertices, index) = mesh;
    let is_sound = |one: &Vertex| {
        let all = one.at.iter().chain(&one.normal).chain(&one.uv);
        let long = Vec3::from(one.normal).length();
        all.copied().all(f32::is_finite) && (long - 1.).abs() < 1e-3
    };
    let within = Vec3::splat(1.3);
    let fits = |one: &Vertex| Vec3::from(one.at).abs().cmple(within).all();
    index.len() % 3 == 0
        && corners(mesh).len() * 3 == index.len()
        && vertices.iter().all(|one| is_sound(one) && fits(one))
}

proptest! {
    #[test]
    fn prop_a_round_shape_of_any_fineness_has_no_gap(
        (columns, rows) in (3..24_i32, 2..14_i32),
        (nap, top) in (0.0..0.04_f32, 0.01..0.5_f32),
    ) {
        for mesh in [basic::sphere(columns, rows, nap), basic::round(top)] {
            prop_assert!(is_whole(&mesh));
            prop_assert_eq!(open_edges(&mesh), 0);
        }
    }

    #[test]
    fn prop_a_stone_of_any_form_has_no_gap(
        (columns, rows, form) in (5..24_i32, 4..14_i32, 0..40_i32),
        moss in 0.0..=1.0_f32,
    ) {
        for mesh in [carve::rock(columns, rows, form, moss), carve::block(moss)] {
            prop_assert!(is_whole(&mesh));
            prop_assert_eq!(open_edges(&mesh), 0);
        }
    }

    #[test]
    fn prop_a_pine_of_any_size_has_no_gap((layers, pairs) in (2..12_i32, 2..6_i32)) {
        let mesh = wild::pine(layers, pairs);
        prop_assert!(is_whole(&mesh));
        prop_assert_eq!(open_edges(&mesh), 0);
    }

    #[test]
    fn prop_a_sheet_is_two_triangles_a_cell_over_its_own_corners(
        (columns, rows) in (1..20_i32, 1..20_i32),
        before in 0..3_i32,
    ) {
        let corner = |i: i32, j: i32| {
            tinted(Vec3::new(crate::units::scalar(i), 0., crate::units::scalar(j)), Vec3::Y, [0.; 2], Vec3::ONE)
        };
        let mut mesh = Mesh::default();
        for _ in 0..before {
            sheet(&mut mesh, 2, 1, corner);
        }
        let (first, from) = (mesh.0.len(), mesh.1.len());
        sheet(&mut mesh, columns, rows, corner);
        let cells = usize::try_from(columns * rows).unwrap();
        prop_assert_eq!(mesh.1.len() - from, cells * 6);
        let area = |[a, b, c]: [&Vertex; 3]| {
            let [a, b, c] = [a, b, c].map(|one| Vec3::from(one.at));
            (b - a).cross(c - a).y
        };
        let own = corners(&mesh).split_off(from / 3);
        let least = mesh.1[from..].iter().min().copied();
        prop_assert_eq!(least, u32::try_from(first).ok());
        prop_assert!(own.iter().all(|one| (area(*one) + 1.).abs() < 1e-6));
    }
}

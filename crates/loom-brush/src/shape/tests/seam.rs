use crate::shape::{Mesh, basic, carve};
use loom_render::Vec3;

fn place(mesh: &Mesh, n: usize) -> Option<[u32; 3]> {
    mesh.0.get(n).map(|one| one.at.map(f32::to_bits))
}

#[test]
fn a_round_shape_closes_on_itself_to_the_last_bit() {
    for (name, mesh, columns, rows) in [
        (
            "lathe",
            basic::lathe(&[0.4, 0.5, 0.3], 24, |_| Vec3::ONE),
            24,
            2,
        ),
        ("ball", basic::sphere(22, 14, 0.022), 22, 14),
        ("rock", carve::rock(20, 13, 3, 0.86), 20, 13),
        ("moss", carve::moss(), 22, 6),
        ("trunk", carve::trunk(), 15, 7),
    ] {
        for row in 0..=rows {
            let first = row * (columns + 1);
            let [from, to] = [first, first + columns].map(|n| place(&mesh, n));
            assert!(from.is_some() && from == to, "{name}, row {row}");
        }
    }
}

#[test]
fn a_lid_and_a_core_have_no_crack_between_two_of_their_faces() {
    let mut lid = Mesh::default();
    basic::lid(&mut lid, 0.4, 20, Vec3::Y, |_| Vec3::ONE);
    let mut below = Mesh::default();
    basic::lid(&mut below, 0.4, 20, -Vec3::Y, |_| Vec3::ONE);
    for (name, mesh, [from, to]) in [("above", lid, [2, 1]), ("below", below, [1, 2])] {
        for side in 0..20 {
            let ends = [side * 3 + to, (side + 1) % 20 * 3 + from].map(|n| place(&mesh, n));
            assert!(
                ends[0].is_some() && ends[0] == ends[1],
                "{name}, side {side}"
            );
        }
    }
    let pine = crate::shape::wild::pine(1, 1);
    for side in 0..9 {
        let ends = [side * 3 + 1, (side + 1) % 9 * 3].map(|n| place(&pine, n));
        assert!(ends[0].is_some() && ends[0] == ends[1], "core, side {side}");
    }
}

#[test]
fn a_texture_is_laid_from_above_only_on_what_faces_more_up_than_aside() {
    let laid = |up: f32| {
        let mut mesh = Mesh::default();
        let normal = Vec3::new(0.8, up, 0.);
        let corner = Vec3::new(5., 7., 2.);
        basic::stitch(&mut mesh, [(corner, normal, Vec3::ONE); 3]);
        mesh.0.first().map(|one| one.uv)
    };
    for up in [0.6, -0.6, 0.5_f32.next_up()] {
        assert_eq!(laid(up), Some([5., 2.]), "{up}");
    }
    for up in [0.4, -0.5, 0.5] {
        assert_eq!(laid(up), Some([3., 7.]), "{up}");
    }
}

#[test]
fn a_cap_that_stands_upright_turns_as_one_that_faces_down() {
    let corners = |face: Vec3| {
        let mut mesh = Mesh::default();
        basic::cap(
            &mut mesh,
            (Vec3::ZERO, face),
            3,
            |i| Vec3::X * crate::units::scalar(i),
            |_| Vec3::ONE,
        );
        mesh.0.iter().map(|one| one.at[0]).collect::<Vec<_>>()
    };
    assert_eq!(corners(Vec3::X), corners(-Vec3::Y));
    assert_ne!(corners(Vec3::X), corners(Vec3::Y));
}

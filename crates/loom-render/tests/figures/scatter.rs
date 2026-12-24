use crate::stage::{ball, plush};
use loom_render::{Coat, MAX_ROOTS, Root, Vec3, Vertex};

fn place(vertices: &[Vertex], root: &Root) -> Vec3 {
    let [first, second, third] = root.corners.map(|i| {
        let i = usize::try_from(i).unwrap();
        Vec3::from_array(vertices[i].at)
    });
    let [u, v] = root.share;
    first * (1.0 - u - v) + second * u + third * v
}

#[test]
fn roots_cover_the_mesh_evenly_and_the_same_way_each_time() {
    let (vertices, indices) = ball(1.0);
    let coat = Coat {
        density: 1_000.0,
        ..Coat::default()
    };
    let roots = coat.roots(&vertices, &indices, &[]);
    assert_eq!(roots, coat.roots(&vertices, &indices, &[]));
    let other = Coat { seed: 1, ..coat };
    assert_ne!(roots, other.roots(&vertices, &indices, &[]));
    assert!((12_400..=12_600).contains(&roots.len()), "{}", roots.len());
    for part in [&roots[..], &roots[..1_000]] {
        for side in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ] {
            let here = part
                .iter()
                .filter(|root| place(&vertices, root).dot(side) > 0.0);
            let here = here.count() * 100 / part.len();
            assert!(
                (45..=55).contains(&here),
                "{here}% of {} towards {side}",
                part.len()
            );
        }
    }
}

#[test]
fn a_root_takes_its_length_and_colour_from_where_it_grows() {
    let (mut vertices, indices) = ball(1.0);
    for vertex in &mut vertices {
        let red = if vertex.at[1] > 0.0 { 200 } else { 0 };
        vertex.colour = [red, 90, 90, 255];
    }
    let mask = plush::bare_front(&vertices);
    let roots = plush::COAT.roots(&vertices, &indices, &mask);
    assert!(roots.len() > 1_000);
    for root in &roots {
        let at = place(&vertices, root);
        assert!(
            at.z < 0.82 && root.length > 0.0 && root.length <= 1.0,
            "{at}"
        );
        assert_eq!(root.colour[1], 90);
        if at.y.abs() > 0.1 {
            assert_eq!(root.colour[0], if at.y > 0.0 { 200 } else { 0 }, "{at}");
        }
    }
    let short = roots.iter().filter(|root| root.length < 0.9).count();
    assert!(short > 0 && short < roots.len() / 4, "{short}");
}

#[test]
fn broken_input_is_cleaned_and_bounded() {
    let (mut vertices, mut indices) = ball(1.0);
    let dense = Coat {
        density: f32::MAX,
        ..Coat::default()
    };
    let most = usize::try_from(MAX_ROOTS).unwrap();
    assert_eq!(dense.roots(&vertices, &indices, &[]).len(), most);
    let nothing = Coat {
        density: f32::NAN,
        ..dense
    };
    let bare = vec![f32::NAN; vertices.len()];
    assert_eq!(nothing.roots(&vertices, &indices, &[]), Vec::new());
    assert_eq!(dense.roots(&vertices, &indices, &bare), Vec::new());
    assert_eq!(dense.roots(&[], &indices, &[]), Vec::new());
    vertices[100].at = [f32::NAN; 3];
    indices.extend([u32::MAX, 0, 1, 5]);
    let sparse = Coat {
        density: 100.0,
        ..dense
    };
    let roots = sparse.roots(&vertices, &indices, &[]);
    assert!(roots.len() > 1_000);
    assert!(roots.iter().all(|root| !root.corners.contains(&100)));
}

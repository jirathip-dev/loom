mod shape;

use glam::Vec3;
use loom_procgen::{Bake, BakeError, MeshData, Samples, Sdf};
use shape::{BAKE, shape};

fn bytes(mesh: &MeshData) -> Vec<u8> {
    let floats = mesh
        .at
        .iter()
        .chain(&mesh.normal)
        .flat_map(Vec3::to_array)
        .chain(mesh.uv.iter().flat_map(glam::Vec2::to_array));
    floats
        .flat_map(f32::to_le_bytes)
        .chain(mesh.colour.iter().flatten().copied())
        .chain(mesh.index.iter().flat_map(|i| i.to_le_bytes()))
        .collect()
}

fn slot(index: u32) -> usize {
    usize::try_from(index).unwrap()
}

#[test]
fn the_test_shape_bakes_to_a_closed_mesh_of_about_4k_triangles_facing_out() {
    let mesh = BAKE.mesh(&shape).unwrap();
    let triangles = mesh.index.len() / 3;
    assert!((3000..=5000).contains(&triangles), "{triangles} triangles");
    let mut edges = std::collections::BTreeMap::new();
    let mut outward = 0;
    for t in mesh.index.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.at[slot(i)]);
        let face = (b - a).cross(c - a);
        let centre = (a + b + c) / 3.0;
        let n = mesh.normal[slot(t[0])];
        if face.dot(n) > 0.0 && face.dot(centre - Vec3::new(0.0, 0.8, 0.0)) > -1e-6 {
            outward += 1;
        }
        for (x, y) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((x.min(y), x.max(y))).or_insert(0) += 1;
        }
    }
    assert!(edges.values().all(|n| *n == 2), "every edge has two faces");
    assert!(outward * 100 >= triangles * 99, "{outward} of {triangles}");
    for (at, n) in mesh.at.iter().zip(&mesh.normal) {
        assert!(shape(*at).abs() < 0.002, "{at} is off the surface");
        assert!((n.length() - 1.0).abs() < 1e-4);
    }
}

#[test]
fn baking_the_test_shape_twice_gives_the_same_bytes() {
    let first = BAKE.mesh(&shape).unwrap();
    let second = BAKE.mesh(&shape).unwrap();
    assert_ne!(first.index.len(), 0);
    assert_eq!(bytes(&first), bytes(&second));
}

#[test]
fn crevice_ao_darkens_the_neck_and_leaves_the_crown_lit() {
    let mesh = BAKE.mesh(&shape).unwrap();
    let flat = Bake {
        crevice: 0.0,
        ..BAKE
    }
    .mesh(&shape)
    .unwrap();
    assert_eq!(mesh.at, flat.at);
    assert!(flat.colour.iter().all(|c| *c == [255; 4]));
    let shade = |near: Vec3| {
        let (at, colour) = mesh
            .at
            .iter()
            .zip(&mesh.colour)
            .min_by(|a, b| a.0.distance(near).total_cmp(&b.0.distance(near)))
            .unwrap();
        assert!(at.distance(near) < 0.05, "{at} is far from {near}");
        *colour
    };
    let neck = shade(Vec3::new(0.0, 0.97, 0.21));
    let crown = shade(Vec3::new(0.0, 1.56, 0.0));
    assert_eq!(crown, [255; 4]);
    assert!(
        neck[0] < 220 && neck[0] == neck[1] && neck[3] == 255,
        "{neck:?}"
    );
}

#[test]
fn a_field_colour_reaches_the_vertices_under_the_ao() {
    struct Painted;
    impl Sdf for Painted {
        fn distance(&self, p: Vec3) -> f32 {
            shape(p)
        }
        fn colour(&self, p: Vec3) -> [f32; 4] {
            if p.y > 0.75 {
                [1.0, 0.0, 0.0, 0.5]
            } else {
                [1.0; 4]
            }
        }
    }
    let mesh = Bake {
        crevice: 0.0,
        ..BAKE
    }
    .mesh(&Painted)
    .unwrap();
    for (at, colour) in mesh.at.iter().zip(&mesh.colour) {
        let want = if at.y > 0.75 {
            [255, 0, 0, 128]
        } else {
            [255; 4]
        };
        assert_eq!(*colour, want, "{at}");
    }
}

#[test]
fn the_same_shape_sampled_on_the_lattice_bakes_close_to_the_field() {
    let lattice = BAKE.lattice().unwrap();
    let [nx, ny, nz] = lattice.size;
    let mut d = Vec::with_capacity(lattice.count());
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = Vec3::new(f32::from(i), f32::from(j), f32::from(k));
                d.push(shape(lattice.origin + p * lattice.cell));
            }
        }
    }
    let on_lattice = Samples::new(lattice, d).unwrap();
    let field = BAKE.mesh(&shape).unwrap();
    let sampled = BAKE.mesh(&on_lattice).unwrap();
    assert_eq!(field.index.len(), sampled.index.len());
    let worst = sampled
        .at
        .iter()
        .map(|at| shape(*at).abs())
        .fold(0.0, f32::max);
    assert!(
        worst <= 0.25 * BAKE.cell,
        "{worst} m off the field's surface"
    );
}

#[test]
fn a_bad_bake_is_refused() {
    let bad = |bake: Bake| bake.mesh(&shape).unwrap_err();
    assert_eq!(bad(Bake { cell: 0.0, ..BAKE }), BakeError::Bad("cell"));
    assert_eq!(
        bad(Bake {
            crevice: f32::NAN,
            ..BAKE
        }),
        BakeError::Bad("crevice")
    );
    assert_eq!(bad(Bake { cell: 1e-4, ..BAKE }), BakeError::TooFine);
    assert_eq!(
        bad(Bake {
            high: Vec3::new(0.7, 0.8, 0.45),
            ..BAKE
        }),
        BakeError::Open
    );
    let lattice = BAKE.lattice().unwrap();
    assert_eq!(
        Samples::new(lattice, vec![0.0; 3]).unwrap_err(),
        BakeError::Samples {
            expected: lattice.count(),
            got: 3
        }
    );
}

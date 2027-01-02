use std::collections::BTreeMap;

use loom_solid::{Mesh, Solid};

use crate::near;

fn triangles(stl: &[u8]) -> Vec<[f32; 12]> {
    let (head, body) = stl.split_at(84);
    let (_, count) = head.split_at(80);
    let triangles: Vec<[f32; 12]> = body
        .chunks(50)
        .map(|part| {
            let numbers = part.as_chunks::<4>().0;
            std::array::from_fn(|at| f32::from_le_bytes(numbers[at]))
        })
        .collect();
    assert_eq!(
        u32::from_le_bytes(count.try_into().unwrap()),
        u32::try_from(triangles.len()).unwrap()
    );
    triangles
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "rounds to the nearest f64"
)]
const fn float(n: i128) -> f64 {
    n as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the caller asks first whether it is whole"
)]
const fn whole(x: f64) -> i128 {
    x as i128
}

fn across([a, b, c]: [[i128; 3]; 3]) -> [i128; 3] {
    let way = |to: [i128; 3]| [0, 1, 2].map(|axis| to[axis] - a[axis]);
    let (one, other) = (way(b), way(c));
    [(1, 2), (2, 0), (0, 1)].map(|(u, v)| one[u] * other[v] - one[v] * other[u])
}

/// Reads a print file as a slicer does, and asks that it is the whole skin of one body of this volume.
#[track_caller]
pub fn is_sound(stl: &[u8], volume: f64) {
    let mut edges: BTreeMap<[[i128; 3]; 2], i32> = BTreeMap::new();
    let mut six = 0;
    for triangle in triangles(stl) {
        let (normal, places) = triangle.split_at(3);
        let corners: [[f32; 3]; 3] = std::array::from_fn(|at| places.as_chunks::<3>().0[at]);
        let steps = corners.map(|place| {
            place.map(|x| {
                let steps = f64::from(x) * 2.0_f64.powi(24);
                assert_eq!(steps.fract().to_bits() << 1, 0, "{x} is between two steps");
                whole(steps)
            })
        });
        let wound = across(steps).map(float);
        let size = wound.iter().map(|part| part * part).sum::<f64>().sqrt();
        assert!(size > 0.0, "{corners:?} has no area");
        for (said, wound) in normal.iter().zip(wound) {
            let off = (f64::from(*said) - wound / size).abs();
            assert!(
                off < 1e-6,
                "{corners:?} looks along {wound:?} and not {said}"
            );
        }
        let [a, b, c] = steps;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry([from, to]).or_default() += 1;
        }
        let normal = across([[0; 3], b, c]);
        six += (0..3).map(|k| a[k] * normal[k]).sum::<i128>();
    }
    for (&[from, to], &count) in &edges {
        assert_eq!(
            (count, edges.get(&[to, from])),
            (1, Some(&1)),
            "{from:?} to {to:?}"
        );
    }
    let held = float(six) / 6.0 / 2.0_f64.powi(72);
    assert!(near(held, volume), "{held} and {volume}");
}

/// The heights at which a line along Z through a place goes into the body and out of it, as a print file holds them.
pub fn crossings(stl: &[u8], at: [f64; 2]) -> Vec<(f64, bool)> {
    let mut out: Vec<(f64, bool)> = triangles(stl)
        .iter()
        .filter_map(|triangle| {
            let places = triangle[3..].as_chunks::<3>().0;
            let corners: [[f64; 3]; 3] = std::array::from_fn(|k| places[k].map(f64::from));
            let weigh = |one: usize, next: usize| {
                let [a, b] = [one, next].map(|k| [corners[k][0] - at[0], corners[k][1] - at[1]]);
                a[0] * b[1] - a[1] * b[0]
            };
            let parts = [weigh(1, 2), weigh(2, 0), weigh(0, 1)];
            let hit = parts.iter().all(|x| *x > 0.0) || parts.iter().all(|x| *x < 0.0);
            let height = (0..3).map(|k| parts[k] * corners[k][2]).sum::<f64>();
            hit.then(|| (height / parts.iter().sum::<f64>(), parts[0] < 0.0))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[test]
fn a_print_file_holds_each_triangle_with_the_way_it_looks() {
    let block = Solid::block([1.0, 2.0, 3.0], [4.0, 6.0, 8.0]).unwrap();
    let mesh = block.mesh().unwrap();
    let stl = mesh.stl();
    assert_eq!(stl.len(), 84 + 50 * 12);
    let middle = [2.5, 4.0, 5.5];
    for (triangle, face) in triangles(&stl).iter().zip(mesh.faces()) {
        let (normal, places) = triangle.split_at(3);
        assert!(
            normal.iter().map(|x| x.abs()).sum::<f32>().to_bits() == 1.0_f32.to_bits(),
            "{normal:?} is not along an axis"
        );
        for (place, number) in places.chunks(3).zip(face) {
            let want = mesh.places()[usize::try_from(*number).unwrap()];
            assert!(
                place
                    .iter()
                    .zip(want)
                    .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-12)
            );
            let outward: f32 = (0..3).map(|k| normal[k] * (place[k] - middle[k])).sum();
            assert!(outward > 1.0, "it looks inward");
        }
    }
}

#[test]
fn a_print_file_of_nothing_says_so() {
    let stl = Mesh::default().stl();
    assert_eq!(stl, [0; 84]);
}

#[test]
fn places_that_a_print_file_would_make_one_are_one_in_the_mesh_already() {
    let step = 1.0 / 65_536.0;
    let outline = [
        [0.0, -9.0],
        [0.0, 0.0],
        [step, step],
        [2.0 * step, step],
        [9.0, -9.0],
    ];
    let solid = Solid::pulled(&outline, loom_solid::Axis::Z, 0.0, 5.0).unwrap();
    for (by, places) in [
        ([0.0; 3], 10),
        ([0.0, 1000.0, 0.0], 10),
        ([1000.0, 0.0, 0.0], 8),
        ([1000.0, 1000.0, 0.0], 6),
    ] {
        let moved = solid.moved(by).unwrap();
        assert!(moved.mesh().is_ok(), "{by:?}");
        crate::prints(&moved);
        assert_eq!(moved.mesh().unwrap().places().len(), places, "{by:?}");
    }
}

#[test]
fn a_mesh_holds_its_places_as_the_print_file_does() {
    let pin = Solid::bar([600.1, -700.2, 0.3], [603.0, -690.0, 9.0], [0.5, 0.2], 96).unwrap();
    let mesh = pin.mesh().unwrap();
    let written = triangles(&mesh.stl());
    for (triangle, face) in written.iter().zip(mesh.faces()) {
        for (place, number) in triangle[3..].chunks(3).zip(face) {
            let want = mesh.places()[usize::try_from(*number).unwrap()];
            assert!(
                place
                    .iter()
                    .zip(want)
                    .all(|(a, b)| f64::from(*a).to_bits() == b.to_bits())
            );
        }
    }
}

use crate::{
    Shape,
    brushes::SHAPES,
    shape::{Mesh, basic, carve, hull::hull},
};
use glam::Vec2;
use loom_render::{Vec3, Vertex};
use std::collections::BTreeMap;

mod seam;
mod solid;
mod wild;

fn corners((vertices, index): &Mesh) -> Vec<[&Vertex; 3]> {
    let vertex = |n: u32| usize::try_from(n).ok().and_then(|n| vertices.get(n));
    let triangles = index.as_chunks::<3>().0.iter();
    let whole = triangles.filter_map(|[a, b, c]| Some([vertex(*a)?, vertex(*b)?, vertex(*c)?]));
    whole.collect()
}

fn open_edges(mesh: &Mesh) -> usize {
    let mut places: Vec<Vec3> = Vec::new();
    let mut place = |one: &Vertex| {
        let at = Vec3::from(one.at);
        let known = places.iter().position(|place| place.distance(at) < 1e-5);
        known.unwrap_or_else(|| {
            places.push(at);
            places.len() - 1
        })
    };
    let mut edges = BTreeMap::new();
    for triangle in corners(mesh) {
        let [a, b, c] = triangle.map(&mut place);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry((from.min(to), from.max(to))).or_insert(0) +=
                i32::from(from < to) - i32::from(to < from);
        }
    }
    edges.values().filter(|count| **count != 0).count()
}

#[test]
fn a_solid_shape_has_no_gap_between_its_faces() {
    for (shape, build) in SHAPES {
        let open = open_edges(&build());
        let flat = matches!(shape, Shape::Ring | Shape::Moss);
        assert_eq!(open > 0, flat, "{shape:?}: {open} open edges");
    }
    let (vertices, mut index) = hull();
    index.truncate(index.len() - 3);
    assert_eq!(open_edges(&(vertices, index)), 3, "a lost triangle shows");
}

#[test]
fn a_texture_goes_once_around_a_round_shape_without_turning_back() {
    let round = [
        ("ball", basic::sphere(22, 14, 0.), 22_u8),
        ("fluff", basic::sphere(34, 22, 0.022), 34),
        ("rock", carve::rock(20, 13, 3, 0.86), 20),
        (
            "lathe",
            basic::lathe(&[0.4, 0.5, 0.4], 24, |_| Vec3::ONE),
            24,
        ),
    ];
    for (name, mesh, sides) in round {
        let step = 1. / f32::from(sides);
        for triangle in corners(&mesh) {
            let across = triangle.map(|one| one.uv[0]);
            let most = across.into_iter().fold(0., f32::max);
            let wide = most - across.into_iter().fold(1., f32::min);
            assert!((wide - step).abs() < 1e-5, "{name}: {wide} at {most}");
        }
        let ends = mesh.0.iter().map(|one| one.uv[0]);
        assert!(ends.fold(0., f32::max) > 0.9999, "{name}");
    }
}

#[test]
fn every_side_of_a_double_skin_faces_away_from_what_is_in_it() {
    for (name, mesh, least) in [("hull", hull(), 600), ("tent", carve::tent(), 1500)] {
        let mut faces = 0;
        for triangle in corners(&mesh) {
            let [a, b, c] = triangle.map(|one| Vec3::from(one.at));
            let out: Vec3 = triangle.iter().map(|one| Vec3::from(one.normal)).sum();
            let face = (b - a).cross(c - a);
            if face.length() > 1e-4 {
                assert!(face.dot(out) > 0., "{name}: {a} is inside out");
                faces += 1;
            }
        }
        assert!(faces > least, "{name}: {faces}");
    }
}

#[test]
fn a_texture_is_drawn_out_to_a_line_on_no_face() {
    for (shape, build) in SHAPES {
        for triangle in corners(&build()) {
            let [at, right, left] = triangle.map(|one| Vec3::from(one.at));
            let face = (right - at).cross(left - at).length();
            let [uv, right, left] = triangle.map(|one| Vec2::from(one.uv));
            let drawn = (right - uv).perp_dot(left - uv).abs();
            assert!(face < 1e-6 || drawn > face * 0.02, "{shape:?}: {at}");
        }
    }
}

#[test]
fn both_ends_of_a_round_shape_face_outwards() {
    let ends = [
        (Shape::Post, [0.5, 0.5]),
        (Shape::Cone, [0.5, 0.04]),
        (Shape::Barrel, [0.4, 0.4]),
        (Shape::Trunk, [0.8, 0.2]),
        (Shape::Flame, [0.05, 0.]),
    ];
    let built = |(shape, wide)| {
        let own = SHAPES.into_iter().find(|(one, _)| *one == shape);
        own.map(|(_, build)| (shape, wide, build()))
    };
    let ends = ends.map(built);
    assert!(ends.iter().all(Option::is_some));
    for (shape, wide, mesh) in ends.into_iter().flatten() {
        for (up, wide) in [-1_f32, 1.].into_iter().zip(wide) {
            let mut area = 0.;
            for triangle in corners(&mesh) {
                let [a, b, c] = triangle.map(|one| Vec3::from(one.at));
                if [a, b, c].iter().all(|at| (at.y - up * 0.5).abs() < 1e-6) {
                    let face = (b - a).cross(c - a).y * up;
                    assert!(face >= 0., "{shape:?}: {a} is inside out");
                    assert!(triangle.iter().all(|one| one.normal[1] * up > 0.99));
                    area += face / 2.;
                }
            }
            assert!(area >= 3. * wide * wide, "{shape:?}: {area} at {up}");
        }
    }
}

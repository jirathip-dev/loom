use std::collections::BTreeMap;

use glam::{Vec2, Vec3};
use loom_procgen::{Felt, MeshData, Model, Moves, Shape, SoftPart};

const SLACK: f32 = 1e-4;

fn part(name: &str, shape: Shape, at: Vec3, red: f32) -> SoftPart {
    SoftPart {
        name: name.to_owned(),
        shape,
        at,
        felt: Felt {
            colour: [red, 0.4, 0.2],
            ..Felt::default()
        },
        moves: Moves::default(),
    }
}

fn model() -> Model {
    Model {
        parts: vec![
            part(
                "body",
                Shape::Ball {
                    radius: Vec3::new(0.3, 0.4, 0.25),
                },
                Vec3::new(0.0, 0.4, 0.0),
                0.1,
            ),
            part(
                "arm",
                Shape::Roll {
                    radius: 0.06,
                    length: 0.3,
                },
                Vec3::new(0.35, 0.5, 0.0),
                0.2,
            ),
            part(
                "belly",
                Shape::Patch {
                    size: Vec2::new(0.2, 0.25),
                },
                Vec3::new(0.0, 0.35, 0.26),
                0.3,
            ),
        ],
    }
}

fn half_extent(shape: Shape) -> Vec3 {
    match shape {
        Shape::Ball { radius } => radius,
        Shape::Roll { radius, length } => Vec3::new(length / 2.0 + radius, radius, radius),
        Shape::Patch { size } => (size / 2.0).extend(0.005),
    }
}

fn triangles(mesh: &MeshData) -> Vec<[Vec3; 3]> {
    let at = |i: u32| mesh.at.get(usize::try_from(i).ok()?).copied();
    mesh.index
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|&[a, b, c]| Some([at(a)?, at(b)?, at(c)?]))
        .collect()
}

#[test]
fn the_same_model_gives_the_same_vertices_twice() {
    let first = model().meshes();
    let again = model().meshes();
    assert_eq!(first, again);
    let bits = |meshes: &[(MeshData, Felt)]| -> Vec<u32> {
        meshes
            .iter()
            .flat_map(|(mesh, _)| mesh.at.iter().chain(&mesh.normal))
            .flat_map(|v| v.to_array().map(f32::to_bits))
            .collect()
    };
    assert_eq!(bits(&first), bits(&again));
}

#[test]
fn every_edge_of_every_part_is_shared_by_two_triangles_wound_opposite_ways() {
    for (mesh, _) in model().meshes() {
        assert_ne!(mesh.index.len(), 0);
        assert!(mesh.index.len().is_multiple_of(3));
        let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        assert_eq!(triangles(&mesh).len() * 3, mesh.index.len());
        for &[x, y, z] in mesh.index.as_chunks::<3>().0 {
            for (a, b) in [(x, y), (y, z), (z, x)] {
                assert_ne!(a, b);
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for (&(a, b), &count) in &edges {
            assert_eq!(count, 1, "edge {a}-{b} is used {count} times one way");
            assert_eq!(edges.get(&(b, a)), Some(&1), "edge {a}-{b} has no twin");
        }
    }
}

#[test]
fn normals_and_faces_point_outward() {
    let model = model();
    for ((mesh, _), part) in model.meshes().iter().zip(&model.parts) {
        assert_eq!(mesh.normal.len(), mesh.at.len());
        for (at, normal) in mesh.at.iter().zip(&mesh.normal) {
            assert!((normal.length() - 1.0).abs() < SLACK);
            assert!(normal.dot(*at - part.at) > 0.0, "{} normal", part.name);
        }
        for [a, b, c] in triangles(mesh) {
            let face = (b - a).cross(c - a);
            assert!(face.length() > 0.0, "{} has a flat triangle", part.name);
            let middle = (a + b + c) / 3.0;
            assert!(face.dot(middle - part.at) > 0.0, "{} face", part.name);
        }
    }
}

#[test]
fn each_part_lies_inside_its_bounds() {
    let model = model();
    for ((mesh, _), part) in model.meshes().iter().zip(&model.parts) {
        let half = half_extent(part.shape);
        for at in &mesh.at {
            let off = (*at - part.at).abs();
            assert!(off.cmple(half + SLACK).all(), "{} at {at}", part.name);
        }
        let (low, high) = mesh.at.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(low, high), at| (low.min(*at), high.max(*at)),
        );
        assert!(
            (high - low).cmpgt(half).all(),
            "{} fills its bounds",
            part.name
        );
    }
}

#[test]
fn each_part_has_its_own_mesh_that_moves_with_it_alone() {
    let before = model();
    let meshes = before.meshes();
    assert_eq!(meshes.len(), before.parts.len());
    for ((_, felt), part) in meshes.iter().zip(&before.parts) {
        assert_eq!(*felt, part.felt);
    }
    let step = Vec3::new(0.1, -0.2, 0.3);
    let mut after = before.clone();
    if let Some(arm) = after.parts.get_mut(1) {
        arm.at += step;
    }
    for (k, ((old, _), (new, _))) in meshes.iter().zip(&after.meshes()).enumerate() {
        assert_eq!(old.index, new.index);
        assert_eq!(old.normal, new.normal);
        let shift = if k == 1 { step } else { Vec3::ZERO };
        for (a, b) in old.at.iter().zip(&new.at) {
            assert!((*a + shift - *b).length() < SLACK, "part {k}");
        }
    }
}

#[test]
fn height_normal_map_is_deterministic_bounded_and_sanitizes_inputs() {
    let wave = |u: f32, v: f32| {
        0.5 + 0.5 * libm::sinf(u * std::f32::consts::TAU) * libm::cosf(v * std::f32::consts::TAU)
    };
    let first = loom_procgen::height_normal_map(16, 0.1, 0.5, wave);
    let second = loom_procgen::height_normal_map(16, 0.1, 0.5, wave);
    assert_eq!(first, second);
    assert_eq!(first.size, (16, 16));
    assert_eq!(first.rgba.len(), 16 * 16 * 4);
    for px in first.rgba.as_chunks::<4>().0 {
        assert!(
            px[2] >= 128,
            "tangent-space normal z should face +Z: {px:?}"
        );
        assert!(px[3] >= 127, "alpha should respect shade_floor 0.5: {px:?}");
    }

    let flat = loom_procgen::height_normal_map(2, f32::NAN, f32::INFINITY, |_, _| f32::NAN);
    assert_eq!(flat.size, (4, 4));
    assert_eq!(flat.rgba.len(), 4 * 4 * 4);
    for px in flat.rgba.as_chunks::<4>().0 {
        assert_eq!(&px[..3], &[128, 128, 255]);
    }

    let capped = loom_procgen::height_normal_map(u32::MAX, 0.0, 0.5, |_, _| 0.5);
    assert_eq!(capped.size, (2048, 2048));
    assert_eq!(capped.rgba.len(), 2048 * 2048 * 4);
}

fn assert_vertices_in_bounds(mesh: &MeshData, radius: f32) {
    assert!(mesh.at.len() >= 24);
    assert_eq!(mesh.at.len(), mesh.normal.len());
    assert_eq!(mesh.at.len(), mesh.uv.len());
    assert_eq!(mesh.at.len(), mesh.colour.len());
    assert!(mesh.index.len() >= 36);
    assert_eq!(mesh.index.len() % 3, 0);

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let core = Vec3::splat(0.5 - radius);
    for (&v, (&n, &uv)) in mesh.at.iter().zip(mesh.normal.iter().zip(&mesh.uv)) {
        assert!(v.is_finite() && n.is_finite() && uv.is_finite());
        assert!(v.abs().max_element() <= 0.500_001);
        assert!((0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y));
        assert!((n.length() - 1.0).abs() < 1e-5);
        assert!(n.dot(v) > 0.0);
        let shell = (v - v.clamp(-core, core)).length();
        assert!((shell - radius).abs() < 1e-4);
        min = min.min(v);
        max = max.max(v);
    }
    assert!((min - Vec3::splat(-0.5)).abs().max_element() < 1e-5);
    assert!((max - Vec3::splat(0.5)).abs().max_element() < 1e-5);
}

fn outward_winding_volume(mesh: &MeshData) -> f32 {
    let mut signed_volume_6 = 0.0_f32;
    for corners in mesh.index.as_chunks::<3>().0 {
        let slots = corners.map(|i| usize::try_from(i).unwrap());
        let [a, b, c] = slots.map(|i| mesh.at[i]);
        let cross = (b - a).cross(c - a);
        assert!(cross.length_squared() > 0.0);
        assert!(cross.dot(a + b + c) > 0.0);
        assert!(slots.iter().all(|i| cross.dot(mesh.normal[*i]) > 0.0));
        signed_volume_6 += a.dot(b.cross(c));
    }
    signed_volume_6 / 6.0
}

#[test]
fn a_rounded_cubes_faces_point_out_and_stay_in_bounds() {
    for radius in [0.0_f32, 1e-9, 0.05, 0.12, 0.25, 0.49, 0.499_999, 0.5] {
        let mesh = MeshData::rounded_cube(radius).unwrap();
        assert_vertices_in_bounds(&mesh, radius);
        let volume = outward_winding_volume(&mesh);
        assert!(
            volume > 0.35 && volume <= 1.0001,
            "radius={radius} volume={volume}"
        );
        if radius == 0.0 {
            assert!((volume - 1.0).abs() < 1e-5);
        }
        if radius >= 0.5 {
            let sphere_volume = 4.0 / 3.0 * std::f32::consts::PI * 0.125;
            assert!((volume - sphere_volume).abs() < 0.03);
        }
    }
}

#[test]
fn a_rounded_cube_repeats_and_refuses_invalid_radii() {
    for radius in [0.0_f32, 0.12, 0.5] {
        assert_eq!(
            MeshData::rounded_cube(radius),
            MeshData::rounded_cube(radius)
        );
    }
    for invalid in [
        -1.0_f32,
        -0.0001,
        0.5001,
        1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        assert!(MeshData::rounded_cube(invalid).is_none());
    }
}

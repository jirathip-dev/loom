use std::collections::BTreeMap;

use glam::{DVec3, Vec2, Vec3};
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
fn each_part_is_its_own_mesh_whose_normals_and_faces_point_outward() {
    let model = model();
    let meshes = model.meshes();
    assert_eq!(meshes.len(), model.parts.len());
    for ((mesh, felt), part) in meshes.iter().zip(&model.parts) {
        assert_eq!(*felt, part.felt);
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
    for wrong in [-1.0, -0.0001, 0.5001, f32::NAN, f32::INFINITY] {
        assert_eq!(MeshData::rounded_cube(wrong), None);
    }
}

#[test]
fn a_part_is_a_stretched_ball_in_nine_bands_of_sixteen() {
    use std::f64::consts::PI;
    for part in model().parts {
        let (radius, stretch) = match part.shape {
            Shape::Ball { radius } => (radius, 0.0),
            Shape::Roll { radius, length } => (Vec3::splat(radius), f64::from(length) / 2.0),
            Shape::Patch { size } => (Vec3::new(size.x / 2.0, size.y / 2.0, 0.005), 0.0),
        };
        let radius = radius.as_dvec3();
        let ring = (1..9).flat_map(|band| (0..16).map(move |step| (band, step)));
        let ends = [(0, 0)].into_iter().chain(ring).chain([(9, 0)]);
        let model = Model {
            parts: vec![part.clone()],
        };
        let (mesh, _) = &model.meshes()[0];
        assert_eq!(mesh.at.len(), ends.clone().count());
        for (n, (band, step)) in ends.enumerate() {
            let (down, round) = (f64::from(band) * PI / 9.0, f64::from(step) * PI / 8.0);
            let way = DVec3::new(
                down.cos(),
                down.sin() * round.cos(),
                down.sin() * round.sin(),
            );
            let cap = DVec3::X * stretch * if band < 5 { 1.0 } else { -1.0 };
            let local = way * radius + cap;
            let name = format!("{} {band} {step}", part.name);
            let at = mesh.at[n].as_dvec3();
            assert!(
                at.distance(part.at.as_dvec3() + local) < 1e-6,
                "{name}: {at}"
            );
            let normal = mesh.normal[n].as_dvec3();
            let want = (way / radius).normalize();
            assert!(normal.distance(want) < 1e-4, "{name}: {normal}, not {want}");
            let uv = mesh.uv[n].as_dvec2();
            assert!(
                (uv.x - local.x - local.z).abs() < 1e-6 && (uv.y - local.y).abs() < 1e-6,
                "{name}: {uv}"
            );
            assert_eq!(mesh.colour[n], [255; 4]);
        }
    }
}

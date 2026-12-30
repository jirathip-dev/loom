use crate::soft::{Cover, Slice, Soft};
use crate::{Cloth, Panel, Part, Quat, Shape};
use glam::Vec3;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

fn placed(cover: &Cover, soft: &Soft) -> Vec<Vec3> {
    let each = cover.corners.iter();
    each.map(|on| on.blend(soft.rest())).collect()
}

fn faces<'a>(cover: &'a Cover, at: &'a [Vec3]) -> impl Iterator<Item = [Vec3; 3]> + 'a {
    let corner = |of: u32| at[usize::try_from(of).unwrap()];
    cover.faces.iter().map(move |face| face.map(corner))
}

fn volume(cover: &Cover, at: &[Vec3]) -> f32 {
    let each = faces(cover, at).map(|[a, b, c]| a.dot(b.cross(c)) / 6.0);
    each.sum()
}

fn closes(cover: &Cover, at: &[Vec3]) -> bool {
    let key = |at: Vec3| {
        at.to_array()
            .map(|x| format!("{:.4}", x + 1e-7).replace("-0.0000", "0.0000"))
    };
    let mut sides = BTreeMap::new();
    for face in faces(cover, at) {
        let [a, b, c] = face.map(key);
        if a == b || b == c || c == a {
            return false;
        }
        for side in [(a.clone(), b.clone()), (b, c.clone()), (c, a)] {
            *sides.entry(side).or_insert(0) += 1;
        }
    }
    let back = |(a, b): &([String; 3], [String; 3])| sides.get(&(b.clone(), a.clone()));
    sides
        .iter()
        .all(|(side, count)| *count == 1 && back(side) == Some(&1))
}

fn stuffed(shape: Shape, grain: f32) -> (Cover, Vec<Vec3>) {
    let soft = Soft::stuffed([shape], grain);
    let covers = soft.covers();
    assert_eq!(covers.len(), 1);
    let cover = covers[0].clone();
    assert_eq!(cover.thick, None);
    let at = placed(&cover, &soft);
    assert!(closes(&cover, &at), "{shape:?}");
    (cover, at)
}

fn like(one: f32, other: f32) {
    assert!((one / other - 1.0).abs() < 2e-4, "{one} {other}");
}

fn round(radius: f32, least: f32) -> f32 {
    let quarter = (PI * 0.25 * (radius / 4e-4).sqrt()).ceil();
    (quarter * 4.0).max(least)
}

fn count(of: f32) -> usize {
    (0..=u8::MAX)
        .find(|own| f32::from(*own) >= of)
        .unwrap()
        .into()
}

fn ring(count: f32) -> f32 {
    count * 0.5 * (TAU / count).sin()
}

#[test]
fn a_round_part_has_rings_from_tip_to_tip() {
    for (radius, sides) in [(0.03125, 32.0), (0.125, 56.0), (0.5, 112.0), (4.0, 252.0)] {
        assert_eq!(sides, round(radius, 32.0).min(252.0));
        let (cover, at) = stuffed(Shape::Ball { radius }, radius * 0.5);
        let (rows, wide) = (count(sides * 0.5), count(sides));
        let told = (at.len(), cover.faces.len());
        assert_eq!(told, ((rows - 1) * wide + 2, (rows - 1) * wide * 2));
        for at in &at {
            assert!((at.length() / radius - 1.0).abs() < 1e-5, "{at}");
        }
        let turn = |row: usize| PI * 2.0 * f32::from(u8::try_from(row).unwrap()) / sides;
        let slices = (0..rows).map(|row| {
            let [one, next] = [row, row + 1].map(|row| turn(row).sin());
            (turn(row).cos() - turn(row + 1).cos()) * (one * one + one * next + next * next) / 3.0
        });
        let whole = slices.sum::<f32>() * ring(sides);
        like(volume(&cover, &at) / radius.powi(3), whole);
    }

    let shape = Shape::Capsule {
        half: 0.5,
        radius: 0.25,
    };
    let (cover, at) = stuffed(shape, 0.5);
    let (wide, rows) = (count(round(0.25, 32.0)), count(round(0.25, 32.0)) / 2);
    assert_eq!(wide, 80);
    assert_eq!(at.len(), (rows - 1 + 4) * wide + 2);
    assert_eq!(cover.faces.len(), (rows - 1) * wide * 2 + 4 * wide * 2);
    for at in &at {
        let core = Vec3::Y * at.y.clamp(-0.5, 0.5);
        assert!((at.distance(core) - 0.25).abs() < 1e-5, "{at}");
    }
    let middle = at.iter().filter(|at| at.y.abs() < 1e-5).count();
    assert_eq!(middle, wide, "one ring in the very middle");
}

#[test]
fn a_flat_side_is_laid_as_finely_as_it_gives() {
    let half = Vec3::new(1.0, 0.5, 0.25);
    let (cover, at) = stuffed(Shape::Block { half }, 1.0);
    assert_eq!((at.len(), cover.faces.len()), (62, 56));
    like(volume(&cover, &at), 1.0);
    for at in &at {
        let far = at.abs() / half;
        assert!((far.max_element() - 1.0).abs() < 1e-5, "{at}");
    }
    for [a, b, c] in faces(&cover, &at) {
        let out = (b - a).cross(c - a).normalize();
        assert!(out.dot((a + b + c) / 3.0) > 0.2, "{a} {b} {c}");
        assert!(out.abs().max_element() > 0.9999);
    }

    let shape = Shape::Drum {
        half: 0.5,
        radius: 0.25,
    };
    let (cover, at) = stuffed(shape, 0.5);
    let sides = round(0.125, 32.0);
    assert_eq!(at.len(), (1 + count(sides)) * 2 + 5 * count(sides));
    like(volume(&cover, &at), ring(sides) * 0.0625);

    let (cover, at) = stuffed(Shape::Block { half: Vec3::ONE }, 0.05);
    assert_eq!(at.len() % 6, 0);
    assert!(at.len() <= 17 * 17 * 6, "{}", at.len());
    assert!(cover.faces.len() <= 16 * 16 * 12);
}

#[test]
fn each_part_lies_where_it_was_put() {
    let turn = Quat::from_rotation_z(0.5);
    let far = Part {
        at: Vec3::new(1.0, 0.25, 0.0),
        turn,
        ..Part::from(Shape::Block {
            half: Vec3::new(0.5, 0.25, 0.25),
        })
    };
    let first = Part {
        at: Vec3::X * 0.5,
        ..Part::from(Shape::Ball { radius: 0.25 })
    };
    let soft = Soft::stuffed([first, far], 0.25);
    let covers = soft.covers();
    assert_eq!(covers.len(), 2);
    let at = placed(&covers[1], &soft);
    let middle = at.iter().sum::<Vec3>() / f32::from(u16::try_from(at.len()).unwrap());
    assert!(
        middle.distance(Vec3::new(0.5, 0.25, 0.0)) < 1e-4,
        "{middle}"
    );
    let own = at
        .iter()
        .map(|at| turn.inverse() * (*at - Vec3::new(0.5, 0.25, 0.0)));
    let far = own.fold(Vec3::ZERO, Vec3::max);
    assert!(far.distance(Vec3::new(0.5, 0.25, 0.25)) < 1e-4, "{far}");
}

#[test]
fn a_stem_has_a_ring_at_each_cut_and_a_lid_at_each_end() {
    for (rough, size, count) in [
        (false, 0.5, 56.0),
        (true, 0.5, 28.0),
        (false, 0.03125, 16.0),
        (false, 0.015_625, 12.0),
        (true, 0.015_625, 6.0),
    ] {
        let slice = |x: f32| Slice {
            at: Vec3::X * x,
            wide: size,
            thick: size * 0.5,
        };
        let mut soft = Soft::bendy([slice(0.0), slice(size * 4.0)], Vec3::Z, 500.0, 2);
        soft.rough = rough;
        let covers = soft.covers();
        assert_eq!(covers.len(), 1);
        let at = placed(&covers[0], &soft);
        assert_eq!(covers[0].thick, None);
        assert!(closes(&covers[0], &at), "{rough}");
        let [_, wide, _] = soft.row().unwrap().rims[0];
        assert_eq!(at[1], wide.blend(soft.rest()), "a ring starts at its width");
        like(volume(&covers[0], &at), ring(count) * size.powi(3) * 0.5);
        let tips = at.iter().filter(|at| at.y.hypot(at.z) < 1e-6 * size);
        assert_eq!(tips.count(), 2);
        for at in at.iter().filter(|at| at.y.hypot(at.z) >= 1e-6 * size) {
            let round = (at.z / 0.5).hypot(at.y / 0.25) / size;
            assert!((round - 1.0).abs() < 1e-4, "{at}");
        }
    }
}

#[test]
fn a_cloth_is_its_own_triangles_and_half_as_thick_to_either_side() {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    for (told, thick) in [(0.01, 0.005), (0.0005, 0.00025), (1e-5, 5e-6)] {
        let of = Cloth {
            thick: told,
            grain: 0.5,
            ..Cloth::default()
        };
        let mut soft = Soft::cloth([Panel::Four(corners)], of);
        soft.thin = told;
        let covers = soft.covers();
        assert_eq!(covers.len(), 1);
        assert_eq!(covers[0].thick, Some(thick));
        assert_eq!(placed(&covers[0], &soft), soft.rest());
        assert_eq!(covers[0].faces.len(), soft.faces().len());
        let at = placed(&covers[0], &soft);
        let ups: Vec<f32> = faces(&covers[0], &at)
            .map(|[a, b, c]| (b - a).cross(c - a).y)
            .collect();
        assert!(ups.iter().all(|up| up * ups[0] > 0.0));
    }
}

#[test]
fn a_stem_is_as_round_as_its_widest_way_needs_whichever_that_is() {
    let sides = |wide: f32, thick: f32| {
        let slice = |x: f32| Slice {
            at: Vec3::X * x,
            wide,
            thick,
        };
        let soft = Soft::bendy([slice(0.0), slice(2.0)], Vec3::Z, 500.0, 1);
        let first = soft.covers()[0].faces.len();
        first / (2 * soft.row().unwrap().rims.len())
    };
    assert_eq!(sides(0.5, 0.01), 56);
    assert_eq!(sides(0.01, 0.5), sides(0.5, 0.01));
}

#[test]
fn a_bendy_thing_is_flat_only_where_its_thin_way_is() {
    for (wide, thick, flat) in [
        (0.04, 0.0025, true),
        (0.0025, 0.04, true),
        (0.04, 0.0035, false),
        (0.02, 0.02, false),
    ] {
        let slices = [0.0, 1.0].map(|at| Slice {
            at: Vec3::X * at,
            wide,
            thick,
        });
        let covers = Soft::bendy(slices, Vec3::Z, 500.0, 2).covers();
        assert_eq!(covers[0].flat, flat, "{wide} {thick}");
    }
}

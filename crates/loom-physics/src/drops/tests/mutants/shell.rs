use crate::drops::path::Path;
use crate::drops::shell::{Place, Shell};
use crate::soft::{Bound, Cover, SoftId};
use glam::{DVec3, Vec3};

const REACH: f32 = 9.0;

fn covered(nodes: &[Vec3], faces: &[[u32; 3]], thick: Option<f32>) -> Shell {
    let corner = |at: u32| {
        let mut on = Bound::default();
        (on.nodes[0], on.shares[0]) = (at, 1.0);
        on
    };
    let cover = Cover {
        corners: (0..).take(nodes.len()).map(corner).collect(),
        faces: faces.to_vec(),
        thick,
    };
    Shell::new(SoftId { slot: 1, born: 2 }, cover, nodes)
}

fn plate(high: f32) -> [Vec3; 3] {
    [(0.0, 0.0), (0.0, 4.0), (4.0, 0.0)].map(|(x, z)| Vec3::new(x, high, z))
}

fn one(high: f32, thick: Option<f32>) -> Shell {
    covered(&plate(high), &[[0, 1, 2]], thick)
}

fn at(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn seen(shell: &Shell, from: DVec3, reach: f32) -> Option<Place> {
    shell.nearest(from, from, 0.0, reach)
}

fn near(one: Vec3, other: Vec3) {
    assert!(one.distance(other) < 1e-5, "{one} {other}");
}

fn cube() -> Shell {
    let nodes: Vec<Vec3> = (0..8_u8)
        .map(|at| {
            let side = |by: u8| if at & by == 0 { -2.0 } else { 2.0 };
            Vec3::new(side(1), side(2), side(4))
        })
        .collect();
    let sides = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let faces = sides.map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
    covered(&nodes, faces.as_flattened(), None)
}

#[test]
fn a_place_is_found_as_far_as_it_is_looked_for() {
    let shell = one(0.0, None);
    for (reach, found) in [(5.0, true), (3.0, true), (2.9, false)] {
        let place = seen(&shell, at(1.0, 3.0, 1.0), reach);
        assert_eq!(place.is_some(), found, "{reach}");
        if let Some(place) = place {
            assert_eq!((place.off, place.way, place.out), (3.0, Vec3::Y, Vec3::Y));
        }
    }
    let sheet = one(0.0, Some(0.5));
    let place = seen(&sheet, at(1.0, 0.75, 1.0), 0.25).unwrap();
    assert_eq!(place.off, 0.25);
    assert!(seen(&sheet, at(1.0, 0.76, 1.0), 0.25).is_none());
}

#[test]
fn what_is_deep_in_it_finds_the_nearest_way_out() {
    let shell = cube();
    let place = seen(&shell, at(0.5, 1.0, 0.25), 0.0).unwrap();
    assert_eq!((place.off, place.way), (-1.0, Vec3::Y));
    assert!(place.out.y > 0.6);
    for (from, holds) in [
        (at(0.0, 0.0, 0.0), true),
        (at(2.0, 2.0, 2.0), true),
        (at(2.1, 0.0, 0.0), false),
        (at(0.0, -2.1, 0.0), false),
        (at(0.0, 0.0, 2.1), false),
    ] {
        assert_eq!(shell.may_hold(from), holds, "{from}");
    }
    assert!(!one(0.0, Some(0.5)).may_hold(at(1.0, 0.0, 1.0)));

    let slab = [
        plate(0.0),
        [(0.0, -1.0), (4.0, 3.0), (0.0, 3.0)].map(|(x, y)| Vec3::new(x, y, 4.0 - x)),
    ];
    let slab = covered(slab.as_flattened(), &[[3, 4, 5], [0, 1, 2]], None);
    let place = seen(&slab, at(0.25, -0.125, 0.25), 0.0).unwrap();
    assert_eq!((place.off, place.out), (-0.125, Vec3::Y));
}

#[test]
fn a_sheet_is_seen_from_the_side_the_eye_is_on() {
    let sheet = one(0.0, Some(0.5));
    for (high, eye, off, up) in [
        (0.75, 1.0, 0.25, 1.0),
        (-0.75, -1.0, 0.25, -1.0),
        (-0.25, 0.25, -0.75, 1.0),
        (0.25, -0.25, -0.75, -1.0),
        (-0.25, -1.0, -0.25, -1.0),
        (0.0, 1.0, -0.5, 1.0),
        (0.0, -1.0, -0.5, -1.0),
    ] {
        let place = sheet.nearest(at(1.0, high, 1.0), at(1.0, eye, 1.0), 0.0, REACH);
        let place = place.unwrap();
        let what = format!("{high} {eye} {place:?}");
        assert_eq!(place.off, off, "{what}");
        assert_eq!(
            (place.out, place.way),
            (Vec3::Y * up, Vec3::Y * up),
            "{what}"
        );
    }
}

#[test]
fn beside_an_edge_the_way_out_is_the_way_to_the_point_and_above_it_even() {
    let shell = one(0.0, None);
    let place = seen(&shell, at(-1.0, 1.0, 1.0), REACH).unwrap();
    near(place.out, Vec3::new(-1.0, 1.0, 0.0).normalize());
    let place = seen(&shell, at(-4e-6, 4e-6, 1.0), REACH).unwrap();
    assert_eq!(place.out, Vec3::Y, "it is as good as on it");

    let nodes = [
        Vec3::Y,
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, -1.0),
        Vec3::new(-1.0, 0.0, -1.0),
        Vec3::new(-1.0, 0.0, 1.0),
    ];
    let hat = covered(&nodes, &[[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1]], None);
    let slope = Vec3::new(1.0, 1.0, 0.0).normalize();
    let from = Vec3::new(0.5, 0.5, 0.0) + slope * 0.25;
    let place = seen(&hat, from.as_dvec3(), REACH).unwrap();
    near(place.way, slope);
    let rim = |z: f32| Vec3::new(1.0, 2.0, z).normalize();
    near(
        place.out,
        (Vec3::Y * 0.5 + (rim(1.0) + rim(-1.0)) * 0.25).normalize(),
    );
    let two = covered(&plate(0.0), &[[0, 1, 2], [0, 2, 1]], None);
    let place = seen(&two, at(1.0, 1.0, 1.0), REACH).unwrap();
    assert_eq!(
        place.out,
        Vec3::Y,
        "its two sides have no way out between them"
    );
}

#[test]
fn at_a_sharp_edge_a_point_outside_is_not_taken_for_one_in_it() {
    let nodes = [
        Vec3::NEG_Z,
        Vec3::Z,
        Vec3::new(-4.0, 1.0, 0.0),
        Vec3::new(-4.0, -1.0, 0.0),
    ];
    let [upper, lower] = [[0, 2, 1], [0, 1, 3]];
    for faces in [[upper, lower], [lower, upper]] {
        let wedge = covered(&nodes, &faces, None);
        for y in [-1.0, 1.0] {
            let place = seen(&wedge, at(0.5, y, 0.0), REACH).unwrap();
            assert!(place.off > 0.9, "{faces:?} {y} {place:?}");
        }
    }
}

#[test]
fn its_box_holds_it_all_through_the_tick_with_what_it_is_thick() {
    for (thick, off) in [(None, 0.0), (Some(0.5), 0.5)] {
        let mut shell = one(0.0, thick);
        shell.go(None, &plate(3.0));
        let right = [DVec3::splat(-off), at(4.0 + off, 3.0 + off, 4.0 + off)];
        assert_eq!(shell.room(), right);
        assert!(shell.moves);
        shell.go(None, &plate(3.0));
        assert!(!shell.moves);
        assert_eq!(shell.room()[0].y, 3.0 - off);
    }
}

#[test]
fn a_ball_touches_it_where_both_are_by_then() {
    let mut shell = one(0.0, None);
    shell.go(None, &plate(4.0));
    let path = Path::straight(at(1.0, 4.5, 1.0), Vec3::NEG_Y * 2.0);
    let (share, place) = shell.meets(&path, 0.5, [0.25, 0.75]).unwrap();
    assert!((share - 0.75).abs() < 1e-5, "{share}");
    assert!((place.off - 0.5).abs() < 1e-5, "{place:?}");
    assert_eq!(shell.speed(&place), Vec3::Y * 4.0);
    let leaves = Path::straight(at(1.0, 2.5, 1.0), Vec3::Y * 3.0);
    assert!(shell.meets(&leaves, 0.5, [0.5, 1.0]).is_none());
    let stays = Path::straight(at(1.0, 2.5, 1.0), Vec3::Y);
    assert!(shell.meets(&stays, 0.5, [0.5, 1.0]).is_some());
    let falls = Path::straight(at(1.0, 2.0, 1.0), Vec3::NEG_Y * 2.0);
    let sheet = one(0.0, Some(0.25));
    let (share, place) = sheet.meets(&falls, 0.5, [0.0, 1.0]).unwrap();
    assert!((share - 0.625).abs() < 1e-5, "{share}");
    assert!((place.off - 0.5).abs() < 1e-5, "{place:?}");

    let still = one(0.0, None);
    for up in [1.0_f32, -1.0] {
        let path = Path::straight(at(1.0, f64::from(1.5 * up), 1.0), Vec3::NEG_Y * up);
        let (share, place) = still.meets(&path, 0.5, [0.0, 1.0]).unwrap();
        assert!((share - 1.0).abs() < 1e-5, "{share} {place:?}");
    }
}

#[test]
fn a_ball_meets_whichever_corner_comes_at_it() {
    let from = plate(0.0);
    for corner in 0..3 {
        let mut to = from;
        to[corner].y = 4.0;
        let mut shell = one(0.0, None);
        shell.go(None, &to);
        let over = from[corner] * 0.75 + Vec3::new(0.25, 2.0, 0.25);
        let path = Path::straight(over.as_dvec3(), Vec3::X * 0.125);
        let (share, _) = shell.meets(&path, 0.5, [0.0, 1.0]).unwrap();
        let off = |share: f32| {
            let at = path.at(share);
            shell.nearest(at, at, share, REACH).unwrap().off
        };
        assert!((off(share) - 0.5).abs() < 1e-5, "{corner} {share}");
        assert!(share > 0.3 && share < 0.9, "{corner} {share}");
        for early in [0.25, 0.5, 0.75, 0.95] {
            assert!(off(share * early) > 0.5, "{corner} {share} {early}");
        }
    }
}

#[test]
fn a_ball_in_it_touches_it_at_once_and_a_point_gets_out() {
    let shell = cube();
    let out = Path::straight(at(0.5, 1.5, 0.25), Vec3::Y * 2.0);
    let whens = [0.0, 1.0];
    let (share, place) = shell.meets(&out, 0.125, whens).unwrap();
    assert_eq!((share, place.off), (0.0, -0.5));
    assert!(shell.meets(&out, 0.0, whens).is_none());
    let into = Path::straight(at(0.5, 3.0, 0.25), Vec3::NEG_Y * 2.0);
    let (share, place) = shell.meets(&into, 0.0, whens).unwrap();
    assert!((share - 0.5).abs() < 1e-6 && place.out.y > 0.5, "{share}");
}

#[test]
fn its_mark_names_it_and_every_place_it_came_to() {
    let mut shell = one(0.0, None);
    shell.go(None, &plate(3.0));
    let each = plate(3.0).into_iter().flat_map(|at| at.to_array());
    let right = [1, 2].into_iter().chain(each.map(f32::to_bits));
    assert!(shell.mark().eq(right));
}

#[test]
fn what_lies_on_it_goes_as_its_corners_do_and_stays_on_its_side() {
    let mut sheet = one(0.0, Some(0.5));
    sheet.go(None, &plate(3.0));
    for up in [1.0_f32, -1.0] {
        let deep = at(1.0, f64::from(3.0 - 0.25 * up), 1.0);
        let place = sheet.lies(deep, Vec3::Y * up, 1.0).unwrap();
        assert_eq!((place.off, place.out), (-0.75, Vec3::Y * up));
        let speeds = [Vec3::X, Vec3::Y * 2.0, Vec3::Z * 4.0];
        let goes = sheet.goes(deep, Vec3::Y * up, &speeds);
        assert_eq!(goes, Some(Vec3::new(0.5, 0.5, 1.0)));
    }
    assert!(sheet.lies(at(1.0, 3.6, 1.0), Vec3::Y, 1.0).is_none());
}

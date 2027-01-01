use crate::soft::apart::{Boxed, Corner, Rim};
use crate::soft::strip::{Rib, Strip};
use crate::soft::{Bound, Cross, crosses};
use glam::DVec3;

const FACES: u32 = 1 << 19;
const THICK: f64 = 0.0625;

fn strip(ends: &[[DVec3; 2]]) -> Strip {
    let rib = |(name, ends): (u32, &[DVec3; 2])| Rib {
        name,
        on: [Bound::default(); 2],
        ends: *ends,
        goes: [DVec3::ZERO; 2],
        thick: THICK,
        met: true,
        starts: true,
    };
    Strip {
        ribs: (0..).zip(ends).map(rib).collect(),
        round: false,
        ..Strip::default()
    }
}

fn flat() -> Strip {
    let to = |x: f64, y: f64| DVec3::new(x, y, 2.0);
    strip(&[[to(0.0, 0.0), to(1.0, 0.0)], [to(0.0, 1.0), to(1.0, 1.0)]])
}

fn stood(tip: DVec3) -> Strip {
    let to = |x: f64, y: f64, z: f64| tip + DVec3::new(x, y, z);
    strip(&[
        [tip, to(0.0, 0.25, 0.5)],
        [to(0.125, 0.0, 0.5), to(0.125, 0.25, 1.0)],
    ])
}

fn tip_on(face: &Strip, tip: DVec3, side: Option<DVec3>) -> Cross {
    let found = crosses([face, &stood(tip)], 0.3, &|_| side);
    let own = found.into_iter().find(|own| own.names == [FACES, 0]);
    own.unwrap()
}

#[test]
fn a_corner_finds_the_nearest_place_of_a_face_that_is_twisted() {
    let corners = [
        [DVec3::ZERO, DVec3::new(1.0, 0.0, 0.3)],
        [DVec3::new(0.0, 1.0, 0.4), DVec3::new(1.0, 1.2, -0.2)],
    ];
    let face = strip(&corners);
    let steps = || (0..=60_u8).map(|step| f64::from(step) / 60.0);
    for (x, y) in [(0.3, 0.2), (0.7, 0.8), (0.5, 0.6), (0.9, 0.3), (0.2, 0.9)] {
        let tip = DVec3::new(x, y, 0.3);
        let own = tip_on(&face, tip, None);
        let far = own.gap + THICK * 2.0;
        assert!((face.at(own.on[0]).distance(tip) - far).abs() < 1e-9);
        for (along, aside) in steps().flat_map(|one| steps().map(move |next| (one, next))) {
            let [from, to] = corners.map(|[one, next]| one.lerp(next, aside));
            let least = from.lerp(to, along).distance(tip);
            assert!(far < least + 1e-4, "{tip}: {far} and {least}");
        }
    }
}

#[test]
fn only_over_a_face_and_not_past_its_rim_is_there_another_side_to_be_on() {
    for (x, turned) in [
        (0.25, true),
        (1e-4 * 0.5, true),
        (0.0, true),
        (-1e-4, false),
        (-0.03, false),
    ] {
        let own = tip_on(&flat(), DVec3::new(x, 0.5, 2.0625), Some(DVec3::NEG_Z));
        assert_eq!(own.normal.z < 0.0, turned, "{x}: {own:?}");
    }
}

#[test]
fn a_side_is_held_to_only_where_it_is_the_other_one_and_they_are_in_each_other() {
    for (high, side, up) in [
        (0.0625, DVec3::NEG_Z, -1.0),
        (0.0625, DVec3::X, 1.0),
        (0.125, DVec3::NEG_Z, 1.0),
    ] {
        let own = tip_on(&flat(), DVec3::new(0.25, 0.5, 2.0 + high), Some(side));
        assert!(own.normal.distance(DVec3::Z * up) < 1e-12, "{own:?}");
    }
}

#[test]
fn two_edges_that_go_right_through_each_other_are_pushed_square_to_both() {
    let other = [-0.5, 0.5].map(|x| {
        let at = DVec3::new(x, 0.25, 2.0);
        [at - DVec3::new(0.0, 0.0, 0.5), at]
    });
    let found = crosses([&flat(), &strip(&other)], 0.1, &|_| None);
    let through =
        |own: &&Cross| own.names.iter().all(|name| *name < FACES) && own.gap < -THICK * 1.99;
    let through: Vec<&Cross> = found.iter().filter(through).collect();
    assert!(!through.is_empty(), "{found:?}");
    for own in through {
        assert!((own.normal.z.abs() - 1.0).abs() < 1e-12, "{own:?}");
    }
}

#[test]
fn two_boxes_meet_only_if_they_do_so_along_each_way() {
    let boxed = |at: DVec3, by: DVec3| {
        let rim = Rim {
            aside: 0.0,
            thick: 0.25,
        };
        Boxed::of(&[Corner { at, by, rim }], 0.25)
    };
    let one = boxed(DVec3::ZERO, DVec3::ZERO);
    for way in DVec3::AXES {
        for (far, by, meets) in [
            (1.0, 0.0, true),
            (1.5, 0.0, false),
            (3.0, -2.0, true),
            (3.0, 1.0, false),
        ] {
            for sign in [1.0, -1.0] {
                let other = boxed(way * far * sign, way * by * sign);
                assert_eq!(one.meets(&other), meets, "{way} {far} {by}");
                assert_eq!(other.meets(&one), meets, "{way} {far} {by}");
            }
        }
    }
}

use crate::cloth::strain;
use crate::{flat, run};
use loom_physics::{Cloth, Panel, Quat, Soft, Vec3, World};

type Corners = [(f32, f32); 4];

const GRAINS: [f32; 6] = [1.0, 0.4, 0.13, 0.1, 0.05, 0.02];
const HOLLOW: [(&str, Corners); 8] = [
    ("a dart", [(0.0, 0.0), (1.0, 0.0), (0.2, 0.2), (0.0, 1.0)]),
    (
        "a chevron",
        [(0.0, 0.0), (0.5, 0.4), (1.0, 0.0), (0.5, 1.0)],
    ),
    (
        "a deep chevron",
        [(0.0, 0.5), (1.0, 0.0), (0.2, 0.5), (1.0, 1.0)],
    ),
    (
        "a deep dart",
        [(0.0, 0.0), (1.0, 0.3), (0.1, 0.1), (0.3, 1.0)],
    ),
    (
        "a splinter",
        [(0.0, 0.0), (1.0, 0.0), (0.05, 0.02), (0.0, 1.0)],
    ),
    (
        "one just hollow",
        [(0.0, 0.0), (1.0, 0.0), (0.499, 0.499), (0.0, 1.0)],
    ),
    (
        "one with a straight side",
        [(0.0, 0.0), (1.0, 0.0), (0.5, 0.5), (0.0, 1.0)],
    ),
    (
        "one just full",
        [(0.0, 0.0), (1.0, 0.0), (0.501, 0.501), (0.0, 1.0)],
    ),
];
const FULL: [(&str, Corners); 3] = [
    ("a square", [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    (
        "a wedge",
        [(0.0, 0.0), (1.0, 0.0), (0.52, 1.0), (0.48, 1.0)],
    ),
    ("a kite", [(0.0, 0.0), (0.7, 0.2), (1.0, 1.0), (0.2, 0.7)]),
];

fn wide(corners: &Corners) -> f32 {
    let next = corners.iter().cycle().skip(1);
    let each = corners.iter().zip(next);
    let sum: f32 = each.map(|((x, z), (u, w))| x * w - u * z).sum();
    sum.abs() * 0.5
}

fn ways(corners: &Corners) -> Vec<Corners> {
    let mut back = *corners;
    back.reverse();
    let turned = |of: Corners| {
        (0..4).map(move |by| {
            let mut own = of;
            own.rotate_left(by);
            own
        })
    };
    turned(*corners).chain(turned(back)).collect()
}

fn made(corners: &[[Vec3; 4]], grain: f32) -> Soft {
    let of = Cloth {
        grain,
        ..Cloth::default()
    };
    Soft::cloth(corners.iter().copied(), of)
}

fn laid(corners: &Corners) -> [Vec3; 4] {
    corners.map(|(x, z)| Vec3::new(x, 0.0, z))
}

fn outs(soft: &Soft) -> Vec<Vec3> {
    let at = |node: u32| soft.places()[usize::try_from(node).unwrap()];
    let each = soft.faces().iter().map(|face| {
        let [a, b, c] = face.map(at);
        (b - a).cross(c - a) * 0.5
    });
    each.collect()
}

fn fits(name: &str, corners: &Corners) {
    let area = wide(corners);
    for (way, corners) in ways(corners).iter().enumerate() {
        for grain in GRAINS {
            let soft = made(&[laid(corners)], grain);
            let what = format!("{name}, way {way}, grain {grain}");
            let mass = soft.mass() / (area * 0.15);
            assert!((mass - 1.0).abs() < 0.001, "{what}: {mass} of its mass");
            let up = if way < 4 { -1.0 } else { 1.0 };
            for out in outs(&soft) {
                assert!(out.y * up > 1e-9, "{what}: {out}");
            }
        }
    }
}

fn arrow(angle: f32, deep: f32, arms: [f32; 2]) -> Corners {
    let (z, x) = (angle * 0.5).to_radians().sin_cos();
    let [one, other] = arms;
    [
        (0.0, 0.0),
        (x * one, z * one),
        (-deep, 0.0),
        (x * other, -z * other),
    ]
}

fn strays(mut soft: Soft, rough: bool) -> f32 {
    soft.rough = rough;
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(soft.clone().placed(Vec3::Y, Quat::IDENTITY));
    let mut most = 0.0_f32;
    for _ in 0..12 {
        run(&mut world, 10, &flat);
        let each = world.soft(id).unwrap().places().iter().zip(soft.places());
        let off = each.map(|(now, rest)| now.distance(*rest + Vec3::Y));
        most = off.fold(most, f32::max);
    }
    most
}

#[test]
fn a_panel_weighs_what_is_between_its_corners_and_lies_nowhere_on_itself() {
    for (name, corners) in HOLLOW.iter().chain(&FULL) {
        fits(name, corners);
    }
}

#[test]
fn a_corner_may_be_bent_inward_at_any_angle() {
    for angle in [
        2.0, 30.0, 89.0, 89.99, 90.0, 90.01, 91.0, 150.0, 177.0, 177.2, 179.9, 180.0,
    ] {
        for (deep, arms) in [(0.02, [1.0; 2]), (0.3, [1.0; 2]), (0.3, [1.0, 0.4])] {
            let name = format!("{angle} degrees, {deep} deep, arms {arms:?}");
            fits(&name, &arrow(angle, deep, arms));
        }
    }
}

fn all_stay(grain: f32, rough: bool) {
    let arrows = [2.0, 60.0, 89.9, 90.1, 177.2].map(|angle| arrow(angle, 0.2, [1.0; 2]));
    let hollow = HOLLOW.iter().map(|(_, corners)| *corners);
    for corners in hollow.chain(arrows) {
        let off = strays(made(&[laid(&corners)], grain), rough);
        assert!(off < 1e-4, "{corners:?}: off by {off}");
    }
}

#[test]
fn one_with_a_corner_bent_inward_stays_as_it_is_made() {
    all_stay(0.1, false);
}

#[test]
fn so_does_a_fine_one() {
    all_stay(0.05, false);
}

#[test]
fn so_does_a_rough_one() {
    all_stay(0.1, true);
}

#[test]
fn a_narrow_one_stays_as_it_is_made() {
    let of = Cloth {
        grain: 0.1,
        ..Cloth::default()
    };
    for high in [0.001, 0.0035, 0.01, 0.02, 0.05] {
        let [from, to] = [Vec3::ZERO, Vec3::X * 1.2];
        let [near, far] = [from, to].map(|at| at + Vec3::Z * high);
        let forms = [
            Panel::from([from, to - Vec3::X * 0.2 + Vec3::Z * high, Vec3::X * -0.2]),
            Panel::from([from, to, near]),
            Panel::from([from, to, far, near]),
        ];
        for (at, form) in forms.into_iter().enumerate() {
            for rough in [false, true] {
                let off = strays(Soft::cloth([form], of), rough);
                assert!(off < 1e-4, "form {at}, {high} m, rough {rough}: {off}");
            }
        }
    }
}

#[test]
fn one_beside_a_hollow_one_is_sewn_to_it_all_along() {
    let hollow = laid(&HOLLOW[0].1);
    let beside = [
        [(0.0, 0.0), (1.0, 0.0), (1.0, -0.5), (0.0, -0.5)],
        [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.2, 0.2)],
    ];
    for grain in GRAINS {
        let each = [hollow, laid(&beside[0]), laid(&beside[1])];
        let soft = made(&each, grain);
        let area = wide(&HOLLOW[0].1) + wide(&beside[0]) + wide(&beside[1]);
        let mass = soft.mass() / (area * 0.15);
        assert!((mass - 1.0).abs() < 0.001, "grain {grain}: {mass}");
        let mut seen = std::collections::BTreeSet::new();
        for at in soft.places() {
            assert!(
                seen.insert(at.to_array().map(|on| (on * 1e4).round().to_bits())),
                "grain {grain}: two places at {at}"
            );
        }
    }
}

#[test]
fn a_bent_one_is_no_hollow_one() {
    for lift in [0.1, 0.5, 1.0, 3.0] {
        for grain in [0.1, 0.05] {
            let bent = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, lift, 1.0), Vec3::Z];
            let soft = made(&[bent], grain);
            let outs = outs(&soft);
            let near = outs.iter().all(|out| out.dot(outs[0]) > 0.0);
            assert!(near, "lifted by {lift}, it is folded");
            let along = soft.places().iter().filter(|at| at.x == 0.0).count();
            let count = (1.0 / grain).ceil();
            assert!(f32::from(u16::try_from(along).unwrap()) > count);
        }
    }
}

#[test]
fn one_whose_sides_cross_is_left_out() {
    let square = laid(&FULL[0].1);
    let crossed = [
        [(3.0, 0.0), (4.0, 0.0), (3.0, 1.0), (4.0, 1.0)],
        [(3.0, 0.0), (4.0, 1.0), (4.0, 0.0), (3.0, 0.5)],
    ];
    let alone = made(&[square], 0.1);
    for corners in crossed {
        for corners in ways(&corners) {
            let both = made(&[square, laid(&corners)], 0.1);
            assert!(both.places() == alone.places(), "{corners:?}");
        }
    }
}

#[test]
fn a_hollow_one_lies_flat_and_keeps_its_form() {
    for (name, corners) in HOLLOW {
        for grain in [0.4, 0.1] {
            let soft = made(&[laid(&corners)], grain);
            let mut world = World::default();
            let id = world.add_soft(soft.clone().placed(Vec3::Y * 0.05, Quat::IDENTITY));
            run(&mut world, 200, &flat);
            let own = world.soft(id).unwrap();
            let [least, most] = strain(own, &soft);
            assert!(least > -0.02 && most < 0.02, "{name}: {least} to {most}");
            let high = own.places().iter().map(|at| at.y).fold(0.0, f32::max);
            assert!(high < 0.01, "{name}, grain {grain}: up to {high}");
        }
    }
}

#[test]
fn three_corners_do_as_well() {
    let corners = [Vec3::ZERO, Vec3::X, Vec3::Z];
    let soft = Soft::cloth([Panel::from(corners)], Cloth::default());
    assert!((soft.mass() / 0.075 - 1.0).abs() < 0.001);
}

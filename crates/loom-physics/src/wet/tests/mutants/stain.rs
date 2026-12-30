use crate::wet::{Damp, Stain, Stains};
use crate::{Kind, Piece, Shape, Thing, World};
use glam::Vec3;

fn stain(at: Vec3, radius: f32, damp: [f32; 2]) -> Stain {
    let [soaked, film] = damp;
    Stain {
        on: None,
        at,
        normal: Some(Vec3::Y),
        radius,
        damp: Damp { soaked, film },
    }
}

fn is(own: f32, other: f32) {
    assert!((own - other).abs() < 1e-5, "{own} and not {other}");
}

#[test]
fn water_makes_it_darker_and_glossier_by_so_much() {
    let damp = |soaked: f32, film: f32| Damp { soaked, film };
    is(damp(0.5, 0.25).shade(), 0.7625);
    is(damp(1.0, 0.0).shade(), 0.55);
    is(damp(0.5, 0.25).roughness(0.8), 0.62);
    is(damp(1.0, 0.0).roughness(0.8), 0.584);
}

#[test]
fn a_stain_fades_from_half_its_radius_to_its_edge() {
    let stains: Stains = [stain(Vec3::ZERO, 0.1, [1.0, 0.5])].into_iter().collect();
    for (far, much) in [
        (0.0, 1.0),
        (0.02, 1.0),
        (0.05, 1.0),
        (0.0625, 0.84375),
        (0.075, 0.5),
        (0.1, 0.0),
        (0.2, 0.0),
    ] {
        for way in [Vec3::X, Vec3::NEG_X, Vec3::Z] {
            let damp = stains.at(None, way * far, Vec3::Y);
            is(damp.soaked, much);
            is(damp.film, much * 0.5);
        }
    }
    let read = |out: Vec3| stains.at(None, Vec3::ZERO, out).soaked;
    let seen = [Vec3::Y, Vec3::ZERO, Vec3::X, Vec3::NEG_Y].map(read);
    assert_eq!(seen, [1.0, 1.0, 0.0, 0.0]);
}

#[test]
fn far_from_the_middle_what_is_near_is_found_among_the_rest() {
    let each = [2.96, 3.0, 3.04].map(|x| stain(Vec3::X * x, 0.1, [x * 0.25, 0.0]));
    let stains: Stains = each.into_iter().collect();
    let read = |x: f32| stains.at(None, Vec3::X * x, Vec3::Y).soaked;
    is(read(2.92), 0.74);
    is(read(3.08), 0.76);
    is(read(2.88), 0.74 * 0.352);
}

#[test]
fn each_thing_has_its_own() {
    let mut world = World::default();
    let mut on = || {
        let ball = Piece::new(Kind::Fixed, [Shape::Ball { radius: 0.1 }]);
        Some(Thing::Piece(world.add(ball)))
    };
    let on = [None, on(), on()];
    let each = [2, 0, 1, 2, 1, 1].map(|at| Stain {
        on: on[at],
        ..stain(Vec3::ZERO, 0.1, [1.0, 1.0])
    });
    let stains: Stains = each.into_iter().collect();
    let count = |own: Option<Thing>| {
        let own = stains.on(own).iter().filter(|stain| stain.on == own);
        own.count()
    };
    assert_eq!(on.map(count), [1, 3, 2]);
    assert_eq!(on.map(|own| stains.on(own).len()), [1, 3, 2]);
    assert_eq!(stains.each().len(), 6);
}

#[test]
fn what_is_close_together_becomes_one_as_wide_as_all_of_it() {
    let each = [
        stain(Vec3::new(0.001, -0.0, 0.0), 0.01, [0.2, 0.4]),
        stain(Vec3::new(0.011, 0.0, 0.0), 0.02, [0.8, 0.1]),
        stain(Vec3::new(1.001, 0.0, 0.0), 0.01, [1.0, 1.0]),
        stain(Vec3::new(1.011, 0.0, 0.0), 0.01, [0.0, 0.0]),
    ];
    let stains: Stains = each.into_iter().collect();
    assert_eq!(stains.gathered(None, 4), each);
    let two = stains.gathered(None, 2);
    let [one, other] = two[..] else {
        panic!("{two:?}");
    };
    is(one.at.x, 0.009);
    is(one.damp.soaked, 0.68);
    is(one.damp.film, 0.16);
    is(one.radius, 0.022);
    is(other.at.x, 1.006);
    is(other.damp.soaked, 0.5);
    is(other.radius, 0.015);
    let all = stains.gathered(None, 1);
    assert_eq!(all.len(), 1);
    assert!(all[0].radius > 0.5);
}

#[test]
fn what_is_gathered_is_the_same_wherever_the_thing_was_made() {
    let gathered = |from: f32| {
        let each = [0.0, 0.25, 0.5, 0.75].map(|x| {
            let at = Vec3::X * (from + x);
            stain(at, 0.0625, [1.0, 1.0])
        });
        let two = each.into_iter().collect::<Stains>().gathered(None, 2);
        two.iter().map(|own| own.at.x - from).collect::<Vec<_>>()
    };
    for from in [0.0, 0.375, 0.75, -0.375, -8.0] {
        assert_eq!(gathered(from), [0.125, 0.625], "{from}");
    }
}

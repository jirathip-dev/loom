use crate::wet::form::{Cast, Form, Spot};
use crate::{Cloth, Panel, Part, Quat, Shape, Soft, Thing, World};
use glam::{Vec2, Vec3};

const NONE: fn(Vec2) -> f32 = |_| f32::NAN;

fn block(at: Vec3, half: Vec3) -> Part {
    Part {
        at,
        ..Part::from(Shape::Block { half })
    }
}

fn is_near(own: Option<Spot>, at: Vec3, out: Vec3) {
    let near = |own: Spot| own.at.distance(at) < 1e-5 && own.out.distance(out) < 1e-4;
    assert!(own.is_some_and(near), "{own:?} and not {at} {out}");
}

#[test]
fn a_place_knows_its_axis_its_square_and_the_ways_along_it() {
    let at = Vec3::new(0.012, 0.022, 0.007);
    let bits = |x: f32, y: f32| [x, y].map(f32::to_bits);
    for (out, face, ways, square) in [
        (Vec3::X, 0, [Vec3::Y, Vec3::Z], bits(4.0, 1.0)),
        (Vec3::Y, 1, [Vec3::Z, Vec3::X], bits(1.0, 2.0)),
        (Vec3::Z, 2, [Vec3::X, Vec3::Y], bits(2.0, 4.0)),
        (Vec3::NEG_X, 3, [Vec3::Y, Vec3::Z], bits(4.0, 1.0)),
        (Vec3::NEG_Y, 4, [Vec3::Z, Vec3::X], bits(1.0, 2.0)),
        (Vec3::NEG_Z, 5, [Vec3::X, Vec3::Y], bits(2.0, 4.0)),
    ] {
        let spot = Spot { at, out };
        assert_eq!(spot.column(0.005), (face, square), "{out}");
        assert_eq!([Vec2::X, Vec2::Y].map(|by| spot.along(by)), ways);
        assert!((spot.area(0.005) - 2.5e-5).abs() < 1e-10);
    }
    let corner = Spot {
        at: Vec3::new(-0.0, 0.0, 0.0),
        out: Vec3::Y,
    };
    assert_eq!(corner.column(0.005), (1, [0, 0]));

    let axis = |x: f32, y: f32, z: f32| {
        let out = Vec3::new(x, y, z);
        Spot { at, out }.column(1.0).0
    };
    assert_eq!(axis(0.1, 0.3, 0.9), 2);
    assert_eq!(axis(0.9, 0.3, 0.1), 0);
    assert_eq!(axis(0.3, 0.9, 0.1), 1);
    let leans = Spot {
        at,
        out: Vec3::new(0.6, 0.8, 0.0),
    };
    assert!(leans.along(Vec2::Y).distance(Vec3::new(1.0, -0.75, 0.0)) < 1e-6);
    assert!((leans.area(0.01) - 1.25e-4).abs() < 1e-9);
}

#[test]
fn the_nearest_place_of_a_hard_thing_is_on_the_part_as_it_is_turned() {
    let mut part = block(Vec3::X, Vec3::new(0.1, 0.02, 0.1));
    part.turn = Quat::from_rotation_z(1.570_796_4);
    let form = Form::Parts(vec![part]);
    let at = Vec3::new(1.03, 0.05, 0.01);
    is_near(
        form.nearest(at, 0.02, &NONE),
        Vec3::new(1.02, 0.05, 0.01),
        Vec3::X,
    );
    assert!(form.nearest(at, 0.005, &NONE).is_none());
}

fn crease() -> Form {
    Form::Parts(vec![
        block(Vec3::Y * -0.05, Vec3::new(0.2, 0.05, 0.2)),
        block(Vec3::new(0.05, 0.05, 0.0), Vec3::splat(0.05)),
    ])
}

#[test]
fn where_two_parts_meet_neither_has_a_place_but_right_beside_that_both_have() {
    let form = crease();
    assert!(form.nearest(Vec3::X * 0.02, 0.01, &NONE).is_none());
    let beside = Vec3::new(-5e-5, 1e-5, 0.0);
    is_near(form.nearest(beside, 0.01, &NONE), Vec3::X * -5e-5, Vec3::Y);
}

#[test]
fn the_ground_has_a_place_straight_under_if_it_is_within_reach() {
    let slope = |at: Vec2| 0.5 + at.x * 0.75;
    let at = Vec3::new(0.04, 0.54, 0.01);
    let out = Vec3::new(-0.6, 0.8, 0.0);
    let on = Vec3::new(0.04, 0.53, 0.01);
    is_near(Form::Ground.nearest(at, 0.02, &slope), on, out);
    assert!(Form::Ground.nearest(at, 0.005, &slope).is_none());
}

#[test]
fn a_cloth_has_a_place_over_and_under_it_but_none_past_its_edge() {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(0.3 + x * 0.1, 0.0, z * 0.1));
    let [a, b, c, d] = corners;
    for corners in [[a, b, c, d], [d, c, b, a]] {
        let of = Cloth {
            grain: 0.05,
            ..Cloth::default()
        };
        let mut world = World::default();
        let id = world.add_soft(Soft::cloth([Panel::Four(corners)], of));
        let on = Some(Thing::Soft(id));
        let form = Form::new(&Cast::of(on, &world).unwrap(), on, &world);
        assert!(matches!(form, Form::Faces { sheet: true, .. }));
        for up in [0.003, 0.0, -0.003] {
            let at = Vec3::new(0.363, up, 0.062);
            let flat = Vec3::new(at.x, 0.0, at.z);
            is_near(form.nearest(at, 0.01, &NONE), flat, Vec3::Y);
        }
        let past = Vec3::X * 0.405;
        assert!(form.nearest(past, 0.02, &NONE).is_none());
    }
}

#[test]
fn a_form_is_told_from_another_by_a_single_bit() {
    let mark = |more: u32| {
        let x = f32::from_bits(1.0_f32.to_bits() + more);
        Form::Parts(vec![block(Vec3::X * x, Vec3::ONE)]).mark()
    };
    assert_ne!(mark(0), mark(1));
    assert_ne!(mark(0), mark(2));
    assert_eq!(mark(3), mark(3));
}

#[test]
fn a_place_is_put_in_the_middle_of_its_square_if_the_thing_goes_that_far() {
    let form = Form::Parts(vec![block(Vec3::ZERO, Vec3::splat(0.051))]);
    let spot = |x: f32| Spot {
        at: Vec3::new(x, 0.051, 0.007),
        out: Vec3::Y,
    };
    let middle = form.centred(spot(0.012), 0.005, &NONE);
    is_near(Some(middle), Vec3::new(0.0125, 0.051, 0.0075), Vec3::Y);
    let edge = form.centred(spot(0.0505), 0.005, &NONE);
    assert_eq!(edge, spot(0.0505));
}

#[test]
fn the_next_place_is_along_round_the_edge_or_up_what_stands_there() {
    let cube = Form::Parts(vec![block(Vec3::ZERO, Vec3::splat(0.05))]);
    let on =
        |form: &Form, at: Vec3, out: Vec3| form.beside(Spot { at, out }, Vec2::Y * 0.01, &NONE);
    let top = |x: f32| Vec3::new(x, 0.05, 0.0);
    is_near(on(&cube, top(0.0), Vec3::Y), top(0.01), Vec3::Y);
    let side = Vec3::new(0.05, 0.045, 0.0);
    is_near(on(&cube, top(0.045), Vec3::Y), side, Vec3::X);
    let foot = Vec3::Y * 0.005;
    is_near(on(&crease(), Vec3::X * -0.005, Vec3::Y), foot, Vec3::NEG_X);
}

#[test]
fn a_step_in_the_ground_is_gone_over_if_it_is_lower_than_two_squares() {
    let next = |high: f32| {
        let step = move |at: Vec2| if at.x > 0.004 { high } else { 0.0 };
        let spot = Spot {
            at: Vec3::ZERO,
            out: Vec3::Y,
        };
        Form::Ground.beside(spot, Vec2::Y * 0.01, &step)
    };
    assert!((next(0.015).unwrap().at.y - 0.015).abs() < 1e-6);
    assert!(next(0.03).is_none());
}

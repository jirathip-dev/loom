use crate::drops::before::Before;
use crate::drops::one::Bed;
use crate::{Cloth, Kind, Panel, Piece, Quat, Shape, Soft, SoftId, World};
use glam::{DVec3, Vec3};
use std::collections::BTreeSet;

const DT: f32 = 0.03125;

fn sheet() -> Soft {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let of = Cloth {
        grain: 1.0,
        ..Cloth::default()
    };
    Soft::cloth([Panel::Four(corners)], of)
}

fn thrown() -> (World, SoftId) {
    let mut world = World::default();
    let mut soft = sheet();
    soft.throw(Vec3::Y * 2.0, Vec3::ZERO);
    let id = world.add_soft(soft);
    (world, id)
}

fn ends(before: &Before) -> [f32; 2] {
    let shell = before.shells().next().unwrap();
    [0.0, 1.0].map(|when| {
        let at = DVec3::Y * 5.0;
        let place = shell.nearest(at, at, when, 9.0).unwrap();
        let mid = shell.side(at, &place).at.as_vec3().y;
        mid - 0.0005
    })
}

fn like(told: [f32; 2], right: [f32; 2]) {
    let off = [told[0] - right[0], told[1] - right[1]].map(f32::abs);
    assert!(off[0] < 1e-5 && off[1] < 1e-5, "{told:?} {right:?}");
}

#[test]
fn what_was_not_seen_before_came_at_the_speed_it_has() {
    let mut piece = Piece::new(Kind::Free, [Shape::Ball { radius: 1.0 }]);
    piece = piece.placed(Vec3::X, Quat::IDENTITY);
    piece.velocity = Vec3::Y * 2.0;
    piece.spin = Vec3::Y * 8.0;
    let mut world = World::default();
    let id = world.add(piece);
    let piece = world.piece(id).unwrap();
    let (at, turn) = Before::default().motion(id, piece, DT).unwrap().at(0.0);
    assert_eq!(at.as_vec3(), Vec3::new(1.0, -2.0 * DT, 0.0));
    let right = Quat::from_rotation_y(-8.0 * DT);
    assert!((turn * Vec3::X).distance(right * Vec3::X) < 1e-6);

    let mut before = Before::default();
    before.follow(&thrown().0, DT);
    like(ends(&before), [-2.0 * DT, 0.0]);
    assert!(before.stirred());
}

#[test]
fn what_was_seen_goes_on_from_there_and_what_is_put_elsewhere_does_not() {
    let (mut world, id) = thrown();
    let mut before = Before::default();
    let turn = Quat::IDENTITY;
    let own = |world: &World| world.soft(id).unwrap().at[0].y;
    let shell = |before: &Before| std::ptr::from_ref(before.shells().next().unwrap());
    before.follow(&world, DT);
    before.note(&world);
    let first = shell(&before);
    world.gravity = Vec3::ZERO;
    for _ in 0..2 {
        let was = own(&world);
        world.step(DT, &|_| f32::NAN);
        before.follow(&world, DT);
        before.note(&world);
        like(ends(&before), [was, own(&world)]);
        assert!(own(&world) > was + DT);
        assert_eq!(shell(&before), first, "it is made once");
    }
    world.soft_mut(id).unwrap().put(Vec3::Y * 3.0, turn);
    before.follow(&world, DT);
    before.note(&world);
    let speed = world.soft(id).unwrap().speeds[0].y;
    like(ends(&before), [3.0 - speed * DT, 3.0]);
    let was = own(&world);
    world.step(DT, &|_| f32::NAN);
    before.follow(&world, DT);
    like(ends(&before), [was, own(&world)]);
}

#[test]
fn a_place_is_told_as_it_is_with_the_thing_at_rest() {
    let mut world = World::default();
    let turn = Quat::from_rotation_z(0.5);
    let ball = Piece::new(Kind::Fixed, [Shape::Ball { radius: 1.0 }]);
    let hard = world.add(ball.placed(Vec3::X * 7.0, turn));
    let gone = world.add(ball_of(2.0));
    world.remove(gone);
    let up = Vec3::Y * 4.0;
    let lain = Quat::from_rotation_y(0.5);
    let soft = world.add_soft(sheet().placed(up, lain));
    let mut before = Before::default();
    before.follow(&world, DT);
    let own = |on, at: Vec3, out| before.own(&Bed { on, out }, at.as_dvec3(), &world);
    let at = Vec3::new(0.25, 0.5, -0.125);
    let near = |told: Option<Vec3>, right: Vec3| assert!(told.unwrap().distance(right) < 1e-5);
    near(own(None, at, Vec3::Y), at);
    near(
        own(Some(hard.into()), Vec3::X * 7.0 + turn * at, Vec3::Y),
        at,
    );
    let flat = at.with_y(0.0);
    near(own(Some(soft.into()), up + lain * flat, Vec3::Y), flat);
    assert_eq!(own(Some(gone.into()), at, Vec3::Y), None);
    assert_eq!(own(Some(soft.into()), at, Vec3::Y), None);
}

fn ball_of(radius: f32) -> Piece {
    Piece::new(Kind::Free, [Shape::Ball { radius }])
}

#[test]
fn only_those_that_count_are_followed_and_kept() {
    let (mut world, one) = thrown();
    let mut other = sheet();
    other.throw(Vec3::Y * 2.0, Vec3::ZERO);
    let other = world.add_soft(other.placed(Vec3::X * 9.0, Quat::IDENTITY));
    let [hard, last] = [1.0, 2.0].map(|x| {
        let mut ball = ball_of(0.1).placed(Vec3::X * x * 30.0, Quat::IDENTITY);
        ball.velocity = Vec3::Y * 2.0;
        world.add(ball)
    });
    world.gravity = Vec3::ZERO;
    let mut before = Before::default();
    before.follow_those(&world, DT, &|own| own == one);
    assert!(before.shells().all(|shell| shell.on == one));
    assert_eq!(before.shells().count(), 1);
    before.note_those(
        &world,
        &BTreeSet::from([last.into(), one.into(), hard.into()]),
    );
    world.step(DT, &|_| f32::NAN);
    world.piece_mut(hard).unwrap().velocity = Vec3::ZERO;
    world.piece_mut(last).unwrap().velocity = Vec3::ZERO;
    let from = |before: &Before, id| {
        let piece = world.piece(id).unwrap();
        before.motion(id, piece, DT).map(|own| own.at(0.0).0.y)
    };
    for id in [hard, last] {
        assert!(from(&before, id).unwrap().abs() < 1e-6, "it was at 0");
    }
    for id in [one, other] {
        let soft = world.soft(id).unwrap();
        let was = before.was(id, soft, DT)[0].y;
        assert!(was.abs() < 1e-4, "{was}");
    }
    before.note_those(&world, &BTreeSet::from([hard.into()]));
    assert!(from(&before, hard).is_none_or(|y| y > f64::from(DT)));
    assert!(from(&before, last).unwrap().abs() < 1e-6);
}

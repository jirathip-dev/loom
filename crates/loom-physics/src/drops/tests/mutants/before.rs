use crate::drops::before::Before;
use crate::{Cloth, Kind, Panel, Piece, Quat, Shape, Soft, SoftId, World};
use glam::{DVec3, Vec3};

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

use crate::drops::{DROP, dropped, hover, only, pass, pass_over, still};
use crate::drops_sure::{SHAPES, off};
use crate::{block, cube, fixed, flat, free};
use loom_physics::{Drops, Kind, Part, Piece, Quat, Rain, Shape, Thing, Vec2, Vec3, World};

fn pile() -> (World, Vec<Shape>) {
    let mut world = World::default();
    let leaning = Quat::from_rotation_z(0.9);
    let places = [
        (
            Shape::Ball { radius: 0.05 },
            Vec3::new(-0.1, 0.05, 0.0),
            Quat::IDENTITY,
        ),
        (
            cube(0.03),
            Vec3::new(0.0, 0.03, 0.02),
            Quat::from_rotation_y(0.4),
        ),
        (
            SHAPES[3],
            Vec3::new(0.0, 0.09, 0.02),
            Quat::from_rotation_x(1.5),
        ),
        (SHAPES[1], Vec3::new(0.09, 0.06, 0.0), leaning),
        (
            SHAPES[2],
            Vec3::new(-0.02, 0.17, 0.0),
            Quat::from_rotation_z(0.3),
        ),
    ];
    for (shape, at, turn) in places {
        world.add(Piece::new(Kind::Fixed, [shape]).placed(at, turn));
    }
    (world, places.map(|(shape, ..)| shape).to_vec())
}

#[test]
fn whatever_rains_on_a_pile_of_all_shapes_lies_on_them_and_in_none() {
    let hill = |at: Vec2| 0.02 * (at.x * 9.0).sin() - 0.02 + at.y * 0.1;
    for (rough, seconds) in [(false, 4), (true, 8)] {
        let (world, shapes) = pile();
        let mut drops = still();
        drops.rough = rough;
        let mut rain = Rain::new(Vec3::Y * 0.4, Vec2::splat(0.15), 200.0, [0.0004, 0.002]);
        rain.velocity = Vec3::new(0.3, -2.0, 0.0);
        drops.rain.push(rain);
        for tick in 0..seconds * 60 {
            pass_over(&mut drops, &world, 1, &hill);
            for bead in drops.beads() {
                let each = world.pieces().map(|(_, piece)| piece).zip(&shapes);
                let deepest = each.map(|(piece, shape)| -off(piece, *shape, bead.at));
                let deepest = deepest.fold(f32::NEG_INFINITY, f32::max);
                let ground = hill(Vec2::new(bead.at.x, bead.at.z)) - bead.at.y;
                let what = format!("{tick}: {bead:?}, {deepest} {ground}");
                assert!(deepest < 1e-4 && ground < 1e-4, "{what}");
                if bead.on.is_some() {
                    assert!(deepest > -1e-4, "{what}");
                } else if bead.normal.is_some() {
                    assert!(ground > -1e-4, "{what}");
                }
            }
        }
        assert!(drops.beads().count() > 100);
    }
}

#[test]
fn what_moves_is_not_met_and_what_sets_off_or_goes_lets_its_drops_go() {
    let plate = block(Vec3::new(0.1, 0.01, 0.1));
    let mut world = World::default();
    let id = world.add(Piece::new(Kind::Moved, [plate]).placed(Vec3::Y, Quat::IDENTITY));
    world.piece_mut(id).unwrap().velocity = Vec3::X * 0.5;
    let mut drops = dropped(Vec3::Y * 1.05, DROP, Vec3::ZERO);
    assert!(hover(&mut drops, &world, 20).is_empty(), "it falls through");
    assert!(only(&drops).at.y < 0.9);

    for (speed, spin, stands) in [
        (0.049, 0.0, true),
        (0.05, 0.0, false),
        (0.0, 0.2, true),
        (0.03, 0.2, false),
    ] {
        let piece = world.piece_mut(id).unwrap();
        (piece.velocity, piece.spin) = (Vec3::X * speed, Vec3::Y * spin);
        let mut drops = dropped(Vec3::Y * 1.05, DROP, Vec3::ZERO);
        assert_eq!(
            hover(&mut drops, &world, 20).len(),
            usize::from(stands),
            "{speed} {spin}"
        );
    }
    let piece = world.piece_mut(id).unwrap();
    (piece.velocity, piece.spin) = (Vec3::ZERO, Vec3::ZERO);
    let mut drops = dropped(Vec3::Y * 1.05, DROP, Vec3::ZERO);
    assert_eq!(hover(&mut drops, &world, 20).len(), 1, "it stands still");
    world.piece_mut(id).unwrap().spin = Vec3::Y * 3.0;
    hover(&mut drops, &world, 1);
    assert!(only(&drops).normal.is_none());

    world.piece_mut(id).unwrap().spin = Vec3::ZERO;
    let mut drops = dropped(Vec3::Y * 1.05, DROP, Vec3::ZERO);
    hover(&mut drops, &world, 20);
    world.put(id, Vec3::Y * 1.005, Quat::IDENTITY);
    hover(&mut drops, &world, 1);
    let bead = only(&drops);
    assert!((bead.at.y - 1.015).abs() < 1e-5, "it comes out: {bead:?}");
    world.put(id, Vec3::X * 5.0, Quat::IDENTITY);
    hover(&mut drops, &world, 1);
    assert!(only(&drops).normal.is_none());
}

#[test]
fn a_piece_of_many_parts_is_met_by_all_of_them() {
    let mut world = World::default();
    let legs = [-0.1_f32, 0.1].map(|x| Part {
        at: Vec3::new(x, -0.1, 0.0),
        ..Part::from(cube(0.02))
    });
    let top = Part::from(block(Vec3::new(0.15, 0.01, 0.05)));
    let table = Piece::new(Kind::Fixed, [legs[0], legs[1], top]);
    let turn = Quat::from_rotation_y(0.7);
    let id = world.add(table.placed(Vec3::Y, turn));
    for (at, high) in [
        (Vec3::new(0.05, 1.05, 0.0), 1.01),
        (Vec3::new(-0.1, 0.97, 0.0), 0.92),
    ] {
        let at = turn * at;
        let mut drops = dropped(at, 0.0005, Vec3::ZERO);
        let landing = hover(&mut drops, &world, 30)[0];
        assert_eq!(landing.on, Some(Thing::Piece(id)));
        assert!((landing.at.y - high).abs() < 1e-5, "{landing:?}");
    }
}

#[test]
fn drops_find_what_they_land_on_among_many() {
    let mut world = World::default();
    let mut drops = still();
    let ids: Vec<_> = (0..300_u16)
        .map(|i| {
            let at = Vec3::new(
                f32::from(i % 20) * 0.3,
                f32::from(i % 7) * 0.1,
                f32::from(i / 20) * 0.3,
            );
            drops.add(at + Vec3::Y * 0.1, 0.0005, Vec3::ZERO);
            world.add(fixed(cube(0.05), at))
        })
        .collect();
    let mut landings = hover(&mut drops, &world, 30);
    landings.sort_by_key(|landing| landing.drop);
    let on: Vec<_> = landings.iter().map(|landing| landing.on).collect();
    let all: Vec<_> = ids.iter().map(|id| Some(Thing::Piece(*id))).collect();
    assert_eq!(on, all);
}

#[test]
fn it_falls_and_lies_far_out_as_it_does_in_the_middle() {
    let run = |out: Vec3| {
        let mut world = World::default();
        let turn = Quat::from_rotation_z(-1.2);
        let board = Piece::new(Kind::Fixed, [block(Vec3::new(0.25, 0.125, 0.25))]);
        world.add(board.placed(out, turn));
        let mut drops = Drops::default();
        drops.liquid.viscosity = 30.0;
        let at = turn * Vec3::new(0.0, 0.128, 0.0);
        drops.add(out + at, 0.0025, Vec3::ZERO);
        hover(&mut drops, &world, 30);
        let from = only(&drops).at;
        hover(&mut drops, &world, 600);
        only(&drops).at.distance(from)
    };
    let [near, far] = [Vec3::ZERO, Vec3::new(1024.0, 512.0, -1024.0)].map(run);
    assert!(near > 1e-4 && near < 1e-2, "{near}");
    assert!((far - near).abs() < 2.5e-4, "{near} {far}");
}

#[test]
fn a_free_crate_is_met_once_it_has_come_to_lie_is_not_pushed_and_lets_go_once_gone() {
    let mut world = World::default();
    let id = world.add(free(cube(0.1), Vec3::Y * 0.1));
    crate::run(&mut world, 5, &flat);
    let before = world.piece(id).unwrap().clone();
    assert!(!before.asleep());
    let mut drops = dropped(Vec3::Y * 0.21, DROP, Vec3::ZERO);
    let landings = pass(&mut drops, &world, 20);
    assert_eq!(landings[0].on, Some(Thing::Piece(id)));
    assert_eq!(world.piece(id).unwrap(), &before);
    world.remove(id);
    let landing = pass(&mut drops, &world, 30)[0];
    assert!(landing.on.is_none() && landing.speed > 1.5);
    let hill = |at: Vec2| at.x + 0.3;
    let landing = pass_over(&mut still_at(Vec3::ZERO), &World::default(), 1, &hill)[0];
    assert!(
        (landing.at.y - 0.3).abs() < 1e-6,
        "one put under the ground comes up"
    );
}

fn still_at(at: Vec3) -> Drops {
    dropped(at, DROP, Vec3::ZERO)
}

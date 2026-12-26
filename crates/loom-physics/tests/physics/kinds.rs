use crate::joints::centre;
use crate::{TICK, cube, fixed, flat, free, run};
use loom_physics::{Kind, Part, Piece, Quat, Shape, Vec3, World};

#[test]
fn a_piece_made_fixed_stays_and_is_free_again_with_the_weight_it_had() {
    for high in [0.2, 3.0] {
        let mut world = World::default();
        let id = world.add(free(cube(0.2), Vec3::Y * high));
        world.piece_mut(id).unwrap().velocity = Vec3::X;
        let mass = world.piece(id).unwrap().mass();
        assert!(mass > 0.0);
        run(&mut world, 2, &flat);
        let held = centre(&world, id);
        world.piece_mut(id).unwrap().kind = Kind::Fixed;
        assert!(world.piece(id).unwrap().mass() <= 0.0);
        world.push(id, Vec3::splat(50.0), held);
        run(&mut world, 120, &flat);
        assert_eq!(centre(&world, id), held);
        world.piece_mut(id).unwrap().kind = Kind::Free;
        assert_eq!(world.piece(id).unwrap().mass().to_bits(), mass.to_bits());
        run(&mut world, 120, &flat);
        assert!((centre(&world, id).y - 0.2).abs() < 0.01);
    }
}

#[test]
fn a_shelf_let_go_falls_with_the_crate_that_slept_on_it() {
    let mut world = World::default();
    let shelf = world.add(fixed(cube(0.25), Vec3::Y * 3.0));
    let load = world.add(free(cube(0.2), Vec3::Y * 3.45));
    run(&mut world, 120, &flat);
    assert!(world.piece(load).unwrap().asleep());
    world.piece_mut(shelf).unwrap().kind = Kind::Free;
    run(&mut world, 240, &flat);
    assert!((centre(&world, shelf).y - 0.25).abs() < 0.02);
    assert!(centre(&world, load).y < 0.8, "{}", centre(&world, load));
}

#[test]
fn a_free_piece_taken_in_hand_is_carried_and_not_pushed() {
    let mut world = World::default();
    let id = world.add(free(cube(0.2), Vec3::Y * 0.2));
    world.piece_mut(id).unwrap().kind = Kind::Moved;
    for i in 1..=60_u8 {
        let at = Vec3::new(0.0, 0.2 + f32::from(i) * 0.02, 0.0);
        world.carry(id, at, Quat::IDENTITY, TICK);
        world.push(id, Vec3::X * 40.0, at);
        run(&mut world, 1, &flat);
        assert!(centre(&world, id).distance(at) < 1e-3);
    }
}

#[test]
fn a_ray_with_a_reach_that_is_none_finds_nothing() {
    let mut world = World::default();
    world.add(fixed(cube(0.5), Vec3::X * 3.0));
    let ray = |from: Vec3, reach: f32| world.ray(from, Vec3::X, reach, None);
    for reach in [-1.0, f32::NAN, f32::NEG_INFINITY] {
        assert_eq!(ray(Vec3::ZERO, reach), None);
    }
    assert_eq!(ray(Vec3::splat(f32::NAN), 9.0), None);
    assert!(ray(Vec3::ZERO, f32::INFINITY).is_some());
}

#[test]
fn a_ray_from_inside_a_round_piece_does_not_meet_it() {
    let capsule = Shape::Capsule {
        half: 0.5,
        radius: 0.3,
    };
    let mut world = World::default();
    let id = world.add(fixed(capsule, Vec3::ZERO));
    let ways = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::new(0.3, 1.0, -0.2)];
    for from in [0.0, 0.3, 0.5, 0.7, 0.79].map(|up| Vec3::Y * up) {
        for way in ways {
            assert_eq!(world.ray(from, way, 9.0, None), None, "{from} {way}");
        }
    }
    let strike = world.ray(Vec3::Y * 2.0, Vec3::NEG_Y, 9.0, None).unwrap();
    assert_eq!(strike.piece, id);
    assert!(strike.normal.distance(Vec3::Y) < 1e-5);
    assert!((strike.far - 1.2).abs() < 1e-5);
}

#[test]
fn a_copy_of_a_sleeping_piece_is_awake_and_its_own() {
    let mut world = World::default();
    let id = world.add(free(cube(0.2), Vec3::Y * 0.2));
    run(&mut world, 120, &flat);
    assert!(world.piece(id).unwrap().asleep());
    let copy = world.piece(id).unwrap().clone();
    let copy = copy.placed(Vec3::new(3.0, 5.0, 0.0), Quat::IDENTITY);
    let copy = world.add(copy);
    assert!(!world.piece(copy).unwrap().asleep());
    run(&mut world, 1, &flat);
    assert!(world.piece(id).unwrap().asleep(), "the copy woke it");
    run(&mut world, 180, &flat);
    assert!((centre(&world, copy).y - 0.2).abs() < 0.01);
    world.wake(copy);
    assert!(world.piece(id).unwrap().asleep());
}

#[test]
fn a_copy_of_a_pressed_piece_is_not_pressed() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add(free(cube(0.2), Vec3::Y));
    world.press(id, Vec3::X * 900.0, Vec3::Y * 1.2);
    let copy = world.piece(id).unwrap().clone();
    let copy = world.add(copy.placed(Vec3::Y * 9.0, Quat::IDENTITY));
    run(&mut world, 1, &flat);
    let piece = world.piece(copy).unwrap();
    assert_eq!((piece.velocity, piece.spin), (Vec3::ZERO, Vec3::ZERO));
}

#[test]
fn a_piece_of_huge_numbers_is_still_finite() {
    for density in [1e6, 1e20, 1e38, f32::MAX] {
        for (at, size) in [(0.0, 1.0), (1e38, 1.0), (f32::MAX, 1e9), (1.0, 1e9)] {
            for shape in [Shape::Ball { radius: size }, cube(size)] {
                let part = Part {
                    at: Vec3::X * at,
                    density,
                    ..shape.into()
                };
                let mut piece = Piece::new(Kind::Free, [part, shape.into()]);
                let what = format!("{shape:?} {density} {at}");
                assert!(piece.mass().is_finite() && piece.mass() > 0.0, "{what}");
                assert!(piece.centre().is_finite(), "{what}");
                assert!(piece.matrix().is_finite(), "{what}");
                piece = piece.placed(Vec3::Y * 3.0, Quat::IDENTITY);
                let mut world = World::default();
                let id = world.add(piece);
                run(&mut world, 5, &flat);
                assert!(world.piece(id).unwrap().matrix().is_finite(), "{what}");
                assert!(world.piece(id).unwrap().energy().is_finite(), "{what}");
            }
        }
    }
    let mut world = World::default();
    let id = world.add(free(cube(0.05), Vec3::Y));
    world.push(id, Vec3::splat(f32::MAX), Vec3::ZERO);
    let piece = world.piece(id).unwrap();
    assert!(piece.velocity.is_finite() && piece.spin.is_finite());
}

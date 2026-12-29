use crate::cars::{car, go};
use crate::{TICK, block, cube, dense, flat, free, run, weightless, with_piece};
use loom_physics::{Drive, Kind, Piece, PieceId, Quat, Vec3, World};

const ASIDE: Vec3 = Vec3::new(0.55, 0.25, 0.0);

fn asleep() -> (World, PieceId) {
    let (mut world, crate_) = with_piece(World::default(), free(cube(0.25), Vec3::Y * 0.25));
    run(&mut world, 60, &flat);
    assert!(world.piece(crate_).unwrap().asleep());
    (world, crate_)
}

fn wall(kind: Kind) -> Piece {
    Piece::new(kind, [cube(0.25)])
}

#[test]
fn a_wall_built_or_put_into_a_sleeping_crate_pushes_it_clear() {
    for kind in [Kind::Fixed, Kind::Moved] {
        let (mut world, crate_) = asleep();
        world.add(wall(kind).placed(ASIDE - Vec3::X * 0.2, Quat::IDENTITY));
        run(&mut world, 240, &flat);
        let at = world.piece(crate_).unwrap().centre();
        assert!(at.x < -0.147, "{kind:?} added: {at}");

        let (mut world, crate_) = asleep();
        let away = world.add(wall(kind).placed(Vec3::X * 50.0, Quat::IDENTITY));
        run(&mut world, 2, &flat);
        assert!(world.piece(crate_).unwrap().asleep(), "it is far away");
        world.put(away, ASIDE - Vec3::X * 0.1, Quat::IDENTITY);
        let mut saved: World =
            serde_json::from_str(&serde_json::to_string(&world).unwrap()).unwrap();
        for world in [&mut world, &mut saved] {
            run(world, 240, &flat);
            let at = world.piece(crate_).unwrap().centre();
            assert!(at.x < -0.047, "{kind:?} put: {at}");
            assert!(world.piece(crate_).unwrap().asleep());
        }
    }
}

#[test]
fn a_wall_built_beside_a_sleeping_crate_lets_it_sleep() {
    let (mut world, crate_) = asleep();
    world.add(wall(Kind::Fixed).placed(ASIDE, Quat::IDENTITY));
    run(&mut world, 1, &flat);
    assert!(world.piece(crate_).unwrap().asleep());
}

#[test]
fn a_block_put_or_pushed_under_the_wheel_of_a_sleeping_car_lifts_it() {
    for kind in [Kind::Fixed, Kind::Free] {
        let mut world = World::default();
        let mut car = car(&mut world, Vec3::Y * 0.6);
        go(&mut world, &mut car, Drive::default(), 300, &flat);
        let body = world.piece(car.body).unwrap();
        assert!(body.asleep());
        let before = body.centre().y;
        let hub = body.matrix().transform_point3(car.wheels[0].at);
        let slab = dense(block(Vec3::new(0.2, 0.05, 0.2)), 5000.0);
        let slab = Piece::new(kind, [slab]);
        world.add(slab.placed(Vec3::new(hub.x, 0.05, hub.z), Quat::IDENTITY));
        go(&mut world, &mut car, Drive::default(), 120, &flat);
        let after = world.piece(car.body).unwrap().centre().y;
        assert!(after > before + 0.01, "{kind:?}: {before} became {after}");
    }
}

#[test]
fn what_sleeps_wakes_when_gravity_or_the_ground_changes() {
    let (mut world, crate_) = asleep();
    world.gravity = Vec3::Y * 2.0;
    run(&mut world, 60, &flat);
    assert!(world.piece(crate_).unwrap().centre().y > 1.0);

    let slope = |at: loom_physics::Vec2| at.x * 0.3;
    let (mut world, crate_) = with_piece(World::default(), free(cube(0.25), Vec3::Y * 0.35));
    run(&mut world, 120, &slope);
    let before = world.piece(crate_).unwrap().centre().x;
    assert!(world.piece(crate_).unwrap().asleep());
    world.ground.friction = 0.0;
    run(&mut world, 60, &slope);
    let after = world.piece(crate_).unwrap().centre().x;
    assert!(after < before - 0.5, "{before} became {after}");
}

#[test]
fn a_crate_thrown_up_where_things_weigh_little_comes_down_again() {
    for (gravity, up) in [(0.15, 0.3), (0.05, 0.1), (1.0, 1.0)] {
        for pair in [false, true] {
            let mut world = World::default();
            world.gravity = Vec3::Y * -gravity;
            let mut thrown = free(cube(0.25), Vec3::Y * 3.0);
            thrown.velocity = Vec3::Y * up;
            let id = world.add(thrown.clone());
            if pair {
                world.add(thrown.placed(Vec3::new(0.505, 3.0, 0.0), Quat::IDENTITY));
            }
            run(&mut world, 60 * 25, &flat);
            let piece = world.piece(id).unwrap();
            assert!(piece.centre().y < 0.26, "{gravity}: {}", piece.centre());
            assert!(piece.asleep(), "{gravity}: it lies on the ground");
        }
    }
}

#[test]
fn what_sinks_slowly_through_thick_air_does_not_stop_in_it() {
    let mut world = World::default();
    let mut leaf = free(cube(0.25), Vec3::Y * 0.5);
    leaf.drag = 200.0;
    let id = world.add(leaf);
    run(&mut world, 60 * 10, &flat);
    let piece = world.piece(id).unwrap();
    assert!(piece.centre().y < 0.26 && piece.asleep(), "{piece:?}");
}

#[test]
fn what_floats_at_rest_where_nothing_weighs_sleeps() {
    for speed in [0.0, 0.06_f32.next_down(), 0.06] {
        let mut world = weightless();
        let mut floats = free(cube(0.25), Vec3::Y * 3.0);
        (floats.velocity, floats.drag) = (Vec3::X * speed, 0.0);
        let id = world.add(floats);
        run(&mut world, 60, &flat);
        assert_eq!(world.piece(id).unwrap().asleep(), speed < 0.06, "{speed}");
    }
}

#[test]
fn a_crate_asleep_on_a_floor_slides_when_the_floor_turns_to_ice() {
    let tilt = Quat::from_rotation_z(0.3);
    let slab = Piece::new(Kind::Fixed, [block(Vec3::new(4.0, 0.25, 4.0))]);
    for kind in [Kind::Fixed, Kind::Moved] {
        let mut world = World::default();
        let floor = world.add(slab.clone().placed(Vec3::Y * 5.0, tilt));
        world.piece_mut(floor).unwrap().kind = kind;
        let on = |far: f32| Vec3::Y * 5.0 + tilt * Vec3::new(far, 0.5, 0.0);
        let load = Piece::new(Kind::Free, [cube(0.25)]).placed(on(0.0), tilt);
        let load = world.add(load);
        run(&mut world, 120, &flat);
        assert!(world.piece(load).unwrap().asleep());
        world.piece_mut(floor).unwrap().surface.bounce = 0.0;
        run(&mut world, 2, &flat);
        assert!(world.piece(load).unwrap().asleep(), "nothing has changed");

        world.piece_mut(floor).unwrap().surface.friction = 0.0;
        let saved = serde_json::to_string(&world).unwrap();
        for mut world in [world, serde_json::from_str(&saved).unwrap()] {
            let before = world.piece(load).unwrap().centre();
            run(&mut world, 60, &flat);
            let gone = world.piece(load).unwrap().centre().distance(before);
            assert!(gone > 1.0, "{kind:?}: it slid {gone} m");
        }
    }
}

#[test]
fn a_crate_asleep_on_a_lift_rides_on_and_slides_off_once_it_is_ice() {
    let mut world = World::default();
    let lift = Piece::new(Kind::Moved, [block(Vec3::new(4.0, 0.25, 4.0))]);
    let lift = world.add(lift.placed(Vec3::Y, Quat::IDENTITY));
    let load = world.add(free(cube(0.25), Vec3::Y * 1.5));
    run(&mut world, 120, &flat);
    assert!(world.piece(load).unwrap().asleep());
    world.piece_mut(lift).unwrap().surface.friction = 0.0;
    run(&mut world, 1, &flat);
    assert!(!world.piece(load).unwrap().asleep());
    for tick in 1..=60_u8 {
        let at = Vec3::new(f32::from(tick) * 0.02, 1.0, 0.0);
        world.carry(lift, at, Quat::IDENTITY, TICK);
        run(&mut world, 1, &flat);
    }
    let at = world.piece(load).unwrap().centre();
    assert!(at.x.abs() < 0.01, "ice took it along to {at}");
}

use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Kind, Part, Piece, PieceId, Quat, Shape, Surface, Vec2, Vec3, World};

const DRUM: Shape = Shape::Drum {
    half: 0.4,
    radius: 0.3,
};
const BALL: Shape = Shape::Ball { radius: 0.25 };

fn centre(world: &World, id: PieceId) -> Vec3 {
    world.piece(id).unwrap().centre()
}

fn tilt(world: &World, id: PieceId) -> f32 {
    (world.piece(id).unwrap().place().1 * Vec3::Y).y
}

#[test]
fn every_shape_dropped_comes_to_rest_on_the_ground_and_sleeps() {
    let capsule = Shape::Capsule {
        half: 0.3,
        radius: 0.2,
    };
    for (shape, low, high) in [
        (cube(0.25), 0.25, 0.25),
        (BALL, 0.25, 0.25),
        (DRUM, 0.3, 0.4),
        (capsule, 0.2, 0.2),
    ] {
        let mut world = World::default();
        let turn = Quat::from_rotation_x(0.7) * Quat::from_rotation_z(0.4);
        let id = world.add(free(shape, Vec3::Y * 2.0).placed(Vec3::Y * 2.0, turn));
        run(&mut world, 600, &flat);
        let at = centre(&world, id);
        assert!(
            at.y > low - 0.01 && at.y < high + 0.01,
            "{shape:?} ended at {at}"
        );
        assert!(world.piece(id).unwrap().asleep(), "{shape:?} never slept");
    }
}

#[test]
fn a_stack_of_ten_crates_stands() {
    let mut world = World::default();
    let ids: Vec<PieceId> = (0..10_u8)
        .map(|i| world.add(free(cube(0.25), Vec3::Y * (0.25 + 0.51 * f32::from(i)))))
        .collect();
    run(&mut world, 900, &flat);
    for (i, id) in (0..10_u8).zip(&ids) {
        let at = centre(&world, *id);
        assert!(Vec2::new(at.x, at.z).length() < 0.02, "crate {i} at {at}");
        assert!((at.y - (0.25 + 0.5 * f32::from(i))).abs() < 0.03, "{at}");
        assert!(world.piece(*id).unwrap().asleep(), "crate {i} is awake");
    }
}

#[test]
fn a_pyramid_of_crates_stands_on_a_floor_that_is_a_piece() {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(10.0, 0.5, 10.0)), Vec3::Y * -0.5));
    let mut ids = Vec::new();
    for row in 0..6_u8 {
        for i in 0..(6 - row) {
            let x = (f32::from(i) + f32::from(row) * 0.5) * 0.55;
            let at = Vec3::new(x, 0.25 + 0.5 * f32::from(row), 0.0);
            ids.push((world.add(free(cube(0.25), at)), at));
        }
    }
    run(&mut world, 600, &|_| f32::NAN);
    for (id, from) in ids {
        let at = centre(&world, id);
        assert!(at.distance(from) < 0.05, "{from} went to {at}");
    }
}

#[test]
fn a_crate_holds_on_a_gentle_slope_and_slides_down_a_steep_one() {
    let slid = |rise: f32| {
        let slope = |at: Vec2| at.x * rise;
        let mut world = World::default();
        let turn = Quat::from_rotation_z(rise.atan());
        let up = turn * Vec3::Y * 0.26;
        let id = world.add(free(cube(0.25), up).placed(up, turn));
        run(&mut world, 120, &slope);
        up.x - centre(&world, id).x
    };
    assert!(slid(0.4).abs() < 0.02, "{}", slid(0.4));
    assert!(slid(1.2) > 1.0, "{}", slid(1.2));
}

#[test]
fn balls_and_drums_roll_down_a_slope() {
    let slope = |at: Vec2| at.x * 0.2;
    for (shape, turn) in [
        (BALL, Quat::IDENTITY),
        (DRUM, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    ] {
        let mut world = World::default();
        let from = Vec3::Y * 0.32;
        let id = world.add(free(shape, from).placed(from, turn));
        run(&mut world, 180, &slope);
        let piece = world.piece(id).unwrap();
        assert!(piece.centre().x < -3.0, "{shape:?} {}", piece.centre());
        assert!(piece.spin.z > 5.0, "it rolls: {}", piece.spin);
        assert!(piece.centre().z.abs() < 0.2, "{}", piece.centre());
    }
}

#[test]
fn a_ball_on_flat_ground_stops_by_itself() {
    let mut world = World::default();
    let mut ball = free(BALL, Vec3::Y * 0.25);
    ball.velocity = Vec3::X * 2.0;
    let id = world.add(ball);
    run(&mut world, 60, &flat);
    assert!(centre(&world, id).x > 1.0);
    run(&mut world, 1200, &flat);
    assert!(world.piece(id).unwrap().asleep());
}

#[test]
fn a_fast_ball_does_not_pass_a_thin_wall() {
    for speed in [20.0, 60.0, 150.0] {
        let mut world = World::default();
        world.add(fixed(
            block(Vec3::new(0.02, 2.0, 2.0)),
            Vec3::new(3.0, 1.0, 0.0),
        ));
        let mut ball = free(Shape::Ball { radius: 0.05 }, Vec3::Y);
        ball.velocity = Vec3::X * speed;
        let id = world.add(ball);
        run(&mut world, 60, &flat);
        assert!(centre(&world, id).x < 3.0, "at {speed} m/s");
    }
}

#[test]
fn a_fast_crate_does_not_fall_through_the_ground() {
    let mut world = World::default();
    let mut thing = free(cube(0.1), Vec3::Y * 5.0);
    thing.velocity = Vec3::Y * -90.0;
    let id = world.add(thing);
    for _ in 0..120 {
        world.step(TICK, &flat);
        assert!(centre(&world, id).y > 0.0);
    }
}

#[test]
fn a_bouncy_ball_bounces_and_a_dull_one_does_not() {
    let top = |bounce: f32| {
        let mut world = World::default();
        let surface = Surface {
            bounce,
            ..Surface::default()
        };
        let id = world.add(free(BALL, Vec3::Y * 1.25).with_surface(surface));
        run(&mut world, 30, &flat);
        let mut top = 0.0_f32;
        for _ in 0..40 {
            world.step(TICK, &flat);
            top = top.max(centre(&world, id).y - 0.25);
        }
        top
    };
    assert!((0.5..=0.75).contains(&top(0.8)), "{}", top(0.8));
    assert!(top(0.0) < 0.02, "{}", top(0.0));
}

#[test]
fn a_carried_piece_pushes_a_crate_and_wakes_it() {
    let mut world = World::default();
    let crate_id = world.add(free(cube(0.25), Vec3::new(1.0, 0.25, 0.0)));
    run(&mut world, 60, &flat);
    assert!(world.piece(crate_id).unwrap().asleep());
    let post = Shape::Capsule {
        half: 0.4,
        radius: 0.3,
    };
    let hand = world.add(Piece::new(Kind::Moved, [post]).placed(Vec3::Y * 0.7, Quat::IDENTITY));
    for i in 0..60_u8 {
        let at = Vec3::new(f32::from(i + 1) / 60.0, 0.7, 0.0);
        world.carry(hand, at, Quat::IDENTITY, TICK);
        world.step(TICK, &flat);
        assert!(centre(&world, hand).distance(at) < 1e-3);
    }
    assert!(
        centre(&world, crate_id).x > 1.5,
        "{}",
        centre(&world, crate_id)
    );
}

#[test]
fn taking_a_crate_from_under_another_drops_it() {
    let mut world = World::default();
    let low = world.add(free(cube(0.25), Vec3::Y * 0.25));
    let high = world.add(free(cube(0.25), Vec3::Y * 0.75));
    run(&mut world, 120, &flat);
    assert!(world.piece(high).unwrap().asleep());
    assert!(world.remove(low).is_some());
    run(&mut world, 60, &flat);
    assert!((centre(&world, high).y - 0.25).abs() < 0.02);
    assert_eq!(world.remove(low), None, "gone already");
    let new = world.add(free(cube(0.25), Vec3::X * 5.0));
    assert!(world.piece(low).is_none() && world.piece(new).is_some());
}

#[test]
fn ground_dug_away_drops_what_slept_on_it() {
    let mut world = World::default();
    let id = world.add(free(cube(0.25), Vec3::Y * 0.25));
    run(&mut world, 120, &flat);
    let dug = |_: Vec2| -1.0;
    run(&mut world, 30, &dug);
    assert!(centre(&world, id).y > 0.2, "asleep, it does not look");
    world.wake_near(Vec3::ZERO, 0.5);
    run(&mut world, 60, &dug);
    assert!((centre(&world, id).y + 0.75).abs() < 0.02);
}

#[test]
fn a_piece_of_parts_stands_on_its_legs_and_falls_off_an_edge() {
    let leg = |x: f32| Part {
        at: Vec3::new(x, 0.25, 0.0),
        ..block(Vec3::new(0.05, 0.25, 0.3)).into()
    };
    let top = Part {
        at: Vec3::Y * 0.55,
        ..block(Vec3::new(0.6, 0.05, 0.4)).into()
    };
    let table = || Piece::new(Kind::Free, [top, leg(-0.5), leg(0.5)]);
    let mut world = World::default();
    let id = world.add(table().placed(Vec3::Y * 0.1, Quat::IDENTITY));
    run(&mut world, 240, &flat);
    let (at, _) = world.piece(id).unwrap().place();
    assert!(at.length() < 0.02 && tilt(&world, id) > 0.999, "{at}");
    let cliff = |at: Vec2| if at.x < 0.0 { 0.0 } else { -3.0 };
    let id = world.add(table().placed(Vec3::new(0.3, 0.0, 5.0), Quat::IDENTITY));
    run(&mut world, 240, &cliff);
    assert!(centre(&world, id).y < -1.0, "{}", centre(&world, id));
}

#[test]
fn a_ray_finds_the_nearest_piece_and_its_side() {
    let mut world = World::default();
    let near = world.add(fixed(cube(0.5), Vec3::X * 3.0));
    let far = world.add(fixed(BALL, Vec3::X * 6.0));
    let tall = world.add(fixed(DRUM, Vec3::Z * 4.0));
    let hit = |way: Vec3, but| world.ray(Vec3::ZERO, way, 20.0, but);
    let strike = hit(Vec3::X * 7.0, None).unwrap();
    assert_eq!((strike.piece, strike.normal), (near, -Vec3::X));
    assert!((strike.far - 2.5).abs() < 1e-5);
    let past = hit(Vec3::X, Some(near)).unwrap();
    assert_eq!(past.piece, far);
    assert!((past.far - 5.75).abs() < 1e-5);
    assert_eq!(hit(Vec3::Z, None).unwrap().piece, tall);
    assert_eq!(hit(Vec3::Y, None), None);
    assert_eq!(world.ray(Vec3::ZERO, Vec3::X, 2.0, None), None);
}

#[test]
fn a_landing_is_heard_once() {
    let mut world = World::default();
    let id = world.add(free(cube(0.25), Vec3::Y * 1.25));
    let mut heard = Vec::new();
    for _ in 0..240 {
        world.step(TICK, &flat);
        heard.extend_from_slice(world.knocks());
    }
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!((heard[0].piece, heard[0].other), (id, None));
    assert!((heard[0].speed - 4.4).abs() < 0.4, "{}", heard[0].speed);
}

#[test]
fn a_drum_stands_on_a_block_on_either_end() {
    for turn in [0.01, 3.12, 3.16] {
        let mut world = World::default();
        world.add(fixed(cube(0.5), Vec3::new(0.0, 0.5, 0.0)));
        let at = Vec3::new(0.1, 1.45, 0.05);
        let id = world.add(free(DRUM, at).placed(at, Quat::from_rotation_z(turn)));
        run(&mut world, 30, &flat);
        for _ in 0..120 {
            world.step(TICK, &flat);
            let high = centre(&world, id).y;
            assert!((high - 1.4).abs() < 0.01, "turned {turn}: at {high}");
        }
        assert!(world.piece(id).unwrap().asleep());
    }
}

#[test]
fn a_fast_ball_hits_a_sleeping_crate_as_hard_as_one_that_is_awake() {
    let struck = |wait: usize| {
        let mut world = World::default();
        let crate_id = world.add(free(cube(0.25), Vec3::Y * 0.25));
        run(&mut world, wait, &flat);
        assert_eq!(world.piece(crate_id).unwrap().asleep(), wait > 60);
        let ball = world.add(free(BALL, Vec3::new(-1.04, 0.3, 0.0)));
        world.piece_mut(ball).unwrap().velocity = Vec3::X * 12.0;
        run(&mut world, 8, &flat);
        world.piece(crate_id).unwrap().velocity.x
    };
    let [awake, asleep] = [1, 120].map(struck);
    assert!(awake > 2.0, "{awake}");
    assert!((awake - asleep).abs() < 0.1, "{awake} and {asleep}");
}

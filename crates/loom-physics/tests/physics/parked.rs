use crate::cars::{car, go, state};
use crate::joints::centre;
use crate::{TICK, block, fixed, flat, free, run, with_piece};
use loom_physics::{Car, Drive, Kind, Piece, PieceId, Quat, Vec2, Vec3, World};

const LONG: Vec3 = Vec3::new(2.0, 0.1, 2.0);
const IDLE: Drive = Drive {
    push: 0.0,
    steer: 0.0,
    brake: 0.0,
};
const BRAKED: Drive = Drive { brake: 1.0, ..IDLE };

fn parked(floor: Piece) -> (World, Car, PieceId) {
    let (mut world, floor) = with_piece(World::default(), floor);
    let mut car = car(&mut world, Vec3::Y * 5.6);
    go(&mut world, &mut car, IDLE, 600, &flat);
    assert!(world.piece(car.body).unwrap().asleep());
    assert!(state(&world, &car).0.y > 5.4);
    (world, car, floor)
}

#[test]
fn a_car_asleep_on_a_bridge_falls_when_the_bridge_goes() {
    for taken in [true, false] {
        let (mut world, mut car, bridge) = parked(fixed(block(LONG), Vec3::Y * 5.0));
        if taken {
            assert!(world.remove(bridge).is_some());
        } else {
            world.put(bridge, Vec3::X * 50.0, Quat::IDENTITY);
        }
        go(&mut world, &mut car, IDLE, 240, &flat);
        let (at, _, _) = state(&world, &car);
        assert!((at.y - 0.45).abs() < 0.02, "taken {taken}: it is at {at}");
    }
}

#[test]
fn a_car_asleep_on_a_lift_goes_down_and_up_with_it() {
    let lift = Piece::new(Kind::Moved, [block(LONG)]).placed(Vec3::Y * 5.0, Quat::IDENTITY);
    let (mut world, mut car, lift) = parked(lift);
    let stood = state(&world, &car).0.y - 5.0;
    let ride = |world: &mut World, car: &mut Car, from: f32, by: f32| {
        for i in 1..=120_u8 {
            let at = Vec3::Y * (from + by * f32::from(i));
            world.carry(lift, at, Quat::IDENTITY, TICK);
            go(world, car, IDLE, 1, &flat);
            let over = state(world, car).0.y - at.y;
            assert!((over - stood).abs() < 0.12, "it is {over} above the lift");
        }
        for _ in 0..240 {
            let at = Vec3::Y * (from + by * 120.0);
            world.carry(lift, at, Quat::IDENTITY, TICK);
            go(world, car, IDLE, 1, &flat);
        }
        assert!(world.piece(car.body).unwrap().asleep());
    };
    ride(&mut world, &mut car, 5.0, -0.02);
    ride(&mut world, &mut car, 2.6, 0.02);
    assert!((state(&world, &car).0.y - 5.0 - stood).abs() < 0.02);
}

#[test]
fn a_car_and_the_loose_floor_under_it_sleep_and_wake_as_one() {
    let mut world = World::default();
    let raft = world.add(free(block(Vec3::new(1.5, 0.1, 1.5)), Vec3::Y * 0.1));
    let mut car = car(&mut world, Vec3::Y * 0.7);
    go(&mut world, &mut car, IDLE, 600, &flat);
    let asleep = |world: &World| [raft, car.body].map(|id| world.piece(id).unwrap().asleep());
    assert_eq!(asleep(&world), [true, true]);
    world.wake(raft);
    assert_eq!(asleep(&world), [false, false]);
    let saved = serde_json::to_string(&world).unwrap();
    assert!(serde_json::from_str::<World>(&saved).is_ok());
}

fn goes_down(ask: Drive, grip: Option<f32>) -> f32 {
    let slope = |at: Vec2| at.y * 0.25;
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 0.47);
    go(&mut world, &mut car, BRAKED, 600, &slope);
    let (stood, _, _) = state(&world, &car);
    assert!(world.piece(car.body).unwrap().asleep());
    car.grip = grip.unwrap_or(car.grip);
    go(&mut world, &mut car, ask, 300, &slope);
    stood.z - state(&world, &car).0.z
}

#[test]
fn a_car_asleep_on_a_slope_goes_when_its_brake_is_let_go_or_the_road_turns_to_ice() {
    assert!(goes_down(IDLE, None) > 3.0, "it rolls");
    assert!(goes_down(BRAKED, Some(0.02)) > 3.0, "it slides");
}

#[test]
fn a_parked_car_turns_its_wheels_and_sleeps_again() {
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 0.45);
    go(&mut world, &mut car, IDLE, 300, &flat);
    let left = Drive { steer: 0.4, ..IDLE };
    go(&mut world, &mut car, left, 1, &flat);
    assert!(!world.piece(car.body).unwrap().asleep());
    assert!((car.wheels[0].steered - 0.4).abs() < 1e-6);
    go(&mut world, &mut car, left, 120, &flat);
    assert!(world.piece(car.body).unwrap().asleep());
}

#[test]
fn a_car_given_numbers_that_are_none_does_not_stop_the_game() {
    let nan = f32::NAN;
    let bad: [fn(&mut Car, &mut World); 9] = [
        |car, _| car.wheels[0].radius = f32::NAN,
        |car, _| car.wheels[0].radius = -5.0,
        |car, _| car.wheels[0].radius = f32::INFINITY,
        |car, _| car.wheels[0].at = Vec3::splat(f32::NAN),
        |car, _| car.wheels[0].held = [f32::NAN; 2],
        |car, _| car.wheels[0].rolled = f32::NAN,
        |car, _| (car.travel, car.spring, car.grip) = (f32::NAN, f32::NAN, f32::NAN),
        |car, _| (car.travel, car.spring, car.grip) = (f32::MAX, f32::MAX, f32::MAX),
        |_, world| world.gravity = Vec3::Y * f32::NEG_INFINITY,
    ];
    for (i, spoil) in bad.into_iter().enumerate() {
        let mut world = World::default();
        let mut car = car(&mut world, Vec3::Y * 0.45);
        spoil(&mut car, &mut world);
        let ask = Drive { push: 50.0, ..IDLE };
        go(&mut world, &mut car, ask, 60, &flat);
        car.drive(&mut world, ask, f32::INFINITY, &flat);
        car.drive(&mut world, ask, nan, &flat);
        run(&mut world, 1, &flat);
        assert!(centre(&world, car.body).is_finite(), "case {i}");
        for wheel in &car.wheels {
            let all = [wheel.radius, wheel.up, wheel.rolled, wheel.steered];
            let sound = all.iter().chain(&wheel.held).all(|of| of.is_finite());
            assert!(sound, "case {i}: {wheel:?}");
        }
    }
}

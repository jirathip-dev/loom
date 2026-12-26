use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Car, Drive, Hold, Part, Quat, Vec2, Vec3, Wheel, World};

pub(crate) fn car(world: &mut World, at: Vec3) -> Car {
    let body = world.add(free(block(Vec3::new(0.5, 0.2, 0.9)), at));
    let wheel = |x: f32, z: f32| Wheel {
        steers: z > 0.0,
        drives: z < 0.0,
        ..Wheel::new(Vec3::new(x, -0.2, z), 0.25)
    };
    let wheels = [(-0.5, 0.7), (0.5, 0.7), (-0.5, -0.7), (0.5, -0.7)];
    Car::new(body, wheels.map(|(x, z)| wheel(x, z)).to_vec())
}

pub(crate) fn go(
    world: &mut World,
    car: &mut Car,
    ask: Drive,
    ticks: usize,
    ground: &dyn Fn(Vec2) -> f32,
) {
    for _ in 0..ticks {
        car.drive(world, ask, TICK, ground);
        world.step(TICK, ground);
    }
}

pub(crate) fn state(world: &World, car: &Car) -> (Vec3, Quat, Vec3) {
    let body = world.piece(car.body).unwrap();
    let (at, turn) = body.place();
    (at, turn, body.velocity)
}

#[test]
fn a_car_set_down_stands_on_its_wheels_and_sleeps() {
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 0.8);
    go(&mut world, &mut car, Drive::default(), 600, &flat);
    let (at, turn, _) = state(&world, &car);
    assert!((at.y - 0.45).abs() < 0.02, "it stands at {at}");
    assert!((turn * Vec3::Y).y > 0.999);
    assert!(world.piece(car.body).unwrap().asleep());
    assert!(car.wheels.iter().all(|wheel| wheel.grounded));
}

#[test]
fn a_car_drives_ahead_turns_left_and_brakes() {
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 0.45);
    let push = Drive {
        push: 900.0,
        ..Drive::default()
    };
    go(&mut world, &mut car, push, 120, &flat);
    let (at, _, speed) = state(&world, &car);
    assert!(at.z > 1.5 && at.x.abs() < 0.05, "it went to {at}");
    assert!(speed.z > 2.0 && speed.z < 5.0, "{speed}");
    let left = Drive {
        push: 100.0,
        steer: 0.35,
        ..Drive::default()
    };
    go(&mut world, &mut car, left, 60, &flat);
    let (_, turn, _) = state(&world, &car);
    assert!((turn * Vec3::Z).x > 0.3, "it faces {}", turn * Vec3::Z);
    assert!((turn * Vec3::Y).y > 0.97, "it leans");
    let stop = Drive {
        brake: 1.0,
        ..Drive::default()
    };
    go(&mut world, &mut car, stop, 90, &flat);
    let (_, _, speed) = state(&world, &car);
    assert!(speed.length() < 0.05, "{speed}");
}

#[test]
fn a_braked_car_holds_on_a_slope_and_a_loose_one_rolls_down() {
    let slope = |at: Vec2| at.y * 0.25;
    for (brake, stays) in [(1.0, true), (0.0, false)] {
        let mut world = World::default();
        let mut car = car(&mut world, Vec3::Y * 0.47);
        let ask = Drive {
            brake,
            ..Drive::default()
        };
        go(&mut world, &mut car, ask, 300, &slope);
        let (at, _, _) = state(&world, &car);
        assert_eq!(at.z.abs() < 0.15, stays, "brake {brake}: it is at {at}");
        assert!(stays || at.z < -3.0);
    }
}

#[test]
fn a_car_climbs_a_plank_and_pulls_a_cart() {
    let mut world = World::default();
    world.add(fixed(
        block(Vec3::new(2.0, 0.05, 1.0)),
        Vec3::new(0.0, 0.05, 4.0),
    ));
    let mut front = car(&mut world, Vec3::Y * 0.45);
    let mut cart = car(&mut world, Vec3::new(0.0, 0.45, -2.4));
    for wheel in &mut cart.wheels {
        (wheel.drives, wheel.steers) = (false, false);
    }
    let pin = Vec3::new(0.0, 0.4, -1.2);
    let hold = Hold::Ball {
        swing: 1.2,
        twist: 0.5,
        stiffness: 0.0,
    };
    world
        .join([front.body, cart.body], pin, Vec3::NEG_Z, hold)
        .unwrap();
    let ask = Drive {
        push: 1200.0,
        ..Drive::default()
    };
    let mut highest = 0.0_f32;
    for _ in 0..240 {
        cart.drive(&mut world, Drive::default(), TICK, &flat);
        front.drive(&mut world, ask, TICK, &flat);
        world.step(TICK, &flat);
        highest = highest.max(state(&world, &front).0.y);
    }
    let [one, other] = [&front, &cart].map(|car| state(&world, car).0);
    assert!(highest > 0.5, "it never rose above {highest}");
    assert!(one.z > 5.0, "it went to {one}");
    assert!((one.distance(other) - 2.4).abs() < 0.1, "{one} {other}");
}

#[test]
fn a_car_without_ground_falls_and_one_without_wheels_is_a_box() {
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 5.0);
    go(&mut world, &mut car, Drive::default(), 60, &|_| f32::NAN);
    assert!(state(&world, &car).0.y < 1.0);
    assert!(car.wheels.iter().all(|wheel| !wheel.grounded));
    let body = world.add(free(cube(0.2), Vec3::Y));
    let mut bare = Car::new(body, Vec::new());
    let ask = Drive {
        push: f32::NAN,
        steer: f32::NAN,
        brake: f32::NAN,
    };
    go(&mut world, &mut bare, ask, 1, &flat);
    run(&mut world, 1, &flat);
    assert!(state(&world, &bare).0.is_finite());
}

#[test]
fn a_wheel_that_meets_a_light_crate_in_the_air_does_not_shoot_it_away() {
    let mut world = World::default();
    let mut car = car(&mut world, Vec3::Y * 0.45);
    let part = Part {
        density: 80.0,
        ..Part::from(cube(0.1))
    };
    let id = world.add(free(part, Vec3::new(-0.55, 0.26, 0.7)));
    let mut fastest = 0.0_f32;
    for _ in 0..60 {
        go(&mut world, &mut car, Drive::default(), 1, &flat);
        fastest = fastest.max(world.piece(id).unwrap().velocity.length());
    }
    assert!(fastest < 6.0, "it went at {fastest}");
}

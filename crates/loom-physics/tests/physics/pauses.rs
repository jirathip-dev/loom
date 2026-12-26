use crate::joints::centre;
use crate::{TICK, block, cube, flat, free, run};
use loom_physics::{Car, Drive, Vec3, Wheel, World};

const PAUSES: [f32; 5] = [0.0, 1e-9, 5e-7, -1.0, f32::NAN];

#[test]
fn presses_do_not_pile_up_while_a_game_is_paused() {
    for pause in PAUSES {
        for ticks in [1, 60, 600] {
            let mut world = World::default();
            let id = world.add(free(cube(0.25), Vec3::Y * 2.0));
            let press = |world: &mut World| {
                let piece = world.piece(id).unwrap();
                let (weight, at) = (Vec3::Y * 9.81 * piece.mass(), piece.centre());
                world.press(id, weight, at + Vec3::X * 0.1);
                world.press(id, weight * 0.0, at);
            };
            for _ in 0..ticks {
                press(&mut world);
                world.step(pause, &flat);
            }
            run(&mut world, 1, &flat);
            let piece = world.piece(id).unwrap();
            assert!(
                (piece.velocity.y + 9.81 * TICK).abs() < 0.001 && piece.spin == Vec3::ZERO,
                "{ticks} ticks of {pause} s: {} {}",
                piece.velocity,
                piece.spin
            );
        }
    }
}

#[test]
fn a_parked_car_stays_where_it_is_through_a_pause() {
    for pause in PAUSES {
        let mut world = World::default();
        let body = world.add(free(block(Vec3::new(0.8, 0.3, 1.8)), Vec3::Y * 0.8));
        let wheels = [(-0.7, 1.2), (0.7, 1.2), (-0.7, -1.2), (0.7, -1.2)];
        let wheels = wheels.map(|(x, z)| Wheel::new(Vec3::new(x, -0.3, z), 0.35));
        let mut car = Car::new(body, wheels.to_vec());
        let mut drive = |world: &mut World, dt: f32, ticks: usize| {
            let mut high = f32::MIN;
            for _ in 0..ticks {
                car.drive(world, Drive::default(), dt, &flat);
                world.step(dt, &flat);
                high = high.max(centre(world, body).y);
            }
            high
        };
        drive(&mut world, TICK, 120);
        let parked = centre(&world, body);
        world.wake(body);
        drive(&mut world, pause, 600);
        let high = drive(&mut world, TICK, 120);
        assert!(
            high - parked.y < 0.01,
            "after ticks of {pause} s it rose from {parked} to {high}"
        );
    }
}

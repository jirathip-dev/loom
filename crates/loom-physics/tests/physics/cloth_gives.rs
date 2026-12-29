use crate::cloth::{coarse, sheet};
use crate::cloth_sure::pinned;
use crate::{cube, free, run};
use loom_physics::{Piece, Press, Quat, Shape, Soft, SoftId, Vec3, World};

type Led = Option<(Vec3, f32)>;

const LOOSE: Led = Some((Vec3::new(0.0, -10.0, 0.0), f32::INFINITY));
const STIFF: Led = Some((Vec3::ZERO, 0.0));

fn led(world: &mut World, (id, at): (SoftId, Vec3), led: Led) {
    if let Some((off, gives)) = led {
        world.lead(id, &|own| own + at + off, gives);
    }
}

fn pressed((soft, at): (&Soft, Vec3), thing: Option<Piece>, how: Led, ground: f32) -> [Press; 2] {
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(at, Quat::IDENTITY));
    if let Some(thing) = thing {
        world.add(thing);
    }
    let mut each = Vec::new();
    for _ in 0..60 {
        led(&mut world, (id, at), how);
        run(&mut world, 1, &|_| ground);
        each.extend(world.presses().first().copied());
    }
    [each[0], each[each.len() - 1]]
}

fn near(one: f32, other: f32, by: f32) -> bool {
    (one - other).abs() < by * other.abs()
}

#[test]
fn it_takes_as_much_to_stop_a_loose_one_whether_or_not_a_pose_says_where_it_may_be() {
    let soft = sheet(1.0, 1.0, coarse());
    let mass = soft.mass();
    for at in [Vec3::Y * 0.1, Vec3::new(300.0, 0.1, -200.0)] {
        let [free, _] = pressed((&soft, at), None, None, 0.0);
        assert!(free.speed > 1.0, "{free:?}");
        assert!(near(free.impulse, mass * free.speed, 0.01), "{free:?}");
        for how in [LOOSE, Some((Vec3::ZERO, f32::INFINITY))] {
            let [posed, _] = pressed((&soft, at), None, how, 0.0);
            assert!(
                near(posed.impulse, free.impulse, 0.01),
                "{posed:?} {free:?}"
            );
        }
    }
}

#[test]
fn it_takes_all_of_a_ball_to_stop_it_on_what_cannot_go_away() {
    let ball = |at: Vec3| {
        let mut ball = free(Shape::Ball { radius: 0.05 }, at);
        ball.velocity = Vec3::NEG_Y * 5.0;
        ball
    };
    let mass = ball(Vec3::ZERO).mass();
    let loose = sheet(1.0, 1.0, coarse());
    let held = pinned(loose.clone());
    for (x, z) in [(0.5, 0.5), (0.53, 0.47), (0.55, 0.5)] {
        let ball = ball(Vec3::new(x, 1.2, z));
        let on = |soft: &Soft, how: Led| {
            let [first, _] = pressed((soft, Vec3::Y), Some(ball.clone()), how, f32::MIN);
            first
        };
        for (which, press) in [on(&held, None), on(&held, STIFF), on(&loose, STIFF)]
            .iter()
            .enumerate()
        {
            assert!(
                near(press.impulse, mass * press.speed, 0.01),
                "{which}: {press:?}"
            );
        }
        let gives = on(&loose, None);
        assert!(
            gives.impulse < 0.5 * mass * gives.speed,
            "{gives:?} is a sheet that goes along"
        );
    }
}

#[test]
fn a_pose_that_holds_nothing_makes_no_dent_in_what_lies_flat() {
    let soft = sheet(1.0, 1.0, coarse());
    for at in [Vec3::Y * 0.01, Vec3::new(400.0, 0.01, 300.0)] {
        for load in [None, Some(free(cube(0.15), at + Vec3::new(0.5, 0.2, 0.4)))] {
            let last = |how: Led| pressed((&soft, at), load.clone(), how, 0.0)[1].depth;
            let free = last(None);
            assert!(free < 0.005, "{free} deep");
            for how in [LOOSE, Some((Vec3::X * 3.0, f32::MAX))] {
                let posed = last(how);
                assert!((posed - free).abs() < 0.001, "{posed} for {free}");
            }
        }
    }
}

#[test]
fn close_layers_stay_two_however_close_they_are_made() {
    for at in [
        Vec3::ZERO,
        Vec3::new(20.0, 0.0, -30.0),
        Vec3::X * 60.0,
        Vec3::Y * 60.0,
        Vec3::new(500.0, 0.0, -4000.0),
    ] {
        for apart in [5e-5, 9e-5, 1.1e-4, 1.5e-4, 1e-3] {
            let square = |y: f32| {
                let corners = [[0.0, 0.0], [0.0, 0.1], [0.1, 0.1], [0.1, 0.0]];
                corners.map(|[x, z]| at + Vec3::new(x, y, z))
            };
            let mut soft = Soft::cloth([square(0.0), square(apart)], coarse());
            assert_eq!(soft.places().len(), 8, "{apart} apart at {at}");
            for corner in square(0.0) {
                soft.hold(corner);
            }
            let mut world = World::default();
            let id = world.add_soft(soft.clone());
            world.soft_mut(id).unwrap().throw(Vec3::Y, Vec3::ZERO);
            run(&mut world, 6, &|_| f32::MIN);
            let now = world.soft(id).unwrap();
            for (was, is) in soft.places().iter().zip(now.places()) {
                let upper = was.y - at.y > apart * 0.5;
                let up = is.y - was.y;
                assert_eq!(up > 0.02, upper, "{apart} apart: {was} went {up}");
            }
        }
    }
}

#[test]
fn sides_that_are_the_same_but_for_rounding_are_sewn_into_one() {
    let turn = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.3);
    for off in [
        Vec3::ZERO,
        Vec3::new(3.0, 1.0, -7.0),
        Vec3::new(-60.0, 2.0, 500.0),
    ] {
        let at = |x: f32, z: f32| turn * Vec3::new(x, 0.0, z) + off;
        let square = |x: f32| [at(x, 0.0), at(x, 0.1), at(x + 0.1, 0.1), at(x + 0.1, 0.0)];
        let mut next = square(0.1);
        for corner in &mut next[..2] {
            *corner = Vec3::from(corner.to_array().map(f32::next_up));
        }
        let soft = Soft::cloth([square(0.0), next], coarse());
        assert_eq!(soft.places().len(), 6, "at {off}");
    }
}

#[test]
fn a_long_row_of_panels_that_is_turned_is_one_cloth_all_along() {
    let turns = [(0.7, 0.3), (0.0, 1.5), (2.0, -0.01)];
    for (side, slope) in turns {
        let turn = Quat::from_rotation_y(side) * Quat::from_rotation_z(slope);
        for off in [Vec3::ZERO, Vec3::new(40.0, -3.0, 200.0)] {
            let row = (0..100_u8).map(|panel| {
                let from = f32::from(panel) * 0.1;
                let to = from + 0.1;
                let corners = [(from, 0.0), (from, 0.1), (to, 0.1), (to, 0.0)];
                corners.map(|(x, z)| turn * Vec3::new(x, 0.0, z) + off)
            });
            let soft = Soft::cloth(row, coarse());
            assert_eq!(soft.places().len(), 202, "{turn} at {off}");
        }
    }
}

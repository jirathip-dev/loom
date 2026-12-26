use crate::joints::arm;
use crate::{TICK, cube, fixed, flat, run};
use loom_physics::{Hold, JointId, Kind, Piece, PieceId, Quat, Shape, Vec3, World};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

fn hinge(limits: [f32; 2], speed: f32, torque: f32) -> Hold {
    Hold::Hinge {
        limits: Some(limits),
        speed,
        torque,
    }
}

fn lid(hold: Hold) -> (World, PieceId, JointId) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let (lid, joint) = arm(&mut world, hold, Vec3::Z);
    let piece = world.piece_mut(lid).unwrap();
    (piece.drag, piece.spin_drag) = (0.0, 0.0);
    (world, lid, joint)
}

fn turned(world: &World, id: PieceId, last: f32) -> f32 {
    let (_, turn) = world.piece(id).unwrap().place();
    let angle = 2.0 * turn.z.atan2(turn.w);
    last + (angle - last) - TAU * ((angle - last) / TAU).round()
}

const LIMITS: [[f32; 2]; 9] = [
    [0.0, PI],
    [-PI, 0.0],
    [-PI, PI],
    [0.0, 3.13],
    [-3.13, 3.13],
    [0.0, 9.0],
    [-9.0, 9.0],
    [2.0, PI],
    [-0.5, 1.0],
];

fn stays_within(limits: [f32; 2], hold: Hold, start: f32) {
    for (substeps, over, rest) in [(1, 0.3, 0.2), (4, 0.1, 0.02)] {
        let (mut world, lid, _) = lid(hold);
        world.substeps = substeps;
        let piece = world.piece_mut(lid).unwrap();
        let centre = piece.centre() - Vec3::Y * 5.0;
        piece.spin = Vec3::Z * start;
        piece.velocity = piece.spin.cross(centre);
        let [low, high] = [limits[0].clamp(-PI, 0.0), limits[1].min(PI)];
        let mut angle = 0.0;
        for tick in 0..900 {
            run(&mut world, 1, &flat);
            angle = turned(&world, lid, angle);
            assert!(
                angle > low - over && angle < high + over,
                "{limits:?} from {start} rad/s, {substeps} substeps, tick {tick}: {angle}"
            );
        }
        assert!(
            angle > low - rest && angle < high + rest,
            "{limits:?} from {start} rad/s, {substeps} substeps, it ended at {angle}"
        );
    }
}

#[test]
fn a_lid_thrown_open_stops_at_its_limit_however_far_that_is() {
    for limits in LIMITS {
        for start in [-12.0, -3.0, 0.7, 3.0, 12.0] {
            stays_within(limits, hinge(limits, 0.0, 0.0), start);
        }
    }
}

#[test]
fn a_motor_does_not_push_through_a_limit_of_half_a_turn() {
    for limits in LIMITS {
        for speed in [-5.0, 5.0] {
            stays_within(limits, hinge(limits, speed, 500.0), 0.0);
        }
    }
}

#[test]
fn a_lid_at_half_a_turn_is_held_there_after_a_load_and_after_a_new_limit() {
    let (world, lid, joint) = {
        let (mut world, lid, joint) = lid(hinge([-PI, PI], 5.0, 500.0));
        run(&mut world, 120, &flat);
        (world, lid, joint)
    };
    let saved = serde_json::to_string(&world).unwrap();
    let mut world: World = serde_json::from_str(&saved).unwrap();
    world.wake(lid);
    run(&mut world, 120, &flat);
    let angle = turned(&world, lid, PI);
    assert!((angle - PI).abs() < 0.02, "loaded, it is at {angle}");
    world.joint_mut(joint).unwrap().hold = hinge([0.0, 1.0], 0.0, 0.0);
    let mut last = angle;
    for _ in 0..240 {
        run(&mut world, 1, &flat);
        last = turned(&world, lid, last);
    }
    assert!((-0.02..1.02).contains(&last), "closed, it is at {last}");
}

#[test]
fn a_sail_that_went_round_many_times_does_not_unwind_when_it_gets_limits() {
    let free = Hold::Hinge {
        limits: None,
        speed: 6.0,
        torque: 500.0,
    };
    let (mut world, sail, joint) = lid(free);
    run(&mut world, 700, &flat);
    let from = turned(&world, sail, 0.0);
    world.joint_mut(joint).unwrap().hold = hinge([-PI, PI], 0.0, 500.0);
    let (mut last, mut gone) = (from, 0.0);
    for _ in 0..240 {
        run(&mut world, 1, &flat);
        let now = turned(&world, sail, last);
        gone += (now - last).abs();
        last = now;
    }
    assert!(gone < 0.5, "it went {gone} from {from}");
}

fn limb(swing: f32, twist: f32, (nth, push): (f32, f32)) -> f32 {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let socket = world.add(fixed(cube(0.05), Vec3::ZERO));
    let turn = Quat::from_rotation_z(-FRAC_PI_2);
    let capsule = Shape::Capsule {
        half: 0.12,
        radius: 0.05,
    };
    let mut limb = Piece::new(Kind::Free, [capsule]).placed(Vec3::X * 0.17, turn);
    (limb.drag, limb.spin_drag) = (0.0, 0.0);
    let way = |by: f32| (nth * by).sin() * push;
    limb.velocity = Vec3::new(way(1.3), way(2.9), way(4.7));
    limb.spin = Vec3::new(way(3.1), way(5.3), way(0.9)) * 5.0;
    let limb = world.add(limb);
    let hold = Hold::Ball {
        swing,
        twist,
        stiffness: 0.0,
    };
    world.join([socket, limb], Vec3::ZERO, Vec3::X, hold);
    world.step(TICK, &|_| f32::NAN);
    let energy = |world: &World| world.piece(limb).unwrap().energy();
    let before = energy(&world);
    let after = (0..300).map(|_| {
        run(&mut world, 1, &|_| f32::NAN);
        let (_, turn) = world.piece(limb).unwrap().place();
        let turned = turn * Quat::from_rotation_z(FRAC_PI_2);
        let (lean, angle) = (
            (turned * Vec3::X).angle_between(Vec3::X),
            (2.0 * turned.x.atan2(turned.w)).abs(),
        );
        assert!(
            lean > 2.4 || angle.min(TAU - angle) < twist + 0.05,
            "leant {lean} it twisted {angle}, not {twist}"
        );
        energy(&world)
    });
    after.fold(0.0, f32::max) / before
}

#[test]
fn a_limb_gains_nothing_from_its_limits_however_far_it_leans() {
    for swing in [1.4, 2.0, 2.5, 2.8, 4.0] {
        for twist in [0.0, 0.4, 2.8] {
            for push in [0.3, 3.0] {
                for i in 0..15_u8 {
                    let gain = limb(swing, twist, (f32::from(i) + 0.5, push));
                    assert!(
                        gain < 1.1,
                        "swing {swing}, twist {twist}, push {i} of {push} m/s: {gain} times"
                    );
                }
            }
        }
    }
}

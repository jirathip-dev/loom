use crate::cloth::{coarse, lowest, sheet, strain};
use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Cloth, Kind, Part, Piece, Quat, Shape, Soft, SoftId, Vec3, World};

const RADIUS: f32 = 0.12;

pub(crate) fn all_over(soft: &Soft) -> Vec<Vec3> {
    let mut all = soft.places().to_vec();
    for face in soft.faces() {
        let [a, b, c] = face.map(|node| soft.places()[usize::try_from(node).unwrap()]);
        for (u, v) in [
            (0.5, 0.25),
            (0.25, 0.5),
            (0.25, 0.25),
            (0.33, 0.33),
            (0.5, 0.5),
            (0.0, 0.5),
            (0.5, 0.0),
        ] {
            all.push(a * (1.0 - u - v) + b * u + c * v);
        }
    }
    all
}

pub(crate) fn off(shape: Shape, at: Vec3) -> f32 {
    match shape {
        Shape::Ball { radius } => at.length() - radius,
        Shape::Capsule { half, radius } => at.distance(Vec3::Y * at.y.clamp(-half, half)) - radius,
        Shape::Block { half } => (at.abs() - half).max_element(),
        Shape::Drum { half, radius } => {
            (Vec3::new(at.x, 0.0, at.z).length() - radius).max(at.y.abs() - half)
        }
    }
}

pub(crate) fn deepest(world: &World, id: SoftId, piece: &Piece, shape: Shape) -> f32 {
    let into = piece.matrix().inverse();
    let each = all_over(world.soft(id).unwrap()).into_iter();
    each.map(|at| off(shape, into.transform_point3(at)))
        .fold(f32::MAX, f32::min)
}

fn over(world: &mut World, up: f32) -> (SoftId, Soft) {
    let of = Cloth {
        grain: 0.07,
        ..Cloth::default()
    };
    let soft = sheet(0.8, 0.8, of);
    let at = Vec3::new(-0.37, up, -0.42);
    let id = world.add_soft(soft.clone().placed(at, Quat::from_rotation_y(0.1)));
    (id, soft)
}

#[test]
fn it_wraps_round_any_hard_shape_and_none_shows_through() {
    let shapes = [
        (Shape::Ball { radius: 0.2 }, Quat::IDENTITY),
        (block(Vec3::new(0.15, 0.2, 0.2)), Quat::IDENTITY),
        (
            Shape::Capsule {
                half: 0.15,
                radius: RADIUS,
            },
            Quat::from_rotation_z(1.5),
        ),
        (
            Shape::Drum {
                half: 0.2,
                radius: 0.15,
            },
            Quat::IDENTITY,
        ),
    ];
    for (shape, turn) in shapes {
        let mut world = World::default();
        let piece = Piece::new(Kind::Fixed, [shape]).placed(Vec3::Y * 0.2, turn);
        let piece = world.add(piece);
        let (id, rest) = over(&mut world, 0.5);
        for tick in 0..100 {
            run(&mut world, 1, &flat);
            if tick % 5 == 4 {
                let own = world.piece(piece).unwrap();
                let deep = deepest(&world, id, own, shape);
                assert!(deep > -0.004, "{shape:?} shows by {deep} at {tick}");
            }
        }
        let soft = world.soft(id).unwrap();
        assert!(lowest(soft) < 0.1, "{shape:?}: it hangs down beside it");
        assert!(lowest(soft) > -0.003, "{shape:?}: {}", lowest(soft));
        let top = soft.places().iter().map(|at| at.y).fold(0.0, f32::max);
        assert!(top > 0.3, "{shape:?}: it lies on top, not at {top}");
        let [_, most] = strain(soft, &rest);
        assert!(most < 0.05, "{shape:?}: stretched by {most}");
    }
}

#[test]
fn it_lies_on_a_pillow_and_presses_it() {
    let filling = Part {
        density: 60.0,
        ..block(Vec3::new(0.17, 0.07, 0.13)).into()
    };
    let mut pillow = Soft::stuffed([filling], 0.08);
    pillow.firmness = 8000.0;
    let mut world = World::default();
    let under = world.add_soft(pillow.placed(Vec3::Y * 0.08, Quat::IDENTITY));
    let of = Cloth {
        weight: 0.4,
        grain: 0.06,
        ..Cloth::default()
    };
    let soft = sheet(0.8, 0.7, of);
    let id = world.add_soft(
        soft.clone()
            .placed(Vec3::new(-0.4, 0.5, -0.35), Quat::from_rotation_x(0.12)),
    );
    let mut most = 0.0_f32;
    for tick in 0..180 {
        run(&mut world, 1, &flat);
        let sinks = if tick < 60 { 0.01 } else { 0.002 };
        let now = world.soft(id).unwrap();
        most = most.max(strain(now, &soft)[1]);
        let skin: Vec<(Vec3, Vec3)> = world.soft(under).unwrap().skin().collect();
        for at in all_over(now) {
            for (on, out) in &skin {
                let up = (at - *on).dot(*out);
                let aside = (at - *on - *out * up).length();
                assert!(
                    aside > 0.01 || up > -sinks || up < -0.06,
                    "{up} into it at {tick}"
                );
            }
        }
    }
    assert!(most < 0.08, "stretched by {most}");
    let soft = world.soft(id).unwrap();
    assert!(soft.asleep() && world.soft(under).unwrap().asleep());
    assert!(lowest(soft) < 0.01);
}

#[test]
fn a_crate_lies_on_it_and_sleeps_on_it() {
    let mut world = World::default();
    let soft = sheet(1.0, 1.0, coarse());
    let id = world.add_soft(soft.placed(Vec3::new(-0.5, 0.01, -0.5), Quat::IDENTITY));
    let load = world.add(free(cube(0.15), Vec3::new(0.03, 0.4, 0.05)));
    let mut told = false;
    for _ in 0..180 {
        run(&mut world, 1, &flat);
        let mut each = world.presses().iter();
        told |= each.any(|press| press.soft == id && press.other == Some(load.into()));
    }
    assert!(told, "the crate on it is not told of");
    let on = world.piece(load).unwrap();
    assert!((on.centre().y - 0.15).abs() < 0.01, "{}", on.centre());
    assert!(on.asleep() && world.soft(id).unwrap().asleep());
}

fn net() -> (World, SoftId, Soft) {
    let mut soft = sheet(1.0, 1.0, coarse());
    let brink = |at: &Vec3| [at.x, at.z].into_iter().any(|on| on < 0.001 || on > 0.999);
    let edge = soft.places().iter().copied().filter(brink);
    for at in edge.collect::<Vec<Vec3>>() {
        soft.hold(at);
    }
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(Vec3::Y, Quat::IDENTITY));
    (world, id, soft)
}

fn ball(mass: f32) -> Part {
    let volume = 4.0 / 3.0 * std::f32::consts::PI * RADIUS.powi(3);
    Part {
        density: mass / volume,
        ..Shape::Ball { radius: RADIUS }.into()
    }
}

#[test]
fn it_bears_a_load_and_sags_more_under_a_heavier_one() {
    let sags = [0.2, 1.0].map(|mass| {
        let (mut world, id, _) = net();
        world.soft_mut(id).unwrap().damping = 20.0;
        let load = world.add(free(ball(mass), Vec3::new(0.52, 1.0 + RADIUS, 0.47)));
        run(&mut world, 300, &flat);
        1.0 + RADIUS - world.piece(load).unwrap().centre().y
    });
    assert!(sags[0] > 0.01 && sags[1] < 0.3, "{sags:?}");
    assert!(sags[1] > sags[0] * 1.2, "{sags:?}");
}

#[test]
fn what_is_thrown_at_it_does_not_go_through() {
    for speed in [3.0, 10.0, 20.0] {
        for aside in [0.5, 0.45, 0.53] {
            let (mut world, _, _) = net();
            let mut thrown = free(ball(0.2), Vec3::new(aside, 1.6, 0.47));
            thrown.velocity = Vec3::NEG_Y * speed;
            let thrown = world.add(thrown);
            for _ in 0..40 {
                run(&mut world, 1, &flat);
                let up = world.piece(thrown).unwrap().centre().y;
                assert!(up > 0.3, "at {speed} m/s it went through to {up}");
            }
        }
    }
}

#[test]
fn it_does_not_go_through_a_wall_it_is_thrown_at() {
    for speed in [5.0, 20.0, 60.0] {
        for turn in [Quat::from_rotation_x(1.4), Quat::from_rotation_x(0.3)] {
            let mut world = World::default();
            world.gravity = Vec3::ZERO;
            world.add(fixed(block(Vec3::new(4.0, 4.0, 0.02)), Vec3::ZERO));
            let mut soft = sheet(0.5, 0.5, coarse()).placed(Vec3::Z * 0.6, turn);
            soft.throw(Vec3::NEG_Z * speed, Vec3::ZERO);
            let id = world.add_soft(soft);
            for _ in 0..40 {
                world.step(TICK, &|_| f32::NEG_INFINITY);
                let all = all_over(world.soft(id).unwrap()).into_iter();
                let least = all.map(|at| at.z).fold(f32::MAX, f32::min);
                assert!(least > 0.0, "at {speed} m/s it got to {least}");
            }
        }
    }
}

use crate::joints::centre;
use crate::{TICK, block, fixed, run};
use loom_physics::{Kind, Part, Piece, Quat, Shape, Vec3, World};
use std::f32::consts::FRAC_PI_2;

fn at(shape: Shape, at: Vec3) -> Part {
    Part { at, ..shape.into() }
}

fn dumbbell() -> Vec<Part> {
    let ball = Shape::Ball { radius: 0.15 };
    let bar = Shape::Capsule {
        half: 0.4,
        radius: 0.04,
    };
    let bar = Part {
        turn: Quat::from_rotation_z(FRAC_PI_2),
        ..bar.into()
    };
    vec![at(ball, Vec3::X * 0.4), at(ball, Vec3::X * -0.4), bar]
}

fn balls() -> Vec<Part> {
    dumbbell().into_iter().take(2).collect()
}

fn hammer() -> Vec<Part> {
    let head = at(block(Vec3::new(0.15, 0.06, 0.06)), Vec3::Y * 0.4);
    let head = Part {
        density: 5000.0,
        ..head
    };
    vec![block(Vec3::new(0.04, 0.4, 0.04)).into(), head]
}

fn table() -> Vec<Part> {
    let top = at(block(Vec3::new(0.5, 0.03, 0.3)), Vec3::Y * 0.4);
    let legs = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)].map(|(x, z)| {
        let leg = Vec3::new(x * 0.45, 0.17, z * 0.25);
        at(block(Vec3::new(0.03, 0.2, 0.03)), leg)
    });
    [vec![top], legs.to_vec()].concat()
}

fn spool() -> Vec<Part> {
    let end = Shape::Drum {
        half: 0.05,
        radius: 0.25,
    };
    let pole = Shape::Drum {
        half: 0.4,
        radius: 0.04,
    };
    vec![at(end, Vec3::Y * 0.4), at(end, Vec3::Y * -0.4), pole.into()]
}

fn stick() -> Vec<Part> {
    vec![block(Vec3::new(0.5, 0.05, 0.05)).into()]
}

fn leant(nth: f32) -> Quat {
    let [x, y, z] = [2.4, 3.7, 1.3].map(|by: f32| by * nth);
    Quat::from_rotation_x(x) * Quat::from_rotation_y(y) * Quat::from_rotation_z(z)
}

fn thrown(parts: &[Part], (from, nth): (Vec3, f32), velocity: Vec3) -> Piece {
    let mut piece = Piece::new(Kind::Free, parts.to_vec()).placed(from, leant(nth));
    piece.velocity = velocity;
    piece.spin = Vec3::new((nth * 1.9) % 7.0, (nth * 2.3) % 5.0, nth % 3.0) * (nth % 2.0) * 2.0;
    (piece.drag, piece.spin_drag) = (0.0, 0.0);
    piece
}

fn weightless() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

fn stopped_by_a_wall(parts: &[Part]) {
    for speed in [5.0, 20.0, 40.0, 70.0, 100.0, 150.0] {
        for i in 0..60_u8 {
            let nth = f32::from(i);
            let mut world = weightless();
            let wall = block(Vec3::new(0.02, 50.0, 50.0));
            world.add(fixed(wall, Vec3::X * 3.0));
            let way = Vec3::new(1.0, (nth * 0.37) % 1.4 - 0.7, (nth * 0.53) % 1.4 - 0.7);
            let from = Vec3::X * (nth * 0.71 % 1.8);
            let piece = thrown(parts, (from, nth), way.normalize() * speed);
            let before = piece.energy();
            let id = world.add(piece);
            for _ in 0..60 {
                run(&mut world, 1, &|_| f32::NAN);
                let piece = world.piece(id).unwrap();
                let deep = |part: &Part| piece.matrix().transform_point3(part.at).x;
                let deepest = parts.iter().map(deep).fold(f32::MIN, f32::max);
                assert!(deepest < 3.0, "throw {i} at {speed} m/s: {deepest}");
                let gain = piece.energy() / before;
                assert!(gain < 1.05, "throw {i} at {speed} m/s: {gain} times");
            }
        }
    }
}

fn gain_nothing_when_they_meet(parts: &[Part]) {
    for speed in [3.0, 10.0, 30.0, 60.0] {
        for i in 0..40_u8 {
            let nth = f32::from(i);
            let mut world = weightless();
            let ids = [-1.0, 1.0].map(|side| {
                let from = Vec3::new(side * 1.5, nth % 5.0 * 0.05 * side, nth % 3.0 * 0.06);
                world.add(thrown(parts, (from, nth + side), Vec3::X * (-side * speed)))
            });
            let energy = |world: &World| -> f32 {
                ids.iter()
                    .map(|id| world.piece(*id).unwrap().energy())
                    .sum()
            };
            let before = energy(&world);
            for _ in 0..60 {
                run(&mut world, 1, &|_| f32::NAN);
                let gain = energy(&world) / before;
                assert!(gain < 1.05, "meeting {i} at {speed} m/s: {gain} times");
            }
        }
    }
}

fn stays_in_a_room(parts: &[Part]) {
    for (bounce, most) in [(0.0, 150.0), (0.8, 70.0)] {
        for speed in [10.0_f32, 40.0, 70.0, 150.0] {
            for i in 0..12_u8 {
                let nth = f32::from(i);
                let mut world = World::default();
                for side in [Vec3::X, Vec3::Y, Vec3::Z].map(|way| [way, -way]).concat() {
                    let half = Vec3::splat(1.6) - side.abs() * 1.58;
                    world.add(fixed(block(half), side * 1.5));
                }
                let way = leant(nth * 1.7) * Vec3::X;
                let mut piece = thrown(parts, (Vec3::ZERO, nth), way * speed.min(most));
                piece.surface.bounce = bounce;
                let before = piece.energy() + piece.mass() * 9.81 * 3.0;
                let id = world.add(piece);
                for tick in 0..90 {
                    run(&mut world, 1, &|_| f32::NAN);
                    let piece = world.piece(id).unwrap();
                    let what = format!("throw {i} at {speed} m/s, bounce {bounce}, tick {tick}");
                    let far = |part: &Part| piece.matrix().transform_point3(part.at).abs();
                    let far = parts.iter().map(|part| far(part).max_element());
                    let far = far.fold(0.0, f32::max);
                    assert!(far < 1.5, "{what}: it is {far} out");
                    let gain = piece.energy() / before;
                    assert!(gain < 1.05, "{what}: {gain} times the energy");
                }
            }
        }
    }
}

macro_rules! each_piece {
    ($($name:ident)*) => {$(
        mod $name {
            #[test]
            fn is_stopped_by_a_thin_wall() {
                super::stopped_by_a_wall(&super::$name());
            }

            #[test]
            fn stays_in_a_room_and_gains_nothing_from_its_walls() {
                super::stays_in_a_room(&super::$name());
            }

            #[test]
            fn gains_nothing_from_another() {
                super::gain_nothing_when_they_meet(&super::$name());
            }
        }
    )*};
}

each_piece! {
    balls
    dumbbell
    hammer
    spool
    stick
    table
}

#[test]
fn a_table_that_would_miss_a_post_between_its_legs_is_not_slowed() {
    for speed in [2.0, 20.0, 60.0] {
        for i in 0..10_u8 {
            let mut world = weightless();
            world.add(fixed(block(Vec3::new(0.05, 0.3, 0.05)), Vec3::ZERO));
            let from = Vec3::X * (-2.0 - f32::from(i) * speed * TICK / 10.0);
            let mut piece = Piece::new(Kind::Free, table()).placed(from, Quat::IDENTITY);
            piece.velocity = Vec3::X * speed;
            (piece.drag, piece.spin_drag) = (0.0, 0.0);
            let id = world.add(piece);
            run(&mut world, 60, &|_| f32::NAN);
            let velocity = world.piece(id).unwrap().velocity;
            let off = velocity.distance(Vec3::X * speed);
            assert!(off < 0.001 * speed, "{speed} m/s from {from}: {velocity}");
        }
    }
}

#[test]
fn a_table_slides_over_tiles_as_over_one_slab() {
    let slides = |tiled: bool, speed: f32| {
        let mut world = World::default();
        if tiled {
            for i in 0..80_u8 {
                let middle = Vec3::new(f32::from(i) - 1.5, -0.5, 0.0);
                world.add(fixed(block(Vec3::new(0.5, 0.5, 2.0)), middle));
            }
        } else {
            let half = Vec3::new(40.0, 0.5, 2.0);
            world.add(fixed(block(half), Vec3::new(38.0, -0.5, 0.0)));
        }
        let mut piece = Piece::new(Kind::Free, table());
        piece = piece.placed(Vec3::Y * 0.03, Quat::IDENTITY);
        piece.velocity = Vec3::X * speed;
        let id = world.add(piece);
        run(&mut world, 60, &|_| f32::NAN);
        centre(&world, id)
    };
    for speed in [1.0, 3.0, 5.0, 10.0] {
        let [slab, tiles] = [false, true].map(|tiled| slides(tiled, speed));
        let off = slab.distance(tiles);
        assert!(
            off < 0.02 + 0.03 * slab.x,
            "{speed} m/s: {slab} on a slab, {tiles} on tiles"
        );
    }
}

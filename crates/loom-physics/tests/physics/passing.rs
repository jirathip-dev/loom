use crate::joints::centre;
use crate::{TICK, block, cube, fixed, free, run};
use loom_physics::{Piece, PieceId, Quat, Shape, Vec3, World};
use std::f32::consts::FRAC_PI_2;

const BALL: Shape = Shape::Ball { radius: 0.25 };
const CAPSULE: Shape = Shape::Capsule {
    half: 0.3,
    radius: 0.2,
};
const DRUM: Shape = Shape::Drum {
    half: 0.3,
    radius: 0.25,
};

fn weightless() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

fn thrown(shape: Shape, (at, turn): (Vec3, Quat), velocity: Vec3) -> Piece {
    let mut piece = free(shape, at).placed(at, turn);
    piece.velocity = velocity;
    (piece.drag, piece.spin_drag) = (0.0, 0.0);
    piece
}

fn shapes() -> [(Shape, Quat, f32); 9] {
    let across = Quat::from_rotation_x(FRAC_PI_2);
    let ahead = Quat::from_rotation_z(FRAC_PI_2);
    [
        (cube(0.25), Quat::IDENTITY, 0.25),
        (cube(0.25), Quat::from_rotation_y(0.5), 0.25),
        (BALL, Quat::IDENTITY, 0.25),
        (CAPSULE, across, 0.2),
        (CAPSULE, ahead, 0.2),
        (DRUM, Quat::IDENTITY, 0.3),
        (DRUM, across, 0.25),
        (DRUM, ahead, 0.25),
        (DRUM, Quat::from_rotation_y(0.7) * across, 0.25),
    ]
}

fn slab(world: &mut World) {
    let half = Vec3::new(40.0, 0.5, 2.0);
    world.add(fixed(block(half), Vec3::new(38.0, -0.5, 0.0)));
}

fn tiles(world: &mut World) {
    for i in 0..80_u8 {
        let at = Vec3::new(f32::from(i) - 1.5, -0.5, 0.0);
        world.add(fixed(block(Vec3::new(0.5, 0.5, 2.0)), at));
    }
}

fn slides(floor: fn(&mut World), piece: Piece) -> (Vec3, f32, f32) {
    let mut world = World::default();
    floor(&mut world);
    let id = world.add(piece);
    let (mut high, start) = (f32::MIN, centre(&world, id).y);
    for _ in 0..60 {
        world.step(TICK, &|_| f32::NAN);
        high = high.max(centre(&world, id).y - start);
    }
    (
        centre(&world, id),
        world.piece(id).unwrap().velocity.x,
        high,
    )
}

fn feels_like_a_slab(which: usize) {
    for (shape, turn, high) in [shapes()[which]] {
        for speed in [1.0, 3.0, 5.0, 10.0, 20.0, 40.0] {
            for start in [0.0, 0.13, 0.37, 0.71] {
                let at = Vec3::new(start, high, 0.0);
                let piece = || thrown(shape, (at, turn), Vec3::X * speed);
                let (whole, fast, _) = slides(slab, piece());
                let (parted, kept, up) = slides(tiles, piece());
                let what = format!("{shape:?} turned {turn} at {speed} m/s from {start}");
                let off = (whole.x - parted.x).abs();
                assert!(
                    off < 0.02 + 0.03 * (whole.x - start),
                    "{what}: {whole} on a slab, {parted} on tiles"
                );
                assert!((fast - kept).abs() < 0.05 * speed, "{what}: {fast} {kept}");
                assert!(up < 0.01, "{what}: it hopped {up}");
            }
        }
    }
}

#[test]
fn a_crate_at_rest_beside_a_seam_can_be_pushed_over_it() {
    for off in [-0.004, -0.001, 0.0, 0.0005, 0.002, 0.004] {
        let mut world = World::default();
        tiles(&mut world);
        let id = world.add(free(cube(0.25), Vec3::new(0.75 + off, 0.25, 0.0)));
        run(&mut world, 20, &|_| f32::NAN);
        for _ in 0..60 {
            let piece = world.piece(id).unwrap();
            let (push, at) = (Vec3::X * 8.0 * piece.mass(), piece.centre());
            world.press(id, push, at);
            run(&mut world, 1, &|_| f32::NAN);
        }
        let gone = centre(&world, id).x - 0.75 - off;
        assert!(gone > 0.9, "from {off} it went {gone}");
    }
}

fn passes(shape: Shape, wide: f32, speed: f32, clear: f32) {
    for i in 0..10_u8 {
        let start = -2.0 - f32::from(i) * speed * TICK / 10.0;
        let mut world = weightless();
        world.add(fixed(block(Vec3::new(0.25, 2.0, 0.25)), Vec3::ZERO));
        let at = Vec3::new(start, 0.0, 0.25 + wide + clear);
        let id = world.add(thrown(shape, (at, Quat::IDENTITY), Vec3::X * speed));
        run(&mut world, 60, &|_| f32::NAN);
        let velocity = world.piece(id).unwrap().velocity;
        assert!(
            velocity.distance(Vec3::X * speed) < 0.001 * speed,
            "{shape:?} at {speed} m/s, {clear} m clear, from {start}: {velocity}"
        );
    }
}

#[test]
fn what_would_miss_a_pillar_is_not_slowed_by_it() {
    let drum = Shape::Drum {
        half: 0.3,
        radius: 0.25,
    };
    for (speed, clear) in [
        (0.5, 0.002),
        (2.0, 0.01),
        (5.0, 0.03),
        (20.0, 0.1),
        (60.0, 0.3),
        (60.0, 0.01),
        (150.0, 0.1),
    ] {
        passes(cube(0.25), 0.25, speed, clear);
        passes(BALL, 0.25, speed, clear);
        passes(CAPSULE, 0.2, speed, clear);
        passes(drum, 0.25, speed, clear + 0.01);
    }
}

#[test]
fn two_that_cross_in_the_air_and_miss_do_not_touch() {
    for speed in [5.0, 30.0, 90.0] {
        let mut world = weightless();
        let from = |side: f32| Vec3::new(side * 2.0, 0.0, side * 0.27);
        let ids = [-1.0, 1.0].map(|side| {
            let piece = thrown(
                cube(0.25),
                (from(side), Quat::IDENTITY),
                Vec3::X * -side * speed,
            );
            (world.add(piece), side)
        });
        run(&mut world, 60, &|_| f32::NAN);
        for (id, side) in ids {
            let velocity = world.piece(id).unwrap().velocity;
            assert!(
                velocity.distance(Vec3::X * -side * speed) < 0.01,
                "{velocity}"
            );
        }
        assert_eq!(world.knocks(), []);
    }
}

fn walled(floor: Option<f32>) -> World {
    let mut world = World::default();
    if floor.is_some() {
        world.add(fixed(block(Vec3::new(20.0, 0.5, 20.0)), Vec3::Y * -0.5));
    }
    world.add(fixed(
        block(Vec3::new(0.02, 3.0, 20.0)),
        Vec3::new(3.0, 3.0, 0.0),
    ));
    world
}

fn stays(world: &mut World, id: PieceId, what: &str) {
    let ground = |_: loom_physics::Vec2| 0.0;
    for _ in 0..60 {
        world.step(TICK, &ground);
        let at = centre(world, id);
        assert!(at.x < 3.0 && at.y > 0.0, "{what}: {at}");
    }
}

fn glances_off(which: usize) {
    for (shape, turn, _) in [shapes()[which]] {
        for speed in [20.0, 60.0, 150.0] {
            for i in 0..12_u8 {
                let at = Vec3::new(2.6 - f32::from(i) * 0.21, 0.5, 0.0);
                for down in [0.3, 1.0, 2.0] {
                    let way = Vec3::new(1.0, -down, 0.2).normalize();
                    for floor in [None, Some(0.0)] {
                        let mut world = walled(floor);
                        let id = world.add(thrown(shape, (at, turn), way * speed));
                        let what =
                            format!("{shape:?} {turn} {speed} m/s from {at} {down} {floor:?}");
                        stays(&mut world, id, &what);
                    }
                }
            }
        }
    }
}

#[test]
fn a_fast_ball_is_heard_where_it_struck() {
    for first in [true, false] {
        let mut world = weightless();
        let mut wall = None;
        if first {
            wall = Some(world.add(fixed(block(Vec3::new(0.02, 2.0, 2.0)), Vec3::X * 3.0)));
        }
        let ball = thrown(BALL, (Vec3::X * 0.1, Quat::IDENTITY), Vec3::X * 150.0);
        world.add(ball);
        if wall.is_none() {
            world.add(fixed(block(Vec3::new(0.02, 2.0, 2.0)), Vec3::X * 3.0));
        }
        let mut heard = Vec::new();
        for _ in 0..4 {
            world.step(TICK, &|_| f32::NAN);
            heard.extend(world.knocks().iter().map(|knock| knock.at));
        }
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!(heard[0].distance(Vec3::X * 2.98) < 0.01, "{heard:?}");
    }
}

macro_rules! each_shape {
    ($($name:ident $which:literal)*) => {$(
        mod $name {
            #[test]
            fn feels_tiles_as_one_slab() {
                super::feels_like_a_slab($which);
            }

            #[test]
            fn glances_off_the_floor_and_not_through_the_wall_behind_it() {
                super::glances_off($which);
            }
        }
    )*};
}

each_shape! {
    crate_ahead 0
    crate_askew 1
    ball 2
    capsule_across 3
    capsule_ahead 4
    drum_standing 5
    drum_across 6
    drum_ahead 7
    drum_askew 8
}

#[test]
fn nothing_passes_the_corner_of_a_post() {
    for (shape, turn, _) in shapes() {
        for speed in [5.0, 20.0, 60.0] {
            for i in 0..24_u8 {
                let share = f32::from(i) / 24.0;
                let mut world = weightless();
                world.add(fixed(block(Vec3::new(0.2, 3.0, 0.2)), Vec3::ZERO));
                let way = Quat::from_rotation_y(0.3 + share) * Vec3::X;
                let from = way * (-1.5 - share * speed * TICK);
                let id = world.add(thrown(shape, (from, turn), way * speed));
                for _ in 0..60 {
                    run(&mut world, 1, &|_| f32::NAN);
                    let at = centre(&world, id) * Vec3::new(1.0, 0.0, 1.0);
                    let deep = at.abs().max_element();
                    assert!(
                        deep > 0.3,
                        "{shape:?} turned {turn} at {speed} m/s, {way}: at {at}"
                    );
                }
            }
        }
    }
}

use crate::joints::{FAR, centre, hinge};
use crate::{TICK, block, cube, fixed, flat, free, run, swings, weightless, with_piece};
use loom_physics::{Hold, Kind, Piece, PieceId, Quat, Rope, Vec3, World};
use std::f32::consts::PI;

fn energy(world: &World) -> f32 {
    let high = |piece: &Piece| -world.gravity.y * (piece.centre().y - FAR.y);
    let each = world
        .pieces()
        .map(|(_, piece)| piece.energy() + piece.mass() * high(piece));
    each.sum()
}

#[derive(Clone, Copy, Debug)]
enum Held {
    Tied,
    Hung,
}

fn post_and_load(held: Held, post: f32, half: f32, long: f32) -> (World, [PieceId; 2]) {
    let mut world = World::default();
    let ends = [post, post + long].map(|x| FAR + Vec3::X * x);
    let hook = world.add(fixed(cube(post), FAR));
    let load = world.add(free(cube(half), ends[1] + Vec3::X * half));
    match held {
        Held::Tied => drop(world.tie([hook, load], ends, long).unwrap()),
        Held::Hung => {
            let rope = Rope {
                length: long,
                ..Rope::default()
            };
            drop(rope.hang(&mut world, (hook, Some(load)), ends).unwrap());
        }
    }
    (world, [hook, load])
}

fn driven_home(post: f32, gravity: f32) {
    for half in [0.15, 0.25, 0.4] {
        for speed in [2.0, 5.0, 10.0, 20.0, 40.0] {
            let (mut world, [_, load]) = post_and_load(Held::Hung, post, half, 2.0);
            world.gravity = Vec3::NEG_Y * gravity;
            world.piece_mut(load).unwrap().velocity = Vec3::NEG_X * speed;
            let what = format!("post {post}, load {half} at {speed} m/s, gravity {gravity}");
            let most = energy(&world) * 1.01 + 1.0;
            for tick in 0..100 {
                run(&mut world, 1, &|_| f32::NAN);
                let now = energy(&world);
                assert!(now < most, "{what}: {now} J of {most} J at tick {tick}");
                let far = centre(&world, load).distance(FAR);
                assert!(far > 0.95 * (post + half), "{what}: it is {far} away");
                assert!(far < post + half + 2.2, "{what}: it is {far} away");
            }
        }
    }
}

#[test]
fn a_roped_load_driven_into_a_thin_post_gains_nothing() {
    driven_home(0.1, 9.81);
    driven_home(0.1, 0.0);
}

#[test]
fn a_roped_load_driven_into_a_post_gains_nothing() {
    driven_home(0.25, 9.81);
    driven_home(0.25, 0.0);
}

#[test]
fn a_roped_load_driven_into_a_thick_post_gains_nothing() {
    driven_home(0.5, 9.81);
    driven_home(0.5, 0.0);
}

#[test]
fn a_crate_tied_to_a_post_stops_at_it() {
    for held in [Held::Tied, Held::Hung] {
        for speed in [1.0, 5.0, 30.0] {
            let (mut world, [_, load]) = post_and_load(held, 0.5, 0.5, 2.0);
            world.gravity = Vec3::ZERO;
            world.piece_mut(load).unwrap().velocity = Vec3::NEG_X * speed;
            for _ in 0..240 {
                run(&mut world, 1, &flat);
                let far = centre(&world, load).x;
                assert!(far > 0.98, "{held:?} at {speed} m/s: {far}");
            }
        }
    }
}

#[test]
fn a_sled_in_tow_stays_behind_a_truck_that_stops() {
    for held in [Held::Tied, Held::Hung] {
        let mut world = World::default();
        world.ground.friction = 0.02;
        let body = block(Vec3::new(1.0, 0.4, 0.5));
        let truck = Piece::new(Kind::Moved, [body]).placed(Vec3::Y * 0.41, Quat::IDENTITY);
        let truck = world.add(truck);
        let sled = world.add(free(cube(0.25), Vec3::new(-2.75, 0.25, 0.0)));
        let ends = [Vec3::new(-1.0, 0.3, 0.0), Vec3::new(-2.5, 0.3, 0.0)];
        match held {
            Held::Tied => drop(world.tie([truck, sled], ends, 1.5).unwrap()),
            Held::Hung => {
                let rope = Rope {
                    length: 1.5,
                    ..Rope::default()
                };
                drop(rope.hang(&mut world, (truck, Some(sled)), ends).unwrap());
            }
        }
        for tick in 0..420_u16 {
            let gone = f32::from(tick.min(120)) * 5.0 * TICK;
            world.carry(truck, Vec3::new(gone, 0.41, 0.0), Quat::IDENTITY, TICK);
            run(&mut world, 1, &flat);
            let behind = centre(&world, truck).x - centre(&world, sled).x;
            assert!(behind > 1.2, "{held:?}, tick {tick}: {behind} m behind");
        }
    }
}

#[test]
fn a_link_lies_along_its_rope_and_is_as_long_as_its_share_of_it() {
    let (mut world, hook) = with_piece(weightless(), fixed(cube(0.1), Vec3::ZERO));
    let links = Rope::default().hang(&mut world, (hook, None), [Vec3::Y, Vec3::Y + Vec3::X * 2.0]);
    let mass = 900.0 * PI * 0.02 * 0.02 * (0.125 - 0.04 + 4.0 / 3.0 * 0.02);
    for link in links.unwrap() {
        let link = world.piece(link).unwrap();
        let (told, lies) = (link.mass(), link.place().1 * Vec3::Y);
        assert!(lies.distance(Vec3::X) < 1e-3, "it lies along {lies}");
        assert!((told - mass).abs() < 1e-5, "{told} kg of {mass}");
    }
}

#[test]
fn only_a_rope_lets_its_two_pieces_meet_unless_told() {
    let (mut world, one) = with_piece(World::default(), free(cube(0.2), Vec3::ZERO));
    let other = world.add(free(cube(0.2), Vec3::X));
    let ball = swings(1.0, 1.0, 0.0);
    let hinge = hinge(None, 0.0, 0.0);
    for (hold, touch) in [
        (Hold::Rope { length: 1.0 }, true),
        (ball, false),
        (hinge, false),
        (Hold::Weld, false),
    ] {
        let joint = world.join([one, other], Vec3::ZERO, Vec3::X, hold);
        assert_eq!(
            world.joint(joint.unwrap()).unwrap().touch,
            touch,
            "{hold:?}"
        );
    }
}

use crate::{TICK, cube, fixed, flat, free, run};
use loom_physics::{Hold, Kind, Piece, PieceId, Quat, Shape, Surface, Vec3, World};

const MOST: f32 = f32::MAX;

fn loads(world: &World) -> World {
    let saved = serde_json::to_string(world).unwrap();
    serde_json::from_str(&saved).unwrap_or_else(|error| panic!("{error}"))
}

fn stack(half: f32) -> (World, [PieceId; 2]) {
    let mut world = World::default();
    let ids = [half, half * 3.0].map(|y| world.add(free(cube(half), Vec3::Y * y)));
    run(&mut world, 20, &flat);
    (world, ids)
}

fn goes_on(mut world: World, ids: &[PieceId], what: &str) {
    for (id, i) in ids.iter().zip(0_u8..) {
        let to = Vec3::new(f32::from(i) * 10.0, 30.0, 0.0);
        world.put(*id, to, Quat::IDENTITY);
        world.piece_mut(*id).unwrap().velocity = Vec3::X * 2.0;
        world.piece_mut(*id).unwrap().spin = Vec3::ZERO;
    }
    run(&mut world, 60, &flat);
    for (id, i) in ids.iter().zip(0_u8..) {
        let gone = world.piece(*id).unwrap().centre().x - f32::from(i) * 10.0;
        assert!((gone - 2.0).abs() < 0.1, "{what}: piece {i} went {gone} m");
    }
    loads(&world);
}

#[test]
fn a_force_past_all_measure_does_no_lasting_harm() {
    let away = Vec3::new(1e30, 1.0, -1e30);
    for half in [0.02, 0.25] {
        for force in [Vec3::Y * 1e38, Vec3::NEG_Y * MOST, Vec3::splat(MOST)] {
            for at in [Vec3::ZERO, away] {
                let (mut world, ids) = stack(half);
                for id in ids {
                    world.press(id, force, at);
                    world.press(id, force, at);
                }
                run(&mut world, 1, &flat);
                run(&mut loads(&world), 1, &flat);
                goes_on(world, &ids, &format!("pressed {force} on {half}"));

                let (mut world, ids) = stack(half);
                world.push(ids[0], force, at);
                run(&mut world, 1, &flat);
                goes_on(world, &ids, &format!("pushed {force} on {half}"));
            }
        }
    }
}

#[test]
fn a_huge_push_goes_the_way_it_was_given() {
    let mut world = World::default();
    let id = world.add(free(cube(0.02), Vec3::Y * 100.0));
    let at = world.piece(id).unwrap().centre();
    world.press(id, Vec3::X * MOST, at);
    world.press(id, Vec3::X * MOST, at);
    run(&mut world, 1, &flat);
    assert!(world.piece(id).unwrap().velocity.x > 190.0);
    world.piece_mut(id).unwrap().velocity = Vec3::ZERO;
    world.push(id, Vec3::Z * MOST, at);
    assert!(world.piece(id).unwrap().velocity.z > 190.0);
}

#[test]
fn joints_asked_for_what_no_number_holds_do_no_lasting_harm() {
    let hinge = Hold::Hinge {
        limits: None,
        speed: MOST,
        torque: MOST,
    };
    let ball = Hold::Ball {
        swing: MOST,
        twist: MOST,
        stiffness: MOST,
    };
    for hold in [hinge, ball, Hold::Weld, Hold::Rope { length: MOST }] {
        for at in [Vec3::ZERO, Vec3::splat(-MOST)] {
            let (mut world, ids) = stack(0.25);
            let joint = world.join(ids, at, Vec3::Y, hold).unwrap();
            run(&mut world, 3, &flat);
            loads(&world);
            world.unjoin(joint);
            goes_on(world, &ids, &format!("{hold:?} at {at}"));
        }
    }
}

#[test]
fn ground_that_feels_like_nothing_real_feels_like_the_nearest_that_is() {
    let bad = [-1.0, f32::NAN, f32::INFINITY, MOST];
    for of in bad {
        for ground in [
            Surface {
                friction: of,
                ..Surface::default()
            },
            Surface {
                rolling: of,
                ..Surface::default()
            },
        ] {
            let mut world = World::default();
            world.ground = ground;
            world.add(free(cube(0.25), Vec3::Y * 0.25));
            world.add(free(Shape::Ball { radius: 0.2 }, Vec3::new(2.0, 0.2, 0.0)));
            run(&mut world, 60, &flat);
            world.ground = Surface::default();
            let mut world = loads(&world);
            run(&mut world, 60, &flat);
            for (_, piece) in world.pieces() {
                assert!(piece.asleep(), "{ground:?}: {}", piece.centre());
            }
        }
    }
}

#[test]
fn ground_gives_back_no_more_than_all_the_speed() {
    let mut world = World::default();
    world.ground.bounce = 1.5;
    let ball = world.add(free(Shape::Ball { radius: 0.2 }, Vec3::Y * 1.2));
    for _ in 0..300 {
        world.step(TICK, &flat);
        let at = world.piece(ball).unwrap().centre();
        assert!(at.y < 1.25, "{at}");
    }
}

#[test]
fn a_world_with_bad_gravity_loads_again() {
    let mut world = World::default();
    let id = world.add(free(cube(0.25), Vec3::Y * 5.0));
    world.gravity = Vec3::NAN;
    world.step(0.0, &flat);
    let mut world = loads(&world);
    world.gravity = Vec3::NEG_Y * MOST;
    run(&mut world, 120, &flat);
    world.gravity = Vec3::NEG_Y * 9.81;
    goes_on(loads(&world), &[id], "pulled down hard");
}

#[test]
fn a_piece_put_or_carried_past_the_end_of_the_world_can_come_back() {
    let mut world = World::default();
    let crate_ = world.add(free(cube(0.25), Vec3::Y * 5.0));
    let hand = Piece::new(Kind::Moved, [cube(0.25)]);
    let hand = world.add(hand.placed(Vec3::Y * 9.0, Quat::IDENTITY));
    world.add(fixed(cube(1.0), Vec3::X * 20.0));
    world.put(crate_, Vec3::splat(MOST), Quat::IDENTITY);
    world.carry(hand, Vec3::splat(-MOST), Quat::IDENTITY, TICK);
    run(&mut world, 3, &flat);
    let mut world = loads(&world);
    world.piece_mut(hand).unwrap().velocity = Vec3::ZERO;
    goes_on(world, &[crate_], "put far away");
}

struct Dice(u32);

impl Dice {
    fn below(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        usize::try_from(self.0 >> 8).unwrap() % sides
    }

    fn number(&mut self) -> f32 {
        let of = [0.0, 1e-38, 0.3, 1.0, 1.7, 1e4, 1e10, 1e20, 1e30, MOST];
        let sign = [1.0, -1.0][self.below(2)];
        sign * of[self.below(of.len())]
    }

    fn vector(&mut self) -> Vec3 {
        Vec3::new(self.number(), self.number(), self.number())
    }
}

fn meddle(world: &mut World, ids: &[PieceId], dice: &mut Dice) {
    let [one, other] = [0, 1].map(|_| ids[dice.below(ids.len())]);
    let (a, b) = (dice.vector(), dice.vector());
    let feel = Surface {
        friction: a.x,
        bounce: a.y,
        rolling: a.z,
    };
    let hinge = Hold::Hinge {
        limits: Some([b.x, b.y]),
        speed: a.x,
        torque: a.y,
    };
    match dice.below(10) {
        0 => world.push(one, a, b),
        1 => world.press(one, a, b),
        2 => world.put(one, a, Quat::from_xyzw(b.x, b.y, b.z, 1.0)),
        3 => world.carry(ids[0], a, Quat::IDENTITY, b.x),
        4 => world.piece_mut(one).unwrap().velocity = a,
        5 => world.piece_mut(one).unwrap().spin = a,
        6 => (world.gravity, world.ground) = (b, feel),
        7 => world.piece_mut(one).unwrap().surface = feel,
        8 => drop(world.join([one, other], b, a, hinge)),
        _ => drop(world.tie([one, other], [a, b], b.x)),
    }
}

#[test]
fn whatever_finite_numbers_a_game_gives_the_world_loads_again() {
    for seed in 0..200 {
        let mut dice = Dice(seed * 7919);
        let mut world = World::default();
        let shapes = [cube(0.2), Shape::Ball { radius: 0.2 }, cube(0.1)];
        let hand = Piece::new(Kind::Moved, [cube(0.1)]).placed(Vec3::X * 0.3, Quat::IDENTITY);
        let mut ids = vec![world.add(hand)];
        for (shape, y) in shapes.into_iter().zip([0.2, 0.6, 1.0]) {
            ids.push(world.add(free(shape, Vec3::Y * y)));
        }
        for _ in 0..20 {
            meddle(&mut world, &ids, &mut dice);
            let dt = [TICK, dice.number().abs()][dice.below(2)];
            world.step(dt, &flat);
            loads(&world);
        }
    }
}

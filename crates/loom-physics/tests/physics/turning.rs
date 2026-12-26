use crate::{TICK, cube, fixed, flat, free, run};
use loom_physics::{Kind, Part, Piece, Quat, Shape, Vec3, World};

const LONG: [(f32, f32); 6] = [
    (0.5, 0.02),
    (3.0, 0.02),
    (5.0, 0.02),
    (5.0, 0.005),
    (100.0, 0.005),
    (1000.0, 0.005),
];

fn sticks(half: f32, radius: f32) -> [Shape; 3] {
    [
        Shape::Drum { half, radius },
        Shape::Capsule { half, radius },
        Shape::Block {
            half: Vec3::new(radius, half, radius),
        },
    ]
}

fn turns() -> impl Iterator<Item = Quat> {
    let ways = [Vec3::X, Vec3::Z, Vec3::new(1.0, 2.0, -3.0).normalize()];
    let angles = [0.0, 0.3, 0.785, 1.2, 2.9];
    ways.into_iter()
        .flat_map(move |way| angles.map(|angle| Quat::from_axis_angle(way, angle)))
}

fn turning(mut piece: Piece, spin: Vec3) -> f32 {
    piece.spin = spin;
    piece.energy()
}

#[test]
fn a_part_turned_in_its_piece_is_as_hard_to_turn_as_a_piece_turned_whole() {
    for (half, radius) in LONG {
        for shape in sticks(half, radius) {
            let upright = Piece::new(Kind::Free, [shape]);
            for turn in turns() {
                let part = Part {
                    turn,
                    ..shape.into()
                };
                let inside = Piece::new(Kind::Free, [part]);
                for way in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let exact = turning(upright.clone(), way * 0.7);
                    let found = turning(inside.clone(), turn * way * 0.7);
                    let lost = 0.7 * 0.7 * half * half * inside.mass() * 1e-12;
                    assert!(
                        (found - exact).abs() < 0.001 * exact + lost,
                        "{shape:?} turned {turn} about {way}: {found} is not {exact}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_exact_weight_of_a_thin_drum_is_found_however_it_lies() {
    let (half, radius) = (3.0_f32, 0.02_f32);
    for turn in turns() {
        let part = Part {
            turn,
            ..Shape::Drum { half, radius }.into()
        };
        let piece = Piece::new(Kind::Free, [part]);
        let along = 0.5 * piece.mass() * radius * radius;
        let across = piece.mass() * (radius * radius / 4.0 + half * half / 3.0);
        for (way, inertia) in [(Vec3::X, across), (Vec3::Y, along), (Vec3::Z, across)] {
            let found = 2.0 * turning(piece.clone(), turn * way);
            assert!((found / inertia - 1.0).abs() < 0.001, "{turn} {way}");
        }
    }
}

#[test]
fn no_piece_of_parts_is_turned_for_nothing() {
    let ball = |at: Vec3| Part {
        at,
        ..Shape::Ball { radius: 0.005 }.into()
    };
    for far in [0.1, 10.0, 1e3, 1e6] {
        for turn in turns() {
            let end = turn * Vec3::Y * far;
            let piece = Piece::new(Kind::Free, [ball(end), ball(-end)]);
            for way in [turn * Vec3::Y, Vec3::X, Vec3::Y, Vec3::Z] {
                let energy = turning(piece.clone(), way);
                assert!(energy > 0.0 && energy.is_finite(), "{far} {turn}: {energy}");
            }
        }
    }
}

#[test]
fn a_dumbbell_of_two_parts_weighs_what_it_should() {
    let ball = |at: Vec3| Part {
        at,
        ..Shape::Ball { radius: 0.1 }.into()
    };
    for turn in turns() {
        let ends = [1.0, -1.0].map(|end| ball(Vec3::splat(4.0) + turn * Vec3::Y * end));
        let piece = Piece::new(Kind::Free, ends);
        let own = 0.4 * 0.1 * 0.1 * piece.mass();
        for (way, inertia) in [
            (Vec3::Y, own),
            (Vec3::X, own + piece.mass()),
            (Vec3::Z, own + piece.mass()),
        ] {
            let found = 2.0 * turning(piece.clone(), turn * way);
            assert!((found / inertia - 1.0).abs() < 0.001, "{turn} {way}");
        }
    }
}

#[test]
fn a_carried_piece_turns_as_far_as_it_was_asked_to() {
    let from = Quat::from_rotation_y(0.4);
    let part = Part {
        at: Vec3::X * 0.5,
        ..cube(0.1).into()
    };
    for substeps in [1, 2, 4, 16] {
        for dt in [1e-5, 0.001, TICK, 0.05, 0.1] {
            for by in turns().chain([45.0_f32, 90.0, 170.0, 180.0].map(|degrees| {
                Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), degrees.to_radians())
            })) {
                let mut world = World::default();
                world.substeps = substeps;
                let hand = Piece::new(Kind::Moved, [part]).placed(Vec3::Y * 5.0, from);
                let hand = world.add(hand);
                let (at, turn) = (Vec3::new(0.3, 5.0, 0.0), by * from);
                world.carry(hand, at, turn, dt);
                world.step(dt, &flat);
                let place = world.piece(hand).unwrap().place();
                let off = place.1.angle_between(turn);
                assert!(off < 0.002, "{by} in {dt} s, {substeps}: {off} rad off");
                assert!(place.0.distance(at) < 0.001, "{by}: {}", place.0);
            }
        }
    }
}

fn tumbles(shape: Shape, i: u8, over_a_block: bool, substeps: u8) -> f32 {
    let nth = f32::from(i);
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world.substeps = substeps;
    let turn = Quat::from_rotation_z(nth * 0.37) * Quat::from_rotation_x(nth * 0.9);
    let mut stick = free(shape, Vec3::ZERO).placed(Vec3::Y * (1.33 + nth * 0.013), turn);
    stick.velocity = Vec3::new(3.0, -5.0 - (nth % 7.0) * 5.0, 0.0);
    let round = (nth % 5.0) - 2.0;
    stick.spin = Vec3::new((nth * 1.3) % 5.0, nth % 3.0, 7.0 * round) * 4.0;
    let before = stick.energy();
    let stick = world.add(stick);
    if over_a_block {
        world.add(fixed(cube(0.2), Vec3::Y * 0.1));
    }
    let after = (0..60).map(|_| {
        run(&mut world, 1, &flat);
        world.piece(stick).unwrap().energy()
    });
    after.fold(0.0, f32::max) / before
}

#[test]
fn a_thin_stick_that_tumbles_gains_nothing_from_what_it_strikes() {
    for shape in [sticks(0.3, 0.02), sticks(1.0, 0.03)].concat() {
        for substeps in [1, 4] {
            for over_a_block in [false, true] {
                for i in 0..60 {
                    let gain = tumbles(shape, i, over_a_block, substeps);
                    assert!(
                        gain < 1.15,
                        "{shape:?}, throw {i}, {substeps} substeps, block {over_a_block}: {gain} times"
                    );
                }
            }
        }
    }
}

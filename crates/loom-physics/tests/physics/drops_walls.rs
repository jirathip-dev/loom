use crate::drops::{dropped, hover, only, pass_over, still};
use crate::{block, fixed};
use loom_physics::{Drops, Kind, Piece, PieceId, Quat, Shape, Vec2, Vec3, World};

const FLOOR: f32 = 1.0;

fn runs(from: Vec3, radius: f32, velocity: Vec3, rough: bool) -> Drops {
    let mut drops = dropped(from, radius, velocity);
    drops.liquid.cling = 0.0;
    drops.liquid.tension = 1.0;
    drops.rough = rough;
    drops
}

fn floored(world: &mut World) -> PieceId {
    world.add(fixed(block(Vec3::new(9.0, 0.5, 9.0)), Vec3::Y * 0.5))
}

#[test]
fn a_drop_that_runs_passes_no_wall_however_thin_it_is_and_however_fast_it_runs() {
    for (i, thick) in [0.01_f32, 0.011, 0.03, 0.3].into_iter().enumerate() {
        for speed in [2.0, 40.0, 100.0, 190.0] {
            for (radius, rough) in [
                (0.0004, false),
                (0.003, false),
                (0.0004, true),
                (0.003, true),
            ] {
                for (aslant, on_ground) in [(0.0, false), (1.0, false), (0.3, true)] {
                    let mut world = World::default();
                    let turn = Quat::from_rotation_y(f32::from(u8::try_from(i).unwrap()) * 0.6);
                    let half = Vec3::new(thick * 0.5, 9.0, 9.0);
                    let middle = Vec3::X * (0.02 + half.x);
                    let wall = Piece::new(Kind::Fixed, [block(half)]);
                    if !on_ground {
                        floored(&mut world);
                        world.add(wall.placed(turn * middle, turn));
                    }
                    let cliff = |at: Vec2| {
                        let own = turn.inverse() * Vec3::new(at.x, 0.0, at.y);
                        let high = FLOOR + if own.x > 0.02 { 1.0 } else { 0.0 };
                        if on_ground { high } else { f32::NAN }
                    };
                    let way = Vec3::new(speed, -1.0, speed * aslant);
                    let from = Vec3::new(-0.05, FLOOR + radius * 1.01, 0.0);
                    let mut drops = runs(turn * from, radius, turn * way, rough);
                    for tick in 0..60 {
                        pass_over(&mut drops, &world, 1, &cliff);
                        for bead in drops.beads() {
                            let at = turn.inverse() * bead.at;
                            let what = format!("{thick} {speed} {radius} {rough} {aslant} {tick}");
                            assert!(
                                at.x < if on_ground { 0.021 } else { 0.0201 },
                                "{what}: {at}"
                            );
                            assert!(at.y > FLOOR - 1e-4, "{what}: {at}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_drop_that_runs_passes_no_shape_that_stands_in_its_way() {
    let lying = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (shape, turn) in [
        (Shape::Ball { radius: 0.02 }, Quat::IDENTITY),
        (
            Shape::Drum {
                half: 0.5,
                radius: 0.01,
            },
            Quat::IDENTITY,
        ),
        (
            Shape::Capsule {
                half: 0.5,
                radius: 0.015,
            },
            lying,
        ),
        (
            block(Vec3::new(0.005, 0.5, 0.5)),
            Quat::from_rotation_z(0.6),
        ),
        (
            block(Vec3::new(0.005, 0.5, 0.5)),
            Quat::from_rotation_z(-0.6),
        ),
    ] {
        for rough in [false, true] {
            let mut world = World::default();
            floored(&mut world);
            let own = world.add(Piece::new(Kind::Fixed, [shape]).placed(Vec3::Y * 1.015, turn));
            let from = Vec3::new(-0.3, FLOOR + 0.0031, 0.0);
            let mut drops = runs(from, 0.003, Vec3::new(30.0, -0.5, 0.0), rough);
            let mut met = false;
            for _ in 0..30 {
                hover(&mut drops, &world, 1);
                for bead in drops.beads() {
                    let there = bead.at.x > 0.1 && bead.normal.is_some();
                    assert!(!there || met, "{shape:?} {rough}: {bead:?}");
                    met |= bead.on == Some(loom_physics::Thing::Piece(own)) || bead.at.x > -0.1;
                }
            }
            assert!(met, "{shape:?} {rough}");
        }
    }
}

#[test]
fn a_drop_that_runs_along_a_wall_goes_on_and_one_that_runs_at_it_stops() {
    for on_ground in [false, true] {
        let mut world = World::default();
        if !on_ground {
            floored(&mut world);
        }
        world.add(fixed(block(Vec3::new(0.005, 2.0, 5.0)), Vec3::X * 0.025));
        let ground = |_: Vec2| if on_ground { FLOOR } else { f32::NAN };
        for (along, goes) in [(2.0, true), (0.0, false)] {
            let from = Vec3::new(-0.01, FLOOR + 0.0031, 0.0);
            let mut drops = runs(from, 0.003, Vec3::new(3.0, -0.2, along), false);
            pass_over(&mut drops, &world, 30, &ground);
            let bead = only(&drops);
            assert!((bead.at.x - 0.02).abs() < 1e-3, "{on_ground}: {bead:?}");
            assert_eq!(bead.at.z > 0.02, goes, "{on_ground}: {bead:?}");
            assert!((bead.at.y - FLOOR).abs() < 1e-4, "{on_ground}: {bead:?}");
        }
    }
}

#[test]
fn a_drop_that_lets_go_does_not_come_out_behind_a_thin_board() {
    for gap in [0.0005_f32, 0.004, 0.012] {
        let mut world = World::default();
        world.add(fixed(block(Vec3::new(0.2, 0.01, 0.2)), Vec3::Y));
        let mut drops = runs(Vec3::Y * 0.958, 0.03, Vec3::Y * 0.4, false);
        drops.liquid.tension = 500.0;
        hover(&mut drops, &world, 20);
        assert!(only(&drops).normal.is_some());
        let under = 0.99 - gap;
        world.add(fixed(
            block(Vec3::new(0.2, 0.005, 0.2)),
            Vec3::Y * (under - 0.005),
        ));
        drops.liquid.tension = 0.01;
        hover(&mut drops, &world, 30);
        for bead in drops.beads() {
            assert!(bead.at.y > under - 1e-4, "{gap}: {bead:?}");
        }
    }
}

#[test]
fn the_ground_holds_a_drop_up_to_its_very_end() {
    let world = World::default();
    let hole = |at: Vec2| if at.x > 0.0 { f32::NAN } else { 0.0 };
    let corner = |at: Vec2| {
        if at.max_element() > 0.0 {
            f32::INFINITY
        } else {
            0.0
        }
    };
    let island = |at: Vec2| if at.length() > 0.02 { f32::NAN } else { 0.0 };
    let leaning = |at: Vec2| if at.x > 0.0 { f32::NAN } else { at.y * 0.05 };
    let grounds: [&dyn Fn(Vec2) -> f32; 4] = [&hole, &corner, &island, &leaning];
    for (i, ground) in grounds.into_iter().enumerate() {
        for x in [-0.06, -0.049, -0.04, -0.01, -0.0005] {
            if i == 2 && x < -0.02 {
                continue;
            }
            for (radius, velocity) in [(0.0008, 0.0), (0.0008, -0.5), (0.00002, 0.0)] {
                let at = Vec3::new(x, 0.03, x * 0.3);
                let mut drops = dropped(at, radius, Vec3::Y * velocity);
                let landings = pass_over(&mut drops, &world, 60, ground);
                let what = format!("{i} {x} {radius}");
                assert_eq!(landings.len(), 1, "{what}");
                let bead = only(&drops);
                let high = ground(Vec2::new(bead.at.x, bead.at.z));
                assert!((bead.at.y - high).abs() < 1e-6, "{what}: {bead:?}");
                assert!(bead.normal.is_some_and(|out| out.y > 0.99), "{what}");
            }
        }
    }
    let falls = |at: Vec2| if at.x > 0.0 { f32::NAN } else { -at.x };
    let mut drops = runs(Vec3::new(-0.1, 0.11, 0.0), 0.002, Vec3::ZERO, false);
    pass_over(&mut drops, &world, 120, &falls);
    let bead = only(&drops);
    assert!(bead.normal.is_none() && bead.at.y < -0.5, "{bead:?}");
    for (x, lands) in [(0.0005, 1), (0.0009, 0)] {
        let mut beside = dropped(Vec3::new(x, 0.03, 0.0), 0.0008, Vec3::ZERO);
        let landings = pass_over(&mut beside, &world, 60, &hole);
        assert_eq!(
            landings.len(),
            lands,
            "its ball meets the end: {landings:?}"
        );
    }
}

#[test]
fn no_drop_gets_out_of_a_closed_box_however_it_flies_bursts_and_runs() {
    for (i, turn) in [0.0_f32, 0.8, 2.5].into_iter().enumerate() {
        let turn = Quat::from_rotation_z(turn) * Quat::from_rotation_x(turn * 0.7);
        for rough in [false, true] {
            let mut world = World::default();
            for out in [Vec3::X, Vec3::Y, Vec3::Z]
                .into_iter()
                .flat_map(|way| [way, -way])
            {
                let half = Vec3::splat(0.06) - out.abs() * 0.055;
                let board = Piece::new(Kind::Fixed, [block(half)]);
                world.add(board.placed(turn * out * 0.055, turn));
            }
            let mut drops = still();
            drops.rough = rough;
            drops.most = 250;
            for n in 0..100_u16 {
                let round = f32::from(n) * 2.4;
                let up = f32::from(n % 9) * 0.25 - 1.0;
                let way = Vec3::new(round.cos(), up, round.sin()).normalize();
                let speed = [1.0, 12.0, 60.0, 200.0][usize::from(n % 4)];
                let radius = [0.0004, 0.0015, 0.003][usize::from(n % 3)];
                drops.add(
                    turn * way * 0.03,
                    radius,
                    turn * way.any_orthonormal_vector() * speed,
                );
                hover(&mut drops, &world, 1);
                for bead in drops.beads() {
                    let at = (turn.inverse() * bead.at).abs().max_element();
                    assert!(at < 0.0502, "{i} {rough} {n}: {at} {bead:?}");
                }
            }
            assert!(drops.beads().count() > 20);
        }
    }
}

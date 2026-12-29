use crate::cloth::{coarse, lowest, sheet, strain};
use crate::cloth_rests::{all_over, deepest};
use crate::{TICK, block, flat, run};
use loom_physics::{Cloth, Kind, Part, Piece, Quat, Shape, Slice, Soft, SoftId, Vec3, World};

fn fixed_at(world: &mut World, shape: Shape, at: Vec3, turn: Quat) -> loom_physics::PieceId {
    world.add(Piece::new(Kind::Fixed, [shape]).placed(at, turn))
}

fn drop_on(world: &mut World, up: f32, rough: bool) -> SoftId {
    let mut soft = sheet(0.8, 0.8, coarse());
    soft.rough = rough;
    world.add_soft(soft.placed(Vec3::new(-0.43, up, -0.36), Quat::from_rotation_y(0.2)))
}

fn highest(soft: &Soft) -> f32 {
    soft.places().iter().map(|at| at.y).fold(f32::MIN, f32::max)
}

#[test]
fn a_thin_post_or_rod_holds_it_up_wherever_it_stands_under_it() {
    let lying = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let rods = [
        (
            Shape::Capsule {
                half: 0.2,
                radius: 0.01,
            },
            Vec3::Y * 0.21,
            Quat::IDENTITY,
        ),
        (
            Shape::Drum {
                half: 0.2,
                radius: 0.02,
            },
            Vec3::Y * 0.2,
            Quat::IDENTITY,
        ),
        (
            block(Vec3::new(0.01, 0.2, 0.01)),
            Vec3::Y * 0.2,
            Quat::IDENTITY,
        ),
        (
            Shape::Capsule {
                half: 0.6,
                radius: 0.005,
            },
            Vec3::Y * 0.4,
            lying,
        ),
        (
            block(Vec3::new(0.6, 0.2, 0.005)),
            Vec3::Y * 0.2,
            Quat::IDENTITY,
        ),
    ];
    for (shape, at, turn) in rods {
        for aside in [
            Vec3::ZERO,
            Vec3::new(0.03, 0.0, 0.05),
            Vec3::new(-0.05, 0.0, 0.021),
        ] {
            for rough in [false, true] {
                let mut world = World::default();
                fixed_at(&mut world, shape, at + aside, turn);
                let id = drop_on(&mut world, 0.6, rough);
                run(&mut world, 60, &flat);
                let up = highest(world.soft(id).unwrap());
                assert!(up > 0.38, "{shape:?} {aside} {rough}: it lies at {up}");
            }
        }
    }
}

#[test]
fn a_bendy_thing_holds_it_up_be_it_thin_or_broad() {
    for (wide, thick) in [(0.02, 0.02), (0.1, 0.01), (0.3, 0.005)] {
        let ends = [-0.6, 0.0, 0.6].map(|x| Slice {
            at: Vec3::X * x,
            wide,
            thick,
        });
        let mut bar = Soft::bendy(ends, Vec3::Z, 500.0, 6);
        bar.firmness = 1e10;
        for end in ends {
            bar.hold(end.at);
        }
        for bar_first in [true, false] {
            let mut world = World::default();
            let put = |world: &mut World| {
                world.add_soft(bar.clone().placed(Vec3::Y * 0.4, Quat::IDENTITY))
            };
            if bar_first {
                put(&mut world);
            }
            let id = drop_on(&mut world, 0.6, false);
            if !bar_first {
                put(&mut world);
            }
            run(&mut world, 90, &flat);
            let soft = world.soft(id).unwrap();
            assert!(
                highest(soft) > 0.38,
                "{wide} by {thick}: at {}",
                highest(soft)
            );
            assert!(lowest(soft) < 0.2, "{wide} by {thick}: it hangs down");
            let [_, most] = strain(soft, &sheet(0.8, 0.8, coarse()));
            assert!(most < 0.1, "{wide} by {thick}: stretched by {most}");
        }
    }
}

#[test]
fn thrown_and_turning_none_of_it_goes_through_a_wall() {
    let three = [Vec3::ZERO, Vec3::X * 0.6, Vec3::new(0.1, 0.0, 0.4)];
    let forms = [sheet(0.6, 0.3, coarse()), Soft::cloth([three], coarse())];
    for form in forms {
        for (speed, spin) in [(2.0, 30.0), (20.0, 30.0), (60.0, 10.0)] {
            for rough in [false, true] {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                fixed_at(
                    &mut world,
                    block(Vec3::new(5.0, 5.0, 0.02)),
                    Vec3::ZERO,
                    Quat::IDENTITY,
                );
                let mut soft = form
                    .clone()
                    .placed(Vec3::Z * 0.8, Quat::from_rotation_x(0.8));
                soft.rough = rough;
                soft.throw(Vec3::NEG_Z * speed, Vec3::new(spin, spin * 0.5, 0.0));
                let id = world.add_soft(soft);
                for _ in 0..50 {
                    world.step(TICK, &|_| f32::NEG_INFINITY);
                    let all = all_over(world.soft(id).unwrap()).into_iter();
                    let least = all.map(|at| at.z).fold(f32::MAX, f32::min);
                    assert!(
                        least > 0.0,
                        "at {speed} m/s, rough {rough}, it got to {least}"
                    );
                }
            }
        }
    }
}

fn curtain(world: &mut World) -> SoftId {
    let mut soft = sheet(1.0, 1.0, coarse());
    for at in 0..11_u8 {
        soft.hold(Vec3::X * (f32::from(at) * 0.1));
    }
    let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    world.add_soft(soft.placed(Vec3::new(-0.5, 1.5, 0.0), turn))
}

#[test]
fn what_is_carried_into_it_takes_it_along() {
    let shapes = [
        Shape::Ball { radius: 0.12 },
        Shape::Capsule {
            half: 0.2,
            radius: 0.02,
        },
        block(Vec3::new(0.02, 0.2, 0.1)),
    ];
    for shape in shapes {
        for speed in [0.3, 3.0, 10.0] {
            for turns in [0.0, 6.0] {
                let mut world = World::default();
                let id = curtain(&mut world);
                run(&mut world, 60, &flat);
                let from = Vec3::new(0.03, 0.95, -0.4);
                let piece =
                    world.add(Piece::new(Kind::Moved, [shape]).placed(from, Quat::IDENTITY));
                let mut gone = 0.0_f32;
                for tick in 0..120_u8 {
                    gone = (gone + speed * TICK).min(0.6);
                    let turn = Quat::from_rotation_y(turns * f32::from(tick.min(60)) * TICK);
                    world.carry(piece, from + Vec3::Z * gone, turn, TICK);
                    run(&mut world, 1, &flat);
                    let own = world.piece(piece).unwrap();
                    let deep = deepest(&world, id, own, shape);
                    assert!(
                        deep > -0.012,
                        "{shape:?} at {speed} turning {turns}: {deep} in at {tick}"
                    );
                }
                let z = |world: &World| {
                    let each = world.soft(id).unwrap().places().iter().map(|at| at.z);
                    each.fold(f32::MIN, f32::max)
                };
                assert!(
                    z(&world) > 0.2,
                    "{shape:?} at {speed} turning {turns} went by it: {}",
                    z(&world)
                );
            }
        }
    }
}

#[test]
fn a_led_stuffed_thing_walks_into_it_and_wears_it() {
    let filling = Part {
        density: 60.0,
        ..Part::from(Shape::Ball { radius: 0.15 })
    };
    for speed in [0.5, 3.0] {
        let mut world = World::default();
        let id = curtain(&mut world);
        let ball = world.add_soft(Soft::stuffed([filling], 0.1));
        let mut gone = 0.0_f32;
        for _ in 0..100 {
            gone = (gone + speed * TICK).min(0.6);
            world.lead(ball, &|at| at + Vec3::new(0.0, 0.9, gone - 0.4), 0.02);
            run(&mut world, 1, &flat);
            let middle = Vec3::new(0.0, 0.9, gone - 0.4);
            let least = all_over(world.soft(id).unwrap())
                .into_iter()
                .map(|at| at.distance(middle));
            let least = least.fold(f32::MAX, f32::min);
            assert!(least > 0.13, "at {speed} m/s it is {least} from the middle");
        }
        let far = world.soft(id).unwrap().places().iter().map(|at| at.z);
        assert!(far.fold(f32::MIN, f32::max) > 0.3);
    }
}

#[test]
fn led_past_what_does_not_give_way_it_goes_round_that() {
    let shape = Shape::Ball { radius: 0.2 };
    let mut world = World::default();
    let post = fixed_at(&mut world, shape, Vec3::Y * 0.9, Quat::IDENTITY);
    let mut soft = sheet(0.8, 0.6, coarse());
    for at in 0..9_u8 {
        soft.hold(Vec3::X * (f32::from(at) * 0.1));
    }
    let hang = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let id = world.add_soft(soft.placed(Vec3::new(-0.4, 1.2, -0.5), hang));
    for tick in 0..120_u8 {
        let to = Vec3::new(-0.4, 1.2, -0.5 + (f32::from(tick) * 0.01).min(0.6));
        world.lead(id, &|at| hang * at + to, f32::INFINITY);
        run(&mut world, 1, &flat);
        let deep = deepest(&world, id, world.piece(post).unwrap(), shape);
        assert!(deep > -0.006, "{deep} in at {tick}");
    }
}

#[test]
fn a_thick_or_heavy_or_fine_one_lies_on_a_box_as_well() {
    let half = Vec3::new(0.15, 0.15, 0.15);
    for of in [
        Cloth {
            thick: 0.01,
            ..coarse()
        },
        Cloth {
            thick: 1e-4,
            weight: 0.03,
            bend: 1e-7,
            ..coarse()
        },
        Cloth {
            weight: 5.0,
            bend: 0.01,
            ..coarse()
        },
        Cloth {
            grain: 0.04,
            ..coarse()
        },
    ] {
        let mut world = World::default();
        let table = fixed_at(&mut world, block(half), Vec3::Y * 0.15, Quat::IDENTITY);
        let soft = sheet(0.6, 0.6, of);
        let id = world.add_soft(
            soft.clone()
                .placed(Vec3::new(-0.3, 0.4, -0.3), Quat::IDENTITY),
        );
        run(&mut world, 100, &flat);
        let now = world.soft(id).unwrap();
        let deep = deepest(&world, id, world.piece(table).unwrap(), block(half));
        assert!(deep > -0.004, "{of:?}: {deep} in");
        assert!(highest(now) > 0.3 && lowest(now) < 0.25, "{of:?}");
        assert!(
            strain(now, &soft)[1] < 0.12,
            "{of:?}: {:?}",
            strain(now, &soft)
        );
    }
}

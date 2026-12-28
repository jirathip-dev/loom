use crate::stuffed::{both, figure, lying, pillow, top};
use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Kind, Piece, Quat, Shape, Soft, SoftId, Vec3, World};

const WALL: f32 = 1.98;

fn thrown(soft: Soft, turn: Quat, speed: f32) -> (World, SoftId) {
    let mut world = World::default();
    let wall = block(Vec3::new(0.02, 2.0, 2.0));
    world.add(fixed(wall, Vec3::new(2.0, 1.0, 0.0)));
    let mut soft = soft.placed(Vec3::Y, turn);
    soft.throw(Vec3::X * speed, Vec3::ZERO);
    let id = world.add_soft(soft);
    (world, id)
}

fn turns() -> [Quat; 8] {
    let quarter = std::f32::consts::FRAC_PI_2;
    [
        Quat::IDENTITY,
        Quat::from_rotation_y(quarter),
        Quat::from_rotation_z(quarter),
        Quat::from_rotation_z(-quarter),
        Quat::from_rotation_x(quarter),
        Quat::from_rotation_y(0.8),
        Quat::from_rotation_z(0.8),
        Quat::from_rotation_y(0.4) * Quat::from_rotation_z(-0.9),
    ]
}

fn furthest(soft: &Soft) -> f32 {
    soft.skin().map(|(at, _)| at.x).fold(f32::MIN, f32::max)
}

#[test]
fn whichever_way_it_is_turned_it_does_not_pass_a_thin_wall() {
    for (name, soft) in both() {
        for turn in turns() {
            let (mut world, id) = thrown(soft.clone(), turn, 60.0);
            for tick in 0..45 {
                run(&mut world, 1, &flat);
                let far = furthest(world.soft(id).unwrap());
                assert!(far < 2.0, "{name} {turn} is at {far} after {tick}");
            }
            let soft = world.soft(id).unwrap();
            assert!(soft.centre().x < WALL, "{name} {turn} {}", soft.centre());
            let volume = soft.volume();
            assert!((volume - 1.0).abs() < 0.03, "{name} {turn} {volume}");
        }
    }
}

#[test]
fn no_part_of_a_limp_thing_stays_behind_a_thin_wall() {
    for (name, mut soft) in both() {
        soft.firmness = 1e3;
        for turn in turns() {
            let (mut world, id) = thrown(soft.clone(), turn, 40.0);
            for tick in 0..60 {
                run(&mut world, 1, &flat);
                let far = furthest(world.soft(id).unwrap());
                assert!(far < WALL + 0.04, "{name} {turn} is at {far} after {tick}");
            }
            let far = furthest(world.soft(id).unwrap());
            assert!(far < WALL + 0.01, "{name} {turn} ends at {far}");
        }
    }
}

#[test]
fn a_thin_wall_that_is_carried_into_it_takes_it_along() {
    for (name, soft) in both() {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(soft.placed(Vec3::Y, Quat::IDENTITY));
        let wall = Piece::new(Kind::Moved, [block(Vec3::new(0.02, 2.0, 2.0))]);
        let mut at = Vec3::new(2.0, 1.0, 0.0);
        let wall = world.add(wall.placed(at, Quat::IDENTITY));
        for tick in 0..30 {
            at.x -= 0.5;
            world.carry(wall, at, Quat::IDENTITY, TICK);
            run(&mut world, 1, &flat);
            let far = furthest(world.soft(id).unwrap()) - at.x;
            assert!(far < 0.02, "{name} is {far} past it after {tick}");
        }
    }
}

#[test]
fn a_hard_hit_is_told_where_it_is() {
    for (name, soft) in both() {
        for speed in [5.0, 60.0] {
            let (mut world, id) = thrown(soft.clone(), Quat::IDENTITY, speed);
            let mut first = None;
            for _ in 0..60 {
                run(&mut world, 1, &flat);
                let mut of = world.presses().iter();
                let on = of.find(|press| press.soft == id && press.other.is_some());
                first = first.or(on.copied());
            }
            let at = first.unwrap().at;
            assert!((at.x - WALL).abs() < 0.02, "{name} {speed}: {at}");
            assert!((at.y - 1.0).abs() < 0.8 && at.z.abs() < 0.3, "{name} {at}");
        }
    }
}

fn lead_at(world: &mut World, id: SoftId, up: f32, ticks: usize) {
    for _ in 0..ticks {
        world.lead(id, &|at| at + Vec3::Y * up, 0.03);
        run(world, 1, &flat);
    }
}

#[test]
fn what_sleeps_on_a_led_piece_falls_once_that_is_put_elsewhere_or_goes_soft() {
    let still = || {
        let mut world = World::default();
        let id = world.add_soft(pillow());
        lead_at(&mut world, id, 1.0, 1);
        let high = top(&world, id);
        let load = world.add(free(cube(0.1), Vec3::Y * (high + 0.1)));
        lead_at(&mut world, id, 1.0, 180);
        assert!(world.piece(load).unwrap().asleep());
        (world, id, load)
    };
    let (mut world, id, load) = still();
    let away = Vec3::new(20.0, 1.0, 0.0);
    world.soft_mut(id).unwrap().put(away, Quat::IDENTITY);
    world.step(0.0, &flat);
    run(&mut world, 90, &flat);
    let at = world.piece(load).unwrap().centre();
    assert!(at.y < 0.11, "it hangs at {at}");

    let (mut world, id, load) = still();
    let before = world.piece(load).unwrap().centre().y;
    world.soft_mut(id).unwrap().firmness = 300.0;
    lead_at(&mut world, id, 1.0, 180);
    let after = world.piece(load).unwrap().centre().y;
    assert!(after < before - 0.005, "{before} became {after}");
}

#[test]
fn a_seam_to_what_sleeps_pulls_from_where_that_is() {
    let mut world = World::default();
    let led = world.add_soft(pillow());
    let hung = world.add_soft(pillow().placed(Vec3::Y * 1.8, Quat::IDENTITY));
    world.lead(led, &|at| at + Vec3::Y * 2.0, 0.03);
    for x in [-0.2, 0.2] {
        world.sew(led, hung, Vec3::new(x, 1.9, 0.0)).unwrap();
    }
    let mut slept = 0;
    let mut last: Option<Vec3> = None;
    for _ in 0..900 {
        lead_at(&mut world, led, 2.0, 1);
        let soft = world.soft(led).unwrap();
        let at = soft.centre();
        if let Some(last) = last {
            assert!(at.distance(last) < 1e-3, "{last} became {at}");
            assert!(soft.velocity().length() < 0.05, "{}", soft.velocity());
        }
        let asleep = world.soft(hung).unwrap().asleep();
        last = asleep.then_some(at);
        slept += usize::from(asleep);
    }
    assert!(slept > 60, "it slept for {slept} ticks");
    let before = world.soft(hung).unwrap().centre();
    world.soft_mut(hung).unwrap();
    lead_at(&mut world, led, 2.0, 5);
    let after = world.soft(hung).unwrap().centre();
    assert!(after.distance(before) < 2e-3, "{before} became {after}");
}

fn saved(world: &World) -> World {
    serde_json::from_str(&serde_json::to_string(world).unwrap()).unwrap()
}

#[test]
fn a_part_far_from_the_middle_of_its_space_still_makes_a_thing_with_weight() {
    let ball = Shape::Ball { radius: 0.005 };
    let far = [
        Vec3::X * 1e6,
        Vec3::splat(-1e6),
        Vec3::new(0.0, 3e5, -1e6),
        Vec3::ZERO,
    ];
    let weight = Soft::stuffed([ball], 0.01).mass();
    for off in far {
        for grain in [0.01, 0.0, -1.0, f32::MIN_POSITIVE, 1e9] {
            let part = loom_physics::Part {
                at: off,
                ..ball.into()
            };
            let soft = Soft::stuffed([part], grain);
            if grain.to_bits() == 0.01_f32.to_bits() {
                assert!((soft.mass() / weight - 1.0).abs() < 1e-3, "{}", soft.mass());
            }
            assert!(
                soft.mass() > 0.0 && soft.skin().count() > 0,
                "{off} {grain}"
            );
            let mut world = World::default();
            let there = world.add_soft(soft.clone());
            let here = world.add_soft(soft.placed(Vec3::Y - off, Quat::IDENTITY));
            run(&mut world, 3, &flat);
            let world = saved(&world);
            for id in [there, here] {
                let soft = world.soft(id).unwrap();
                assert!(soft.centre().is_finite() && soft.volume().is_finite());
            }
            let soft = world.soft(here).unwrap();
            assert!(soft.centre().distance(Vec3::Y) < 0.05, "{}", soft.centre());
            assert!((soft.volume() - 1.0).abs() < 0.05, "{}", soft.volume());
            let wide = soft.skin().map(|(at, _)| at.distance(soft.centre()));
            assert!(wide.fold(0.0, f32::max) < 0.02, "{off} {grain}");
        }
    }
}

#[test]
fn a_hit_on_what_sleeps_on_it_is_borne_in_the_same_step() {
    let (mut world, id) = lying(pillow());
    let load = world.add(free(cube(0.1), Vec3::Y * (top(&world, id) + 0.11)));
    run(&mut world, 300, &flat);
    assert!(world.soft(id).unwrap().asleep() && world.piece(load).unwrap().asleep());
    let high = world.piece(load).unwrap().centre().y + 0.1;
    let mut ball = free(Shape::Ball { radius: 0.05 }, Vec3::Y * (high + 0.3));
    ball.velocity = Vec3::Y * -10.0;
    world.add(ball);
    let mut ticks = 0;
    while world.soft(id).unwrap().asleep() {
        run(&mut world, 1, &flat);
        ticks += 1;
        assert!(ticks < 10, "nothing woke it");
    }
    let others: Vec<_> = world.presses().iter().map(|press| press.other).collect();
    assert!(others.contains(&None), "the ground let go of it");
    assert!(
        others.contains(&Some(load.into())),
        "the crate let go of it"
    );
    let soft = world.soft(id).unwrap();
    let falls = soft.velocity().y - world.piece(load).unwrap().velocity.y;
    assert!(
        falls > -0.05,
        "it drops from under the crate at {falls} m/s"
    );
}

#[test]
fn no_step_however_short_leaves_a_bad_number_in_what_is_saved() {
    let nan = f32::NAN;
    for dt in [0.0, -1.0, 1e-9, nan, f32::INFINITY, TICK] {
        let mut world = World::default();
        let id = world.add_soft(figure());
        let bad: [fn(&mut Soft); 5] = [
            |soft| soft.firmness = f32::NAN,
            |soft| soft.damping = f32::INFINITY,
            |soft| soft.drag = f32::NEG_INFINITY,
            |soft| soft.surface.friction = f32::NAN,
            |soft| soft.surface.bounce = f32::NAN,
        ];
        for spoil in bad {
            spoil(world.soft_mut(id).unwrap());
            world.step(dt, &flat);
            let soft = saved(&world).soft(id).cloned().unwrap();
            assert!(soft.firmness > 0.0 && soft.damping >= 0.0 && soft.drag >= 0.0);
        }
    }
}

use crate::stuffed::{HIGH, lying, pillow, top};
use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Part, Press, Quat, Shape, Soft, SoftId, Thing, Vec2, Vec3, World};
use std::f32::consts::{FRAC_PI_2, PI};

pub(crate) fn stuffed(shape: Shape, grain: f32) -> Soft {
    let part = Part {
        density: 60.0,
        ..shape.into()
    };
    Soft::stuffed([part], grain)
}

pub(crate) fn weightless() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

pub(crate) fn nothing(_: Vec2) -> f32 {
    f32::NAN
}

pub(crate) fn saved(world: &World) -> World {
    serde_json::from_str(&serde_json::to_string(world).unwrap()).unwrap()
}

type Pose = fn(Vec3) -> Vec3;

const POSES: [(&str, Pose); 8] = [
    ("a third about a corner", |at| Vec3::new(at.z, at.x, at.y)),
    ("a third back", |at| Vec3::new(at.y, at.z, at.x)),
    ("half about x", |at| Vec3::new(at.x, -at.y, -at.z)),
    ("half about y", |at| Vec3::new(-at.x, at.y, -at.z)),
    ("half about z", |at| Vec3::new(-at.x, -at.y, at.z)),
    ("half about an edge", |at| Vec3::new(at.y, at.x, -at.z)),
    ("a quarter", |at| Vec3::new(-at.y, at.x, at.z)),
    ("none", |at| at),
];

#[test]
fn a_pose_turned_any_way_is_let_go_at_rest_and_saves() {
    for (name, pose) in POSES {
        for half in [0.125, 0.5] {
            let mut world = weightless();
            let id = world.add_soft(stuffed(cube(half), half));
            for _ in 0..3 {
                world.lead(id, &pose, 0.0);
                run(&mut world, 1, &nothing);
                let (at, turn) = world.soft(id).unwrap().place();
                assert!(
                    at.is_finite() && turn.is_normalized(),
                    "{name} {half}: {turn}"
                );
                for way in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let off = (turn * way).distance(pose(way));
                    assert!(off < 1e-3, "{name} {half}: {way} is {off} off");
                }
            }
            world = saved(&world);
            for _ in 0..10 {
                run(&mut world, 1, &nothing);
                let soft = world.soft(id).unwrap();
                let (energy, volume) = (soft.energy(), soft.volume());
                assert!(energy < 1e-4, "{name} {half}: {energy} J");
                assert!((volume - 1.0).abs() < 1e-3, "{name} {half}: {volume}");
            }
        }
    }
}

fn hit(soft: Soft, (dt, substeps): (f32, u8), name: &str) {
    let mut world = weightless();
    world.substeps = substeps;
    let wall = block(Vec3::new(0.02, 2.0, 2.0));
    world.add(fixed(wall, Vec3::new(2.0, 1.0, 0.0)));
    let mut soft = soft;
    soft.throw(Vec3::X * 60.0, Vec3::ZERO);
    let before = soft.energy();
    let id = world.add_soft(soft);
    let mut pressed = false;
    for tick in 0..20 {
        world.step(dt, &nothing);
        for press in world.presses() {
            let (at, normal) = (press.at, press.normal);
            assert!((at.x - 1.98).abs() < 0.01, "{name} {tick}: at {at}");
            assert!(normal.x < -0.999, "{name} {tick}: {normal}");
            pressed = true;
        }
        let soft = world.soft(id).unwrap();
        let volume = soft.volume();
        assert!((volume - 1.0).abs() < 0.2, "{name} {tick}: {volume}");
        assert!(soft.energy() < before, "{name} {tick}: {} J", soft.energy());
        let far = soft.skin().map(|(at, _)| at.x).fold(f32::MIN, f32::max);
        assert!(far < 2.0, "{name} {tick}: at {far}");
    }
    assert!(pressed, "{name} never met the wall");
}

#[test]
fn a_ball_that_hits_a_wall_keeps_its_volume_however_stiff_it_is_and_long_the_step() {
    for firmness in [1e4, 1e6, 1e7] {
        for dt in [TICK, 0.03, 0.05] {
            for turn in [0.0, 0.93, 2.0] {
                let ball = stuffed(Shape::Ball { radius: 0.1 }, 0.05);
                let mut ball = ball.placed(Vec3::Y, Quat::from_rotation_z(turn));
                ball.firmness = firmness;
                hit(ball, (dt, 4), &format!("{firmness} {dt} {turn}"));
            }
        }
    }
}

#[test]
fn a_ball_of_any_size_grain_and_weight_keeps_its_volume_at_a_wall() {
    let steps = [(TICK, 4), (0.004, 4), (0.05, 4)];
    for radius in [0.05, 0.2, 0.5, 1.0] {
        for (across, density) in [(1.0, 500.0), (2.0, 60.0), (3.0, 100.0)] {
            let part = Part {
                density,
                ..Shape::Ball { radius }.into()
            };
            let ball = Soft::stuffed([part], radius / across);
            for (firmness, step) in [1e4, 1e5].into_iter().flat_map(|f| steps.map(|s| (f, s))) {
                let at = Vec3::new(1.9 - radius, 1.0, 0.0);
                let mut ball = ball.clone().placed(at, Quat::from_rotation_z(0.93));
                ball.firmness = firmness;
                let name = format!("{radius} {across} {density} {firmness} {step:?}");
                hit(ball, step, &name);
            }
        }
    }
}

#[test]
fn a_long_thin_thing_is_turned_as_its_pose_was_and_stays_so() {
    let halves = [
        Vec3::new(0.02, 0.5, 0.02),
        Vec3::new(0.5, 0.02, 0.02),
        Vec3::new(0.03, 0.02, 1.0),
        Vec3::new(0.3, 0.02, 0.3),
    ];
    let ways = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.6, 0.0, -0.8)];
    for (half, way) in halves.into_iter().flat_map(|h| ways.map(|w| (h, w))) {
        for angle in [0.3, FRAC_PI_2, 2.5, PI] {
            let mut world = weightless();
            let id = world.add_soft(stuffed(block(half), 0.02));
            let pose = Quat::from_axis_angle(way, angle);
            world.lead(id, &|at| pose * at, 0.0);
            for tick in 0..5 {
                run(&mut world, 1, &nothing);
                let (_, turn) = world.soft(id).unwrap().place();
                let off = turn.angle_between(pose);
                assert!(off < 3e-3, "{half} {way} {angle} {tick}: {off} off");
            }
        }
    }
}

#[test]
fn a_hit_beside_the_middle_does_not_spin_it_wider() {
    let post = block(Vec3::new(0.02, 0.05, 2.0));
    for substeps in [1, 2, 4] {
        for off in [0.0, 0.03, 0.06, 0.09] {
            let mut world = weightless();
            world.substeps = substeps;
            world.add(fixed(post, Vec3::new(2.0, -off - 0.05, 0.0)));
            let mut ball = stuffed(Shape::Ball { radius: 0.1 }, 0.05);
            ball.firmness = 1e5;
            ball.throw(Vec3::X * 40.0, Vec3::ZERO);
            let id = world.add_soft(ball);
            for tick in 0..20 {
                world.step(0.03, &nothing);
                let volume = world.soft(id).unwrap().volume();
                let name = format!("{substeps} {off} {tick}");
                assert!((volume - 1.0).abs() < 0.1, "{name}: {volume}");
            }
        }
    }
}

fn first_press(world: &mut World, id: SoftId) -> Press {
    for _ in 0..30 {
        run(world, 1, &flat);
        if let Some(press) = world.presses().iter().find(|press| press.soft == id) {
            return *press;
        }
    }
    panic!("it never landed");
}

fn falls(world: &mut World, id: SoftId, x: f32) {
    let soft = world.soft_mut(id).unwrap();
    soft.put(Vec3::new(x, HIGH + 0.01, 0.0), Quat::IDENTITY);
    soft.throw(Vec3::Y * -3.0, Vec3::ZERO);
}

#[test]
fn a_landing_after_a_put_is_new_and_one_that_lasts_is_not() {
    let mut world = World::default();
    let id = world.add_soft(pillow());
    for x in [0.0, 10.0, 0.0] {
        falls(&mut world, id, x);
        world = saved(&world);
        assert!(first_press(&mut world, id).new, "at {x}");
        assert!(!first_press(&mut world, id).new, "it lies on at {x}");
    }
}

#[test]
fn a_thing_put_on_it_again_is_new_and_the_ground_under_it_is_not() {
    let (mut world, id) = lying(pillow());
    let high = top(&world, id);
    let hard = world.add(free(cube(0.1), Vec3::X * 5.0));
    let soft = world.add_soft(stuffed(cube(0.1), 0.1).placed(Vec3::X * 9.0, Quat::IDENTITY));
    let news = |world: &World, other: Option<Thing>| {
        let mut of = world.presses().iter();
        let on = |press: &&Press| match other {
            None => press.soft == id && press.other.is_none(),
            Some(other) => press.other == Some(other) || (press.soft == soft && other == id.into()),
        };
        of.find(on).map(|press| press.new)
    };
    let at = Vec3::Y * (high + 0.095);
    for _ in 0..2 {
        world.put(hard, at, Quat::IDENTITY);
        run(&mut world, 1, &flat);
        assert_eq!(news(&world, Some(hard.into())), Some(true));
        assert_eq!(news(&world, None), Some(false), "it lay there all along");
    }
    world.put(hard, Vec3::X * 5.0, Quat::IDENTITY);
    for _ in 0..2 {
        world.soft_mut(soft).unwrap().put(at, Quat::IDENTITY);
        run(&mut world, 1, &flat);
        assert_eq!(news(&world, Some(id.into())), Some(true));
        assert_eq!(news(&world, None), Some(false), "it lay there all along");
    }
}

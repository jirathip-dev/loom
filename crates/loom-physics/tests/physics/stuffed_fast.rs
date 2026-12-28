use crate::stuffed::pillow;
use crate::stuffed_turned::{nothing, saved, stuffed, weightless};
use crate::{TICK, block, cube, flat, free, run};
use loom_physics::{Kind, Piece, Quat, Shape, SoftId, Thing, Vec3, World};

const MOST: f32 = 200.0;
const QUICK: f32 = 0.001;

fn speed(world: &World, thing: Thing) -> Vec3 {
    match thing {
        Thing::Piece(id) => world.piece(id).unwrap().velocity,
        Thing::Soft(id) => world.soft(id).unwrap().velocity(),
    }
}

fn led_past(to: Vec3, off: Vec3, soft: bool) -> (World, Thing) {
    let mut world = weightless();
    let own = stuffed(cube(0.1), 0.1);
    let id = world.add_soft(own.clone());
    world.lead(id, &|at| at, 0.03);
    world.step(QUICK, &nothing);
    let at = to * 0.5 + off;
    let other = if soft {
        world.add_soft(own.placed(at, Quat::IDENTITY)).into()
    } else {
        world.add(free(cube(0.1), at)).into()
    };
    world.lead(id, &|at| at + to, 0.03);
    world.step(QUICK, &nothing);
    let far = world.soft(id).unwrap().centre().distance(to);
    assert!(far < 0.031, "it is {far} off its pose");
    (world, other)
}

#[test]
fn a_pose_presses_what_is_in_its_way_however_far_it_goes_in_a_step() {
    for to in [Vec3::X * 1.2, Vec3::X * 30.0, Vec3::splat(1.2)] {
        for (off, soft) in [0.0, 0.08]
            .into_iter()
            .flat_map(|o| [(o, true), (o, false)])
        {
            let (world, other) = led_past(to, Vec3::Y * off, soft);
            let name = format!("{to} {off} {soft}");
            assert!(!world.presses().is_empty(), "{name}: no press");
            let along = speed(&world, other).dot(to.normalize());
            assert!(along > 50.0, "{name}: it goes at {along}");
        }
    }
    let (world, other) = led_past(Vec3::X * 1.2, Vec3::Y * 0.5, true);
    assert!(world.presses().is_empty(), "it only went by");
    assert!(speed(&world, other).length() < 1e-3);
}

#[test]
fn a_pose_may_leap_across_the_world_and_back() {
    let mut world = World::default();
    let id = world.add_soft(pillow());
    for to in [0.0, 1e6, -1e6, 3.0, 3.0] {
        world.lead(id, &|at| at + Vec3::new(to, 1.0, 0.0), 0.03);
        world.step(1e-6, &flat);
        world = saved(&world);
        let at = world.soft(id).unwrap().centre().x;
        assert!((at - to).abs() < 0.2, "{at} for {to}");
    }
    run(&mut world, 1, &flat);
    let soft = world.soft(id).unwrap();
    assert!(soft.velocity().length() < 1.0, "{}", soft.velocity());
    assert!((soft.volume() - 1.0).abs() < 0.1, "{}", soft.volume());
}

#[test]
fn nothing_that_pushes_a_soft_thing_makes_it_faster_than_it_may_go() {
    for speed in [100.0, 500.0, 5e3, 5e5] {
        for dt in [QUICK, TICK, 0.05] {
            let mut world = weightless();
            let id = world.add_soft(stuffed(cube(0.1), 0.1));
            let wall = Piece::new(Kind::Moved, [block(Vec3::new(0.02, 2.0, 2.0))]);
            let mut at = Vec3::X * (speed * dt * -0.5 - 0.13);
            let wall = world.add(wall.placed(at, Quat::IDENTITY));
            let mut last = Vec3::ZERO;
            for tick in 0..10 {
                at.x += if tick < 2 { speed * dt } else { 0.0 };
                world.carry(wall, at, Quat::IDENTITY, dt);
                world.step(dt, &nothing);
                let soft = world.soft(id).unwrap();
                let name = format!("{speed} {dt} {tick}");
                let went = soft.centre().distance(last) / dt;
                last = soft.centre();
                assert!(went < MOST * 1.01, "{name}: it went at {went}");
                let speed = soft.velocity().length();
                assert!(speed < MOST * 1.001, "{name}: {speed}");
                let volume = soft.volume();
                assert!((volume - 1.0).abs() < 0.1, "{name}: {volume}");
            }
            assert!(last.x > 0.05, "{speed} {dt}: it was not pushed");
        }
    }
}

fn thrown(world: &mut World, id: SoftId, speed: f32, under: f32) -> Option<bool> {
    let soft = world.soft_mut(id).unwrap();
    soft.throw(Vec3::Y * speed, Vec3::ZERO);
    run(world, 1, &|_| under);
    let press = world.presses().iter().find(|press| press.soft == id);
    let new = press.map(|press| press.new);
    *world = saved(world);
    new
}

fn over_each_kind() -> [(&'static str, f32, World); 4] {
    let low = Vec3::Y * -0.1;
    let slab = |kind| {
        let mut world = weightless();
        let slab = Piece::new(kind, [block(Vec3::new(2.0, 0.1, 2.0))]);
        world.add(slab.placed(low, Quat::IDENTITY));
        world
    };
    let mut soft = weightless();
    let cushion = stuffed(block(Vec3::new(0.5, 0.1, 0.5)), 0.1);
    soft.add_soft(cushion.placed(low, Quat::IDENTITY));
    [
        ("the ground", 0.0, weightless()),
        ("a fixed slab", f32::NAN, slab(Kind::Fixed)),
        ("a free slab", f32::NAN, slab(Kind::Free)),
        ("a soft slab", f32::NAN, soft),
    ]
}

#[test]
fn a_second_hit_is_new_once_the_two_were_apart_and_a_hop_by_a_hair_is_not() {
    for (up, new) in [(0.5, false), (30.0, true)] {
        for (name, under, mut world) in over_each_kind() {
            let ball = stuffed(Shape::Ball { radius: 0.1 }, 0.05);
            let id = world.add_soft(ball.placed(Vec3::Y * 0.105, Quat::IDENTITY));
            let first = thrown(&mut world, id, -1.0, under);
            assert_eq!(first, Some(true), "{name} {up}");
            thrown(&mut world, id, up, under);
            let again = thrown(&mut world, id, -up - 1.0, under);
            assert_eq!(again, Some(new), "{name} {up}");
        }
    }
}

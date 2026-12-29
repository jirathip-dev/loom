use crate::cloth::{coarse, lowest, sheet, strain};
use crate::{TICK, cube, flat, free, run};
use loom_physics::{Cloth, Quat, Shape, Soft, SoftId, Vec2, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;

fn middle(world: &World, id: SoftId) -> Vec3 {
    world.soft(id).unwrap().centre()
}

fn adrift(at: Vec3, speed: Vec3, (of, rough, parts): (Cloth, bool, u8)) -> [Vec3; 2] {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world.substeps = parts;
    let mut soft = sheet(1.0, 1.0, of);
    soft.rough = rough;
    let mut soft = soft.placed(at, Quat::IDENTITY);
    soft.throw(speed, Vec3::ZERO);
    let id = world.add_soft(soft);
    let from = middle(&world, id);
    for _ in 0..10 {
        world.blow(id, &|_| speed);
        run(&mut world, 1, &|_| NOWHERE);
    }
    [
        middle(&world, id) - from,
        world.soft(id).unwrap().velocity(),
    ]
}

#[test]
fn far_out_in_the_world_it_goes_as_far_as_its_speed_takes_it() {
    let wide = Vec3::new(-300.0, 512.0, 700.0);
    for of in [Cloth::default(), coarse()] {
        for (rough, parts) in [(false, 4), (true, 1), (false, 16)] {
            for speed in [Vec3::Y * 0.1, Vec3::new(0.07, -0.1, 0.09), Vec3::X * 3.0] {
                for (at, off) in [
                    (Vec3::ZERO, 1e-5),
                    (Vec3::Y * 512.0, 1e-4),
                    (wide, 1e-4),
                    (Vec3::Y * 4096.0, 1e-3),
                ] {
                    let [gone, goes] = adrift(at, speed, (of, rough, parts));
                    let should = speed * TICK * 10.0;
                    assert!(
                        gone.distance(should) < off + should.length() * 0.01,
                        "{speed} at {at}, rough {rough}, {parts} parts: {gone} for {should}"
                    );
                    assert!(goes.distance(speed) < 0.01, "{goes} for {speed} at {at}");
                }
            }
        }
    }
}

#[test]
fn what_is_too_slow_to_tell_in_one_step_adds_up_over_many() {
    let far = Vec3::Y * 512.0;
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(sheet(0.3, 0.3, coarse()).placed(far, Quat::IDENTITY));
    let speed = Vec3::Y * 0.001;
    let from = middle(&world, id);
    for _ in 0..120 {
        world.soft_mut(id).unwrap().throw(speed, Vec3::ZERO);
        world.blow(id, &|_| speed);
        run(&mut world, 1, &|_| NOWHERE);
    }
    let gone = (middle(&world, id) - from).y;
    assert!((gone - 0.002).abs() < 1e-4, "{gone}");
}

fn copy(at: Vec3) -> (World, [SoftId; 3], [Soft; 3]) {
    let mut world = World::default();
    let hung = sheet(0.6, 0.6, coarse())
        .held(Vec3::ZERO)
        .held(Vec3::X * 0.6);
    let hung = world.add_soft(hung.placed(at + Vec3::Y * 1.2, Quat::IDENTITY));
    world.add(free(cube(0.15), at + Vec3::new(2.0, 0.15, 0.0)));
    let over = sheet(0.7, 0.7, coarse());
    let over = world.add_soft(over.placed(at + Vec3::new(1.63, 0.4, -0.32), Quat::IDENTITY));
    let mut sewn = sheet(0.4, 0.4, coarse());
    sewn.hold(Vec3::ZERO);
    let sewn = world.add_soft(sewn.placed(at + Vec3::new(-2.0, 1.0, 0.0), Quat::IDENTITY));
    let ball = world.add(free(
        Shape::Ball { radius: 0.05 },
        at + Vec3::new(-1.6, 0.95, 0.4),
    ));
    world
        .sew(ball, sewn, at + Vec3::new(-1.6, 1.0, 0.4))
        .unwrap();
    let ids = [hung, over, sewn];
    let rest = ids.map(|id| world.soft(id).unwrap().clone());
    (world, ids, rest)
}

#[test]
fn a_copy_far_out_hangs_lies_and_is_sewn_as_one_at_the_middle_is() {
    let (mut near, ids, rest) = copy(Vec3::ZERO);
    let far = [
        Vec3::new(512.0, 0.0, -300.0),
        Vec3::new(-300.0, 512.0, 900.0),
    ];
    let mut copies = far.map(|at| (at, copy(at).0));
    for _ in 0..150 {
        run(&mut near, 1, &flat);
        for (at, world) in &mut copies {
            let ground = at.y;
            run(world, 1, &|_: Vec2| ground);
        }
    }
    for (at, world) in &copies {
        for (own, (id, rest)) in ids.iter().zip(&rest).enumerate() {
            let [here, there] = [&near, world].map(|world| world.soft(*id).unwrap());
            let off = there.centre() - *at - here.centre();
            assert!(off.length() < 0.03, "{own} at {at}: off by {off}");
            let low = lowest(there) - at.y - lowest(here);
            assert!(low.abs() < 0.02, "{own} at {at}: {low} lower");
            let [least, most] = strain(there, rest);
            assert!(
                least > -0.05 && most < 0.05,
                "{own} at {at}: {least} {most}"
            );
            assert_eq!(there.asleep(), here.asleep(), "{own} at {at}");
        }
    }
}

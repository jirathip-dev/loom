use crate::bendy::{at, blade, both, ear, low};
use crate::{TICK, cube, flat, free, run};
use loom_physics::{Bound, Part, Quat, Soft, Vec3, World};

fn nods(secs: f32) -> impl Fn(Vec3) -> Vec3 {
    let secs = secs.min(2.0);
    move |at| {
        let bend = Quat::from_rotation_x(0.7 * (secs * 6.0).sin() * (0.3 + at.y));
        bend * at + Vec3::new(0.3 * secs, 1.0, 0.0)
    }
}

fn marks(soft: &Soft) -> Vec<(Bound, Vec3)> {
    let skin = soft.skin().map(|(at, _)| at);
    skin.map(|at| (soft.bind(at), at)).collect()
}

fn off(soft: &Soft, marks: &[(Bound, Vec3)], pose: &dyn Fn(Vec3) -> Vec3) -> f32 {
    let far = |(on, rest): &(Bound, Vec3)| soft.at(on).distance(pose(*rest));
    marks.iter().map(far).fold(0.0, f32::max)
}

#[test]
fn it_lags_behind_its_pose_by_no_more_than_it_may_and_then_is_there() {
    for (name, soft, _) in both() {
        let marks = marks(&soft);
        let lags = |gives: f32, held: bool| {
            let mut world = World::default();
            let mut soft = soft.clone();
            if held {
                soft.hold(Vec3::ZERO);
            }
            let foot = soft.bind(Vec3::ZERO);
            let id = world.add_soft(soft);
            let mut most = 0.0_f32;
            for tick in 0..420_u16 {
                let pose = nods(f32::from(tick) * TICK);
                world.lead(id, &pose, gives);
                run(&mut world, 1, &flat);
                let soft = world.soft(id).unwrap();
                most = most.max(off(soft, &marks, &pose));
                let foot = soft.at(&foot).distance(pose(Vec3::ZERO));
                assert!(foot < 3e-4, "{name}: its foot is {foot} off");
            }
            let end = off(world.soft(id).unwrap(), &marks, &nods(9.0));
            assert!(end < 0.004, "{name} ends {end} off");
            most
        };
        let (far, near) = (lags(1.0, true), lags(0.01, true));
        assert!(far > 0.02, "{name} only lags {far}");
        assert!(near > 0.005 && near < 0.014, "{name} lags {near}");
        assert!(lags(0.0, true) < 0.004, "{name} lags where it may not");
        assert!((lags(1.0, false) - far).abs() < 1e-6, "{name}");
    }
}

#[test]
fn a_heavy_crate_pushes_it_no_further_from_its_pose_than_it_gives() {
    for (name, soft, long) in both() {
        let marks = marks(&soft);
        let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let pose = |at: Vec3| turn * at + Vec3::Y;
        let mut world = World::default();
        let id = world.add_soft(soft);
        world.lead(id, &pose, 0.03);
        run(&mut world, 1, &flat);
        let load = Part {
            density: 5e3,
            ..cube(0.05).into()
        };
        world.add(free(load, Vec3::new(0.0, 1.2, long * 0.6)));
        let mut deepest = 0.0_f32;
        for _ in 0..90 {
            world.lead(id, &pose, 0.03);
            run(&mut world, 1, &flat);
            let far = off(world.soft(id).unwrap(), &marks, &pose);
            assert!(far < 0.034, "{name} gave {far}");
            deepest = deepest.max(far);
        }
        assert!(deepest > 0.02, "{name} only gave {deepest}");
    }
}

#[test]
fn led_no_more_it_falls_and_takes_its_own_form_again() {
    for (name, soft, _) in both() {
        let marks = marks(&soft);
        let mut world = World::default();
        let id = world.add_soft(soft);
        for tick in 0..60_u8 {
            world.lead(id, &nods(f32::from(tick) * TICK), 0.05);
            run(&mut world, 1, &flat);
        }
        run(&mut world, 600, &flat);
        let soft = world.soft(id).unwrap();
        assert!(soft.asleep() && low(soft) > -0.004, "{name}");
        assert!(soft.centre().y < 0.03, "{name} {}", soft.centre());
        let (from, turn) = soft.place();
        let far = off(soft, &marks, &|rest| from + turn * rest);
        assert!(far < 0.02, "{name} is {far} off its form");
    }
}

#[test]
fn a_pose_that_is_far_off_or_no_good_does_no_harm() {
    let mut world = World::default();
    let id = world.add_soft(ear());
    let foot = ear().bind(Vec3::ZERO);
    world.lead(id, &|at| at + Vec3::X * 50.0, 0.01);
    run(&mut world, 1, &flat);
    assert!((at(&world, id, &foot).x - 50.0).abs() < 1e-4);
    world.lead(id, &|_| Vec3::NAN, 0.01);
    run(&mut world, 30, &flat);
    for _ in 0..30 {
        world.lead(id, &|_| Vec3::Y, 0.0);
        run(&mut world, 1, &flat);
    }
    run(&mut world, 300, &flat);
    let soft = world.soft(id).unwrap();
    assert!(soft.centre().is_finite() && soft.asleep());
}

fn full() -> (World, [loom_physics::SoftId; 3]) {
    let mut world = World::default();
    let led = world.add_soft(ear());
    let stands = world.add_soft(blade().held(Vec3::ZERO));
    let falls = blade().placed(Vec3::new(0.02, 0.4, 0.0), Quat::from_rotation_x(1.2));
    let falls = world.add_soft(falls);
    world.add(free(cube(0.05), Vec3::new(0.0, 0.6, 0.02)));
    (world, [led, stands, falls])
}

fn go(world: &mut World, [led, stands, _]: [loom_physics::SoftId; 3], ticks: std::ops::Range<u8>) {
    for tick in ticks {
        let secs = f32::from(tick) * TICK;
        world.lead(led, &nods(secs), 0.04);
        world.blow(stands, &|at| Vec3::new(at.y, 0.0, 2.0) * (secs * 3.0).sin());
        run(world, 1, &flat);
    }
}

#[test]
fn the_same_run_gives_the_same_bits_and_a_saved_one_goes_on() {
    let bits = |world: &World| serde_json::to_string(world).unwrap();
    let ((mut one, ids), (mut other, _)) = (full(), full());
    go(&mut one, ids, 0..90);
    go(&mut other, ids, 0..90);
    assert_eq!(bits(&one), bits(&other));
    let mut resumed: World = serde_json::from_str(&bits(&one)).unwrap();
    for world in [&mut one, &mut resumed] {
        go(world, ids, 90..150);
        run(world, 120, &flat);
    }
    assert_eq!(bits(&one), bits(&resumed));
}

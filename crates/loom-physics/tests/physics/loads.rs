use crate::joints::{FAR, arm, centre, hinge};
use crate::{TICK, cube, fixed, flat, free, run, weightless, with_piece};
use loom_physics::{Hold, Rope, Vec3, World};

#[test]
fn a_joint_holds_the_same_load_whatever_the_step() {
    let hang = |wait: usize| {
        let mut world = World::default();
        let (shelf, joint) = arm(&mut world, Hold::Weld, Vec3::X);
        let weight = world.piece(shelf).unwrap().mass() * 9.81;
        world.joint_mut(joint).unwrap().strength = Some(weight * 1.5);
        run(&mut world, wait, &flat);
        assert_eq!(world.piece(shelf).unwrap().asleep(), wait > 60);
        (world, shelf, joint)
    };
    for wait in [20, 120] {
        for (dt, substeps) in [(0.5, 4), (0.1, 4), (1.0, 8), (1.0, 32), (2.0, 2)] {
            for woken in [false, true] {
                let (mut world, shelf, joint) = hang(wait);
                world.substeps = substeps;
                if woken {
                    world.wake(shelf);
                }
                for _ in 0..60 {
                    world.step(TICK * dt, &flat);
                }
                let what = format!("{wait} ticks, dt x {dt}, {substeps}, woken {woken}");
                assert!(world.joint(joint).is_some(), "it broke: {what}");
            }
        }
    }
}

#[test]
fn what_a_broken_joint_held_falls_even_if_it_was_about_to_sleep() {
    for wait in [20, 28, 29, 30, 31, 120] {
        let mut world = World::default();
        let (shelf, joint) = arm(&mut world, Hold::Weld, Vec3::X);
        run(&mut world, wait, &flat);
        world.joint_mut(joint).unwrap().strength = Some(1.0);
        run(&mut world, 120, &flat);
        assert!(world.joint(joint).is_none());
        let high = centre(&world, shelf).y;
        assert!(high < 0.2, "after {wait} it hangs at {high}");
    }
}

#[test]
fn a_load_asleep_on_a_hook_follows_when_the_hook_goes() {
    for taken in [true, false] {
        let mut world = World::default();
        let (shelf, joint) = arm(&mut world, Hold::Weld, Vec3::X);
        let [hook, _] = world.joint(joint).unwrap().pieces();
        run(&mut world, 120, &flat);
        assert!(world.piece(shelf).unwrap().asleep());
        if taken {
            world.remove(hook);
        } else {
            world.put(hook, FAR + Vec3::Y, loom_physics::Quat::IDENTITY);
        }
        run(&mut world, 120, &flat);
        let high = centre(&world, shelf).y;
        assert_eq!(high < 0.2, taken, "it is at {high}");
        assert_eq!(high > 5.9, !taken, "it is at {high}");
    }
}

#[test]
fn a_slow_motor_keeps_turning_and_one_at_its_limit_sleeps() {
    for speed in [0.05, -0.05] {
        let mut world = World::default();
        let (sail, _) = arm(&mut world, hinge(None, speed, 500.0), Vec3::Z);
        run(&mut world, 600, &flat);
        let way = centre(&world, sail) - FAR;
        let turned = way.y.atan2(way.x);
        assert!((turned - speed * 10.0).abs() < 0.02, "it turned {turned}");
        let mut world = World::default();
        let door = hinge(Some([-0.2, 0.2]), speed * 10.0, 500.0);
        let (door, _) = arm(&mut world, door, Vec3::Y);
        run(&mut world, 240, &flat);
        assert!(world.piece(door).unwrap().asleep(), "at {speed}");
        let way = centre(&world, door) - FAR;
        assert!((way.z.abs() - 0.5 * 0.2_f32.sin()).abs() < 0.01, "{way}");
        let mut world = World::default();
        let idle = hinge(None, speed, 0.0);
        let (idle, _) = arm(&mut world, idle, Vec3::Y);
        run(&mut world, 240, &flat);
        assert!(world.piece(idle).unwrap().asleep(), "a motor of no torque");
    }
}

#[test]
fn a_rope_hangs_between_two_points_of_one_piece() {
    let mut world = World::default();
    let ends = [FAR - Vec3::X * 0.4, FAR + Vec3::X * 0.4];
    let beam = world.add(fixed(crate::block(Vec3::new(0.5, 0.05, 0.05)), FAR));
    let rope = Rope::default();
    let links = rope.hang(&mut world, (beam, Some(beam)), ends).unwrap();
    assert_eq!(links.len(), 16);
    run(&mut world, 600, &flat);
    let low = links.iter().map(|id| centre(&world, *id).y);
    let low = low.fold(f32::MAX, f32::min);
    assert!(low > FAR.y - 1.05 && low < FAR.y - 0.8, "it hangs to {low}");
    for (id, end) in [(links[0], ends[0]), (links[15], ends[1])] {
        let far = centre(&world, id).distance(end);
        assert!(far < 0.1, "an end is {far} away");
    }
}

#[test]
fn a_rope_that_cannot_hang_leaves_the_world_as_it_was() {
    let (mut world, hook) = with_piece(World::default(), fixed(cube(0.1), FAR));
    let load = world.add(free(cube(0.1), Vec3::Y));
    let gone = world.add(free(cube(0.1), Vec3::X * 9.0));
    world.remove(gone);
    let before = serde_json::to_string(&world).unwrap();
    let long = |length: f32| Rope {
        length,
        ..Rope::default()
    };
    let ends = [FAR, Vec3::Y];
    let far = [FAR, Vec3::splat(1e30)];
    let bad = [FAR, Vec3::splat(f32::NAN)];
    for (rope, last, ends) in [
        (long(1e20), Some(load), ends),
        (long(1e6), Some(hook), ends),
        (long(f32::MAX), None, ends),
        (long(2.0), None, far),
        (long(2.0), Some(load), bad),
        (long(2.0), Some(gone), ends),
    ] {
        assert_eq!(rope.hang(&mut world, (hook, last), ends), None);
        assert_eq!(serde_json::to_string(&world).unwrap(), before);
    }
    let odd = Rope {
        thick: f32::NAN,
        density: f32::NAN,
        bend: f32::NAN,
        stiffness: f32::NAN,
        links: 0,
        length: f32::NAN,
    };
    let links = odd.hang(&mut world, (hook, Some(load)), ends).unwrap();
    run(&mut world, 30, &flat);
    assert!(centre(&world, links[0]).is_finite());
}

#[test]
fn a_jolt_breaks_a_joint_whatever_the_substeps() {
    for substeps in [1, 2, 3, 4, 8, 16] {
        for (jolt, strength, holds) in [
            (10.0, 100.0, false),
            (10_000.0, 100.0, false),
            (10.0, 400.0, false),
            (10.0, 1000.0, true),
            (100.0, 4000.0, false),
            (100.0, 10_000.0, true),
        ] {
            let mut world = weightless();
            world.substeps = substeps;
            let (shelf, joint) = arm(&mut world, Hold::Weld, Vec3::X);
            world.joint_mut(joint).unwrap().strength = Some(strength);
            world.push(shelf, Vec3::X * jolt, centre(&world, shelf));
            run(&mut world, 30, &flat);
            assert_eq!(
                world.joint(joint).is_some(),
                holds,
                "{jolt} N s on {strength} N in {substeps} substeps"
            );
        }
    }
}

#[test]
fn a_tie_pulled_taut_breaks_wherever_the_crate_set_out() {
    for substeps in [1, 2, 4, 8] {
        for (strength, holds) in [
            (100.0, false),
            (1000.0, false),
            (5000.0, false),
            (60_000.0, true),
        ] {
            for i in 0..40_u8 {
                let mut world = weightless();
                world.substeps = substeps;
                let hook = world.add(fixed(cube(0.1), FAR));
                let from = FAR + Vec3::X * (0.5 + f32::from(i) * 0.005);
                let mut load = free(cube(0.25), from);
                load.velocity = Vec3::X * 10.0;
                let load = world.add(load);
                let tie = world.tie([hook, load], [FAR, from], 2.0).unwrap();
                world.joint_mut(tie).unwrap().strength = Some(strength);
                run(&mut world, 30, &flat);
                assert_eq!(
                    world.joint(tie).is_some(),
                    holds,
                    "{strength} N, start {i}, {substeps} substeps"
                );
            }
        }
    }
}

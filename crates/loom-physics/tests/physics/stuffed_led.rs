use crate::stuffed::{both, figure, pillow, top};
use crate::{TICK, cube, flat, free, run};
use loom_physics::{Bound, Part, Quat, Soft, SoftId, Vec3, World};

const GIVES: f32 = 0.03;

fn swaying(secs: f32) -> impl Fn(Vec3) -> Vec3 {
    move |at| {
        let bend = Quat::from_rotation_z(0.5 * (secs * 3.0).sin() * (at.y + 0.3));
        bend * at + Vec3::new(0.3 * (secs * 2.0).sin(), 0.8, 0.0)
    }
}

fn off(soft: &Soft, marks: &[(Bound, Vec3)], pose: &dyn Fn(Vec3) -> Vec3) -> f32 {
    let far = |(on, rest): &(Bound, Vec3)| soft.at(on).distance(pose(*rest));
    marks.iter().map(far).fold(0.0, f32::max)
}

fn marks(soft: &Soft) -> Vec<(Bound, Vec3)> {
    let skin = soft.skin().map(|(at, _)| at);
    skin.map(|at| (soft.bind(at), at)).collect()
}

fn lead_through(
    world: &mut World,
    id: SoftId,
    ticks: std::ops::Range<u16>,
    mut each: impl FnMut(&World, f32),
) {
    for tick in ticks {
        let secs = f32::from(tick) * TICK;
        world.lead(id, &swaying(secs), GIVES);
        run(world, 1, &flat);
        each(world, secs);
    }
}

#[test]
fn it_goes_where_its_pose_goes_and_nothing_pulls_it_down() {
    for (name, soft) in both() {
        let marks = marks(&soft);
        let mut world = World::default();
        let id = world.add_soft(soft);
        lead_through(&mut world, id, 0..240, |world, secs| {
            let far = off(world.soft(id).unwrap(), &marks, &swaying(secs));
            assert!(far < 0.006, "{name} is {far} off its pose at {secs}");
        });
    }
}

#[test]
fn it_gives_no_further_from_its_pose_than_it_may() {
    for density in [500.0, 5e3, 1e5] {
        let soft = figure();
        let marks = marks(&soft);
        let mut world = World::default();
        let id = world.add_soft(soft);
        let load = Part {
            density,
            ..cube(0.1).into()
        };
        let load = world.add(free(load, Vec3::Y * 1.5));
        let mut deepest = 0.0_f32;
        lead_through(&mut world, id, 0..240, |world, secs| {
            let far = off(world.soft(id).unwrap(), &marks, &swaying(secs));
            assert!(far < GIVES + 1e-4, "{density}: it gave {far}");
            deepest = deepest.max(far);
        });
        assert!(deepest > 0.01, "{density}: it only gave {deepest}");
        let aside = world.piece(load).unwrap().centre();
        assert!(aside.y < 0.5, "the crate slid off: {aside}");
    }
}

#[test]
fn a_heavy_crate_lies_on_a_pose_no_deeper_than_it_gives() {
    let mut world = World::default();
    let id = world.add_soft(pillow());
    let pose = |at: Vec3| at + Vec3::Y;
    world.lead(id, &pose, GIVES);
    let high = top(&world, id);
    let load = Part {
        density: 2e4,
        ..cube(0.1).into()
    };
    let load = world.add(free(load, Vec3::Y * (high + 0.4)));
    for _ in 0..240 {
        world.lead(id, &pose, GIVES);
        run(&mut world, 1, &flat);
        let foot = world.piece(load).unwrap().centre().y - 0.1;
        assert!(foot > high - GIVES - 0.01, "it sank to {foot} from {high}");
    }
    assert!(world.piece(load).unwrap().asleep());
    for step in 1..60_u8 {
        let pose = |at: Vec3| at + Vec3::Y * (1.0 - f32::from(step) * 0.005);
        world.lead(id, &pose, GIVES);
        run(&mut world, 1, &flat);
    }
    let foot = world.piece(load).unwrap().centre().y - 0.1;
    assert!(foot < high - 0.2, "it hangs in the air at {foot}");
}

#[test]
fn what_is_led_no_more_goes_free_and_takes_its_own_form() {
    for (name, soft) in both() {
        let marks = marks(&soft);
        let mut world = World::default();
        let id = world.add_soft(soft);
        lead_through(&mut world, id, 0..60, |_, _| {});
        run(&mut world, 480, &flat);
        let soft = world.soft(id).unwrap();
        assert!(
            soft.asleep() && soft.centre().y < 0.4,
            "{name} {}",
            soft.centre()
        );
        let (at, turn) = soft.place();
        let far = off(soft, &marks, &|rest| at + turn * rest);
        assert!(far < 0.02, "{name} is {far} off its form");
    }
}

#[test]
fn a_pose_that_is_far_off_or_no_good_does_no_harm() {
    let mut world = World::default();
    let id = world.add_soft(pillow());
    world.lead(id, &|at| at + Vec3::X * 50.0, GIVES);
    run(&mut world, 1, &flat);
    let soft = world.soft(id).unwrap();
    assert!((soft.centre().x - 50.0).abs() < 0.01, "{}", soft.centre());
    world.lead(id, &|_| Vec3::splat(f32::NAN), GIVES);
    world.lead(id, &|at| at, f32::NAN);
    run(&mut world, 30, &flat);
    assert!(world.soft(id).unwrap().centre().is_finite());
    for _ in 0..30 {
        world.lead(id, &|_| Vec3::Y, 0.0);
        run(&mut world, 1, &flat);
    }
    let soft = world.soft(id).unwrap();
    assert!(soft.centre().distance(Vec3::Y) < 0.01, "{}", soft.centre());
    run(&mut world, 300, &flat);
    let soft = world.soft(id).unwrap();
    assert!((soft.volume() - 1.0).abs() < 0.05, "{}", soft.volume());
}

#[test]
fn what_hangs_from_a_pose_pulls_it_no_further_than_it_gives() {
    for density in [300.0, 1e4] {
        let mut world = World::default();
        let id = world.add_soft(pillow());
        let pose = |at: Vec3| at + Vec3::Y * 2.0;
        world.lead(id, &pose, GIVES);
        let load = Part {
            density,
            ..cube(0.1).into()
        };
        let load = world.add(free(load, Vec3::Y * 1.7));
        world.sew(id, load, Vec3::Y * 1.85).unwrap();
        for _ in 0..240 {
            world.lead(id, &pose, GIVES);
            run(&mut world, 1, &flat);
            let up = world.piece(load).unwrap().centre().y;
            assert!((1.7 - up).abs() < GIVES + 0.05, "{density}: it is at {up}");
        }
    }
}

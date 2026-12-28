use crate::stuffed::{HIGH, both, figure, lying, pillow, top};
use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Kind, PieceId, Quat, SoftId, Thing, Vec3, World};
use std::f32::consts::PI;

const GIVES: f32 = 0.03;
const CLEAR: Vec3 = Vec3::new(0.0, HIGH + 0.02 + 0.01, 0.0);

fn weightless() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

fn lead(world: &mut World, id: SoftId, to: Vec3) {
    world.lead(id, &|at| at + to, GIVES);
    run(world, 1, &|_| f32::NAN);
}

fn force(world: &World) -> f32 {
    world.presses().iter().map(|press| press.force).sum()
}

#[test]
fn a_pose_that_stops_short_of_a_thing_does_not_push_it() {
    for substeps in [1, 2, 4, 9] {
        for goes in [0.05, 0.14, 0.149] {
            let mut world = weightless();
            world.substeps = substeps;
            let id = world.add_soft(pillow());
            lead(&mut world, id, Vec3::ZERO);
            let start = Vec3::Y * (HIGH + 0.15 + 0.1);
            let load = world.add(free(cube(0.1), start));
            for up in [goes, goes, goes] {
                lead(&mut world, id, Vec3::Y * up);
                let moved = world.piece(load).unwrap().centre().distance(start);
                assert!(moved < 1e-4, "{substeps} {goes}: pushed {moved} away");
            }
        }
    }
}

#[test]
fn a_pose_that_reaches_a_thing_pushes_it_no_further_than_it_goes() {
    for substeps in [1, 4] {
        let mut world = weightless();
        world.substeps = substeps;
        let id = world.add_soft(pillow());
        lead(&mut world, id, Vec3::ZERO);
        let load = world.add(free(cube(0.1), Vec3::Y * (HIGH + 0.15 + 0.1)));
        lead(&mut world, id, Vec3::Y * 0.2);
        let foot = world.piece(load).unwrap().centre().y - 0.1;
        let high = HIGH + 0.2;
        assert!(
            foot > high - GIVES - 0.01 && foot < high + 0.03,
            "{substeps}: {foot} over {high}"
        );
    }
}

#[test]
fn a_first_pose_wakes_what_sleeps_where_it_is_put() {
    let mut world = World::default();
    let id = world.add_soft(pillow().placed(Vec3::X * 5.0, Quat::IDENTITY));
    let load = world.add(free(cube(0.1), Vec3::Y * 0.1));
    run(&mut world, 120, &flat);
    let before = world.piece(load).unwrap().centre();
    assert!(world.piece(load).unwrap().asleep());
    let pose = |at: Vec3| at + Vec3::new(0.35, 0.1, 0.0);
    world.lead(id, &pose, GIVES);
    run(&mut world, 1, &flat);
    assert!(!world.piece(load).unwrap().asleep(), "it slept on");
    for _ in 0..30 {
        world.lead(id, &pose, GIVES);
        run(&mut world, 1, &flat);
    }
    let moved = world.piece(load).unwrap().centre() - before;
    assert!(moved.x < -0.01, "it stayed inside, {moved} away");

    let (mut world, sleeper) = lying(pillow());
    let id = world.add_soft(figure().placed(Vec3::X * 5.0, Quat::IDENTITY));
    run(&mut world, 1, &flat);
    world.lead(id, &|at| at + Vec3::Y * 0.2, GIVES);
    run(&mut world, 1, &flat);
    assert!(
        !world.soft(sleeper).unwrap().asleep(),
        "a soft one slept on"
    );
}

#[test]
fn a_first_pose_that_only_nudges_it_still_wakes_what_it_leans_on() {
    let mut world = weightless();
    let id = world.add_soft(pillow());
    let load = world.add(free(cube(0.4), Vec3::Y * (HIGH + 0.4 + 0.015)));
    run(&mut world, 60, &|_| f32::NAN);
    assert!(world.piece(load).unwrap().asleep());
    for _ in 0..60 {
        lead(&mut world, id, Vec3::Y * 0.028);
    }
    let up = world.piece(load).unwrap().centre().y - 0.4 - HIGH;
    assert!(up > 0.02, "it slept on, {up} up");
}

fn beside_slab(kind: Kind) -> (World, SoftId, PieceId) {
    let mut world = weightless();
    let mut slab = fixed(block(Vec3::new(2.0, 0.02, 2.0)), Vec3::ZERO);
    slab.kind = kind;
    let slab = world.add(slab);
    let id = world.add_soft(pillow().placed(CLEAR, Quat::IDENTITY));
    run(&mut world, 1, &|_| f32::NAN);
    (world, id, slab)
}

#[test]
fn what_is_put_on_the_far_side_of_a_wall_is_not_pressed_back_through_it() {
    let (mut world, id, _) = beside_slab(Kind::Fixed);
    let soft = world.soft_mut(id).unwrap();
    soft.put(-CLEAR, Quat::from_rotation_x(PI));
    for _ in 0..20 {
        run(&mut world, 1, &|_| f32::NAN);
        assert!(force(&world) < 1e-3, "{} N", force(&world));
    }
    let at = world.soft(id).unwrap().centre();
    assert!(at.distance(-CLEAR) < 1e-3, "{at}");
}

#[test]
fn a_first_pose_on_the_far_side_of_a_thing_does_not_press_it() {
    let (mut world, id, slab) = beside_slab(Kind::Free);
    let over = Quat::from_rotation_x(PI);
    for _ in 0..20 {
        world.lead(id, &|at| over * at - CLEAR, GIVES);
        run(&mut world, 1, &|_| f32::NAN);
        assert!(force(&world) < 1e-3, "{} N", force(&world));
    }
    let at = world.piece(slab).unwrap().centre();
    assert!(at.length() < 1e-3, "{at}");
}

#[test]
fn a_wall_that_is_put_somewhere_acts_as_one_that_was_always_there() {
    let into = CLEAR - Vec3::Y * 0.05;
    let (mut put, id, wall) = beside_slab(Kind::Fixed);
    put.put(wall, into, Quat::IDENTITY);
    let mut always = weightless();
    always.add(fixed(block(Vec3::new(2.0, 0.02, 2.0)), into));
    let other = always.add_soft(pillow().placed(CLEAR, Quat::IDENTITY));
    let [put, always] = [(put, id), (always, other)].map(|(mut world, id)| {
        run(&mut world, 1, &|_| f32::NAN);
        let skin = world.soft(id).unwrap().skin();
        skin.map(|(at, _)| at).collect::<Vec<_>>()
    });
    for (put, always) in put.iter().zip(&always) {
        assert!(put.distance(*always) < 2e-3, "{put} {always}");
    }
}

#[test]
fn a_put_is_known_to_a_saved_world_too() {
    let (mut world, id, _) = beside_slab(Kind::Fixed);
    let soft = world.soft_mut(id).unwrap();
    soft.put(-CLEAR, Quat::from_rotation_x(PI));
    let saved = serde_json::to_string(&world).unwrap();
    let mut world: World = serde_json::from_str(&saved).unwrap();
    run(&mut world, 1, &|_| f32::NAN);
    assert!(force(&world) < 1e-3, "{} N", force(&world));
}

#[test]
fn a_seam_as_far_off_as_a_number_goes_leaves_a_world_that_loads() {
    let most = f32::MAX;
    let places = [
        Vec3::splat(most),
        Vec3::splat(-most),
        Vec3::new(most, -most, most),
        Vec3::X * most,
        Vec3::splat(1e30),
        Vec3::splat(1e6),
        Vec3::splat(-3e5),
        Vec3::Y * 1e3,
    ];
    let turn = Quat::from_rotation_z(0.7) * Quat::from_rotation_x(1.1);
    for (name, soft) in both() {
        for at in places {
            let mut world = World::default();
            let one = world.add_soft(soft.clone().placed(Vec3::Y, turn));
            let other = world.add_soft(soft.clone().placed(Vec3::Y * 3.0, turn));
            let post = world.add(fixed(cube(0.1), Vec3::X * 2.0).placed(Vec3::X * 2.0, turn));
            let load = world.add(free(cube(0.1), Vec3::ZERO).placed(Vec3::X * 4.0, turn));
            let things: [Thing; 3] = [post.into(), load.into(), other.into()];
            for thing in things {
                let sewn = world.sew(one, thing, at);
                assert_eq!(sewn.is_some(), at.abs().max_element() <= 1e6, "{at}");
                for _ in 0..3 {
                    world.step(TICK, &flat);
                    let saved = serde_json::to_string(&world).unwrap();
                    let loaded: Result<World, _> = serde_json::from_str(&saved);
                    assert!(loaded.is_ok(), "{name} {at}: {:?}", loaded.err());
                }
            }
        }
    }
}

#[test]
fn a_crate_that_sleeps_on_a_pillow_stays_there_beside_many_others() {
    let (mut world, id) = lying(pillow());
    let load = world.add(free(cube(0.1), Vec3::Y * (top(&world, id) + 0.11)));
    for i in 0..20_u8 {
        let at = Vec3::new(f32::from(i) * 0.8 - 8.0, 0.1, 3.0);
        world.add_soft(pillow().placed(at, Quat::IDENTITY));
    }
    run(&mut world, 400, &flat);
    let saved = serde_json::to_string(&world).unwrap();
    let mut resumed: World = serde_json::from_str(&saved).unwrap();
    assert!(world.softs().all(|(_, soft)| soft.asleep()));
    for world in [&mut world, &mut resumed] {
        world.push(load, Vec3::X * 2.0, Vec3::ZERO);
        run(world, 60, &flat);
        assert!(world.softs().filter(|(_, soft)| !soft.asleep()).count() < 3);
    }
    assert_eq!(
        serde_json::to_string(&world).unwrap(),
        serde_json::to_string(&resumed).unwrap()
    );
}

fn without(saved: &mut serde_json::Value, names: &[&str]) {
    match saved {
        serde_json::Value::Object(own) => {
            own.retain(|name, _| !names.contains(&name.as_str()));
            own.values_mut().for_each(|own| without(own, names));
        }
        serde_json::Value::Array(own) => own.iter_mut().for_each(|own| without(own, names)),
        _ => {}
    }
}

#[test]
fn a_world_saved_before_there_were_bendy_things_goes_on_as_it_was() {
    let (mut world, _) = lying(pillow());
    world.add(free(cube(0.1), Vec3::Y * 0.6));
    run(&mut world, 20, &flat);
    let mut saved = serde_json::to_value(&world).unwrap();
    without(&mut saved, &["rough", "row", "air"]);
    let saved = saved.to_string();
    assert!(!saved.contains("rough"));
    let mut old: World = serde_json::from_str(&saved).unwrap();
    assert!(old.softs().all(|(_, soft)| !soft.rough));
    for world in [&mut world, &mut old] {
        run(world, 60, &flat);
    }
    let [new, old] = [&world, &old].map(|world| serde_json::to_string(world).unwrap());
    assert_eq!(new, old);
}

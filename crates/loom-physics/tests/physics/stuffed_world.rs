use crate::joints::{centre, doll};
use crate::stuffed::{HIGH, both, figure, lying, pillow, top};
use crate::{TICK, block, cube, fixed, flat, free, none, orb, run, swings, weightless, with_soft};
use loom_physics::{Kind, Piece, Quat, SoftId, Thing, Vec2, Vec3, World};
use std::cell::Cell;

fn hard() -> World {
    let mut world = World::default();
    for i in 0..12_u8 {
        let at = Vec3::new(f32::from(i % 3) * 0.3, 0.3 + f32::from(i) * 0.3, 0.0);
        world.add(free(cube(0.15), at));
    }
    doll(&mut world, Vec3::new(1.5, 1.2, 0.0));
    world
}

fn full() -> (World, SoftId) {
    let mut world = hard();
    let led = world.add_soft(pillow());
    let figure = world.add_soft(figure().placed(Vec3::new(0.2, 4.4, 0.0), Quat::IDENTITY));
    let hook = world.add(free(cube(0.05), Vec3::new(0.2, 4.8, 0.0)));
    world.sew(hook, figure, Vec3::new(0.2, 4.75, 0.0)).unwrap();
    (world, led)
}

fn go(world: &mut World, led: SoftId, ticks: std::ops::Range<u16>) {
    for tick in ticks {
        let up = Vec3::new(-0.5, 0.6 + f32::from(tick) * 0.002, 0.0);
        world.lead(led, &|at| at + up, 0.04);
        run(world, 1, &flat);
    }
}

fn bits(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

#[test]
fn the_same_run_gives_the_same_bits_and_a_saved_one_goes_on() {
    let ((mut one, led), (mut other, _)) = (full(), full());
    go(&mut one, led, 0..100);
    go(&mut other, led, 0..100);
    assert_eq!(bits(&one), bits(&other));
    let mut resumed: World = serde_json::from_str(&bits(&one)).unwrap();
    for world in [&mut one, &mut resumed] {
        go(world, led, 100..160);
        run(world, 60, &flat);
    }
    assert_eq!(bits(&one), bits(&resumed));
    assert_eq!(one.presses(), resumed.presses());
}

#[test]
fn a_soft_piece_far_off_changes_nothing_of_the_hard_ones() {
    let (mut alone, mut beside) = (hard(), hard());
    let far = Vec3::new(50.0, 0.3, 0.0);
    beside.add_soft(figure().placed(far, Quat::IDENTITY));
    run(&mut alone, 200, &flat);
    run(&mut beside, 200, &flat);
    let pieces =
        |world: &World| -> Vec<Piece> { world.pieces().map(|(_, piece)| piece.clone()).collect() };
    assert_eq!(pieces(&alone), pieces(&beside));
}

#[test]
fn a_world_saved_before_there_were_soft_pieces_still_loads() {
    let mut saved = serde_json::to_value(hard()).unwrap();
    saved.as_object_mut().unwrap().remove("softs").unwrap();
    let mut world: World = serde_json::from_value(saved).unwrap();
    let id = world.add_soft(pillow());
    run(&mut world, 10, &flat);
    assert!(world.soft(id).is_some());
}

#[test]
fn a_press_says_where_how_deep_and_how_hard() {
    let (mut world, id) = lying(pillow());
    let before = top(&world, id);
    let load = world.add(free(cube(0.1), Vec3::new(0.1, before + 0.3, 0.05)));
    let mass = world.piece(load).unwrap().mass();
    let mut news = Vec::new();
    let mut deepest = 0.0_f32;
    for _ in 0..300 {
        run(&mut world, 1, &flat);
        let of = world.presses().iter();
        for press in of.filter(|press| press.other == Some(load.into())) {
            assert_eq!(press.soft, id);
            assert!(press.normal.y < -0.8, "into it: {}", press.normal);
            deepest = deepest.max(press.depth);
            news.extend(Some(*press).filter(|press| press.new));
        }
    }
    let first = news.first().unwrap();
    let fell = (2.0 * 9.81 * 0.2_f32).sqrt();
    let speed = first.speed;
    assert!((speed - fell).abs() < 0.3, "{speed} for {fell}");
    let light = 1.0 / (1.0 / mass + 1.0 / world.soft(id).unwrap().mass());
    assert!((first.impulse / first.speed - light).abs() < 0.01);
    let at = first.at;
    assert!(at.distance(Vec3::new(0.1, before, 0.05)) < 0.12, "{at}");
    assert!(deepest > 0.01 && deepest < HIGH, "{deepest}");
    assert!(news.len() < 4, "one landing is told {} times", news.len());
}

#[test]
fn a_press_that_lasts_bears_the_weight_and_a_slide_has_its_speed() {
    let (mut world, id) = lying(pillow());
    let load = free(cube(0.1), Vec3::Y * (top(&world, id) + 0.101));
    let weight = load.mass() * 9.81;
    let load = world.add(load);
    run(&mut world, 25, &flat);
    let of = |world: &World| {
        let mut of = world.presses().iter().copied();
        of.find(|press| press.other == Some(load.into())).unwrap()
    };
    let force: f32 = (0..10)
        .map(|_| {
            world.soft_mut(id).unwrap();
            run(&mut world, 1, &flat);
            of(&world).force * 0.1
        })
        .sum();
    assert!((force / weight - 1.0).abs() < 0.1, "{force} for {weight}");
    world.piece_mut(load).unwrap().velocity = Vec3::X * 2.0;
    run(&mut world, 1, &flat);
    let slide = of(&world).slide;
    assert!((slide - 2.0).abs() < 0.1, "{slide}");
}

#[test]
fn a_press_of_two_soft_things_tells_of_both() {
    let meets = |other: fn(&mut World)| {
        let mut world = weightless();
        let mut soft = pillow().placed(Vec3::Y * 0.1, Quat::IDENTITY);
        soft.throw(-Vec3::Y, Vec3::ZERO);
        world.add_soft(soft);
        other(&mut world);
        let mut told = Vec::new();
        for _ in 0..30 {
            run(&mut world, 1, &none);
            told.extend_from_slice(world.presses());
        }
        let depths = told.iter().map(|press| press.depth);
        (told[0], depths.fold(0.0, f32::max))
    };
    let (_, wall) = meets(|world| {
        world.add(fixed(cube(1.0), -Vec3::Y));
    });
    let (first, both) = meets(|world| {
        let mut soft = pillow().placed(Vec3::Y * -0.1, Quat::IDENTITY);
        soft.throw(Vec3::Y, Vec3::ZERO);
        world.add_soft(soft);
    });
    assert!((both / wall - 2.0).abs() < 0.5, "{both} beside {wall}");
    let light = first.impulse / first.speed;
    assert!((light / pillow().mass() - 0.5).abs() < 0.01, "{light}");
}

#[test]
fn what_is_sewn_hangs_until_it_is_cut() {
    for (name, soft) in both() {
        let mut world = World::default();
        let high = soft.skin().map(|(at, _)| at.y).fold(f32::MIN, f32::max);
        let at = Vec3::Y * (2.0 + high);
        let id = world.add_soft(soft.placed(Vec3::Y * 2.0, Quat::IDENTITY));
        let hook = world.add(fixed(cube(0.05), at));
        let load = world.add(free(cube(0.06), Vec3::Y * 1.5));
        let seam = world.sew(hook, id, at).unwrap();
        world.sew(id, load, Vec3::Y * 1.8).unwrap();
        run(&mut world, 600, &flat);
        assert!(world.soft(id).unwrap().asleep(), "{name} still swings");
        let hangs = centre(&world, load);
        assert!(
            hangs.y > 1.0 && hangs.y < 1.75,
            "{name} holds it at {hangs}"
        );
        assert!(world.unsew(seam) && !world.unsew(seam));
        run(&mut world, 120, &flat);
        assert!(centre(&world, load).y < 0.3, "{name} still holds it");
    }
}

#[test]
fn jointed_bones_carry_the_soft_piece_they_are_sewn_into() {
    let mut world = World::default();
    let up = Vec3::Y * 1.0;
    let id = world.add_soft(figure().placed(up, Quat::IDENTITY));
    let bone = |y: f32| free(block(Vec3::new(0.02, 0.05, 0.02)), up + Vec3::Y * y);
    let (chest, head) = (world.add(bone(0.0)), world.add(bone(0.26)));
    let hold = swings(0.4, 0.4, 0.1);
    world
        .join([chest, head], up + Vec3::Y * 0.13, Vec3::Y, hold)
        .unwrap();
    for (bone, y) in [(chest, 0.0), (head, 0.26)] {
        for off in [Vec3::X, Vec3::Y, Vec3::Z] {
            world.sew(bone, id, up + Vec3::Y * y + off * 0.05).unwrap();
        }
    }
    world.piece_mut(head).unwrap().kind = Kind::Moved;
    for tick in 0..120_u8 {
        let at = up + Vec3::new(f32::from(tick) * 0.005, 0.26, 0.0);
        world.carry(head, at, Quat::IDENTITY, TICK);
        run(&mut world, 1, &flat);
    }
    let soft = world.soft(id).unwrap();
    let place = centre(&world, head) - Vec3::Y * 0.26;
    let centre = soft.centre();
    assert!(centre.distance(place) < 0.15, "{centre} {place}");
    assert!((soft.volume() - 1.0).abs() < 0.02, "{}", soft.volume());
}

#[test]
fn what_sleeps_together_wakes_together() {
    let wakes = |stir: &dyn Fn(&mut World, SoftId, loom_physics::PieceId)| {
        let (mut world, id) = lying(pillow());
        let load = world.add(free(cube(0.1), Vec3::Y * (top(&world, id) + 0.11)));
        run(&mut world, 300, &flat);
        assert!(world.soft(id).unwrap().asleep() && world.piece(load).unwrap().asleep());
        stir(&mut world, id, load);
        run(&mut world, 2, &flat);
        world.soft(id).is_none_or(|soft| !soft.asleep())
            && world.piece(load).is_none_or(|piece| !piece.asleep())
    };
    assert!(!wakes(&|_, _, _| {}), "nothing woke them");
    assert!(wakes(&|world, _, load| world.push(
        load,
        Vec3::Y * 3.0,
        Vec3::ZERO
    )));
    assert!(wakes(&|world, _, load| drop(world.remove(load))));
    assert!(wakes(&|world, id, _| drop(world.remove_soft(id))));
    assert!(wakes(&|world, id, _| world
        .soft_mut(id)
        .unwrap()
        .throw(Vec3::X, Vec3::ZERO)));
    assert!(wakes(&|world, _, _| world.gravity.y = -5.0));
    assert!(wakes(&|world, _, _| world.wake_near(Vec3::ZERO, 0.1)));
    assert!(wakes(&|world, _, _| {
        let mut ball = free(orb(0.05), Vec3::new(-0.45, 0.08, 0.0));
        ball.velocity = Vec3::X * 8.0;
        world.add(ball);
        run(world, 1, &flat);
    }));
}

#[test]
fn names_and_seams_end_with_what_they_name() {
    let (mut world, one) = with_soft(World::default(), pillow());
    let post = world.add(fixed(cube(0.1), Vec3::Y * 3.0));
    let other = world.add(fixed(cube(0.1), Vec3::Y * 4.0));
    assert!(
        world.sew(post, other, Vec3::ZERO).is_none(),
        "both are hard"
    );
    assert!(world.sew(one, one, Vec3::ZERO).is_none(), "both are one");
    assert!(world.sew(post, one, Vec3::splat(f32::NAN)).is_none());
    let seam = world.sew(post, one, Vec3::ZERO).unwrap();
    world.remove(post);
    assert!(!world.unsew(seam), "its piece is gone");
    assert!(world.remove_soft(one).is_some() && world.remove_soft(one).is_none());
    let next = world.add_soft(pillow());
    assert!(world.soft(one).is_none() && world.soft(next).is_some());
    assert_ne!(Thing::from(one), Thing::from(next));
    assert_eq!(world.softs().count(), 1);
}

#[test]
fn what_is_not_a_number_never_gets_into_a_soft_piece() {
    let (nan, bad) = (f32::NAN, Vec3::splat(f32::NAN));
    let mut world = World::default();
    let odd = loom_physics::Soft::stuffed([block(bad), cube(f32::INFINITY)], nan);
    let odd = world.add_soft(odd);
    let mut soft = pillow().placed(bad, Quat::IDENTITY);
    (soft.firmness, soft.damping, soft.drag) = (nan, f32::INFINITY, -1.0);
    soft.throw(bad, bad);
    let id = world.add_soft(soft);
    run(&mut world, 5, &|at: Vec2| {
        if at.x > 0.0 { nan } else { 0.0 }
    });
    world.step(nan, &flat);
    for id in [odd, id] {
        let soft = world.soft(id).unwrap();
        assert!(soft.centre().is_finite() && soft.velocity().is_finite());
    }
}

#[test]
fn steps_of_any_length_hold_a_crate_up() {
    let (mut world, id) = lying(pillow());
    let load = world.add(free(cube(0.1), Vec3::Y * (top(&world, id) + 0.11)));
    for tick in 0..240_u8 {
        let dt = [0.016, 0.004, 0.03, 0.0, 0.009][usize::from(tick % 5)];
        world.step(dt, &flat);
    }
    let foot = centre(&world, load).y - 0.1;
    assert!(
        foot > HIGH && foot < 2.0 * HIGH + 0.01,
        "{}",
        centre(&world, load)
    );
}

#[test]
fn it_asks_for_little_ground_and_none_asleep() {
    let mut world = World::default();
    world.add_soft(pillow().placed(Vec3::Y * 0.1, Quat::IDENTITY));
    let asked = |world: &mut World, ticks: usize| {
        let count = Cell::new(0);
        let ground = |_: Vec2| {
            count.set(count.get() + 1);
            0.0
        };
        run(world, ticks, &ground);
        count.get() / ticks
    };
    let most = asked(&mut world, 20);
    assert!(most < 3000, "{most} places a step");
    run(&mut world, 300, &flat);
    assert_eq!(asked(&mut world, 5), 0);
}

#[test]
fn a_wide_thin_thing_is_made_of_few_places_and_still_lies_on_what_is_under_it() {
    let quilt = loom_physics::Soft::stuffed([block(Vec3::new(1.2, 0.02, 1.0))], 0.05);
    let places = quilt.skin().count();
    assert!(places < 3000, "{places}");
    let (mut world, id) = with_soft(
        World::default(),
        quilt.placed(Vec3::Y * 0.5, Quat::IDENTITY),
    );
    world.add(fixed(cube(0.2), Vec3::Y * 0.2));
    run(&mut world, 90, &flat);
    let skin = world.soft(id).unwrap().skin();
    let low = skin.map(|(at, _)| at.y).fold(f32::MAX, f32::min);
    assert!(low > -0.02 && low < 0.2, "{low}");
    assert!(top(&world, id) > 0.4, "{}", top(&world, id));
}

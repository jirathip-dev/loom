use crate::thick::{DEEP, RATES, bed, kinds, lump, mud, part, pass, places, rests, sizes, tray};
use crate::{TICK, block, dense, fixed, flat, free, orb};
use loom_physics::{Kind, Piece, Quat, Thick, Vec2, Vec3, World};

#[test]
fn it_is_filled_in_only_where_there_is_room() {
    let (world, mut thick) = lump(mud(), Vec3::splat(0.04), Vec3::Y * 0.05);
    let was = thick.volume();
    let again = thick.fill(
        part(Vec3::splat(0.04), Vec3::Y * 0.05),
        Vec3::ZERO,
        &world,
        &flat,
    );
    assert_eq!(again, 0.0);
    assert_eq!(thick.volume(), was);
    let more = thick.fill(
        part(Vec3::splat(0.04), Vec3::new(0.04, 0.05, 0.0)),
        Vec3::ZERO,
        &world,
        &flat,
    );
    assert!(more > 0.3 * was && more < 0.7 * was, "{more} {was}");
}

#[test]
fn what_is_filled_in_elsewhere_leaves_what_is_there_where_it_is() {
    let (world, mut thick) = lump(mud(), Vec3::splat(0.04), Vec3::Y * 0.05);
    let was = places(&thick);
    let form = part(Vec3::splat(0.03), Vec3::new(3.0, 0.05, -2.0));
    assert!(thick.fill(form, Vec3::ZERO, &world, &flat) > 0.0);
    let now = places(&thick);
    assert_eq!(now[..was.len()], was);
    assert!(now[was.len()..].iter().all(|at| (at.x - 3.0).abs() < 0.03));
}

#[test]
fn none_is_put_into_what_stands_there_nor_into_the_ground() {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(0.02, 0.2, 0.2)), Vec3::ZERO));
    world.add_soft(
        crate::drops_soft::stuffed(orb(0.03), 0.03)
            .placed(Vec3::new(0.06, 0.05, 0.0), Quat::IDENTITY),
    );
    let mut thick = Thick::live(mud());
    let half = Vec3::new(0.1, 0.05, 0.05);
    let came = thick.fill(part(half, Vec3::ZERO), Vec3::ZERO, &world, &flat);
    let all = places(&thick);
    assert!(came > 0.0 && !all.is_empty());
    for at in &all {
        assert!(at.y > 0.0 && at.x.abs() > 0.02, "{at}");
        assert!(at.distance(Vec3::new(0.06, 0.05, 0.0)) > 0.029, "{at}");
    }
    let within = thick.fill(
        part(Vec3::splat(0.015), Vec3::Y * 0.1),
        Vec3::ZERO,
        &world,
        &flat,
    );
    assert_eq!(within, 0.0);
}

#[test]
fn there_is_never_more_than_was_asked_for_at_most() {
    let world = World::default();
    let form = part(Vec3::splat(0.3), Vec3::Y * 0.31);
    let mut thick = Thick::live(mud());
    let came = thick.fill(form, Vec3::ZERO, &world, &flat);
    assert!(came <= 2.0001e-3 && came > 1.99e-3, "{came}");
    assert_eq!(thick.fill(form, Vec3::ZERO, &world, &flat), 0.0);
    thick.most = f32::NAN;
    assert_eq!(thick.fill(form, Vec3::ZERO, &world, &flat), 0.0);
}

#[test]
fn what_is_filled_in_round_a_thing_does_not_throw_it() {
    for (name, matter) in kinds() {
        for dt in RATES {
            let mut world = World::default();
            world.add(tray(Vec2::splat(0.1), 0.2));
            let id = world.add(free(dense(orb(0.03), 1200.0), Vec3::Y * 0.03));
            let mut thick = Thick::new(matter, 0.02);
            let half = Vec3::new(0.1, 0.05, 0.1);
            thick.fill(part(half, Vec3::Y * 0.05), Vec3::ZERO, &world, &flat);
            let (mut most, mut high) = (0.0_f32, 0.0_f32);
            for _ in 0..30 {
                pass((&mut world, &mut thick), &flat, dt, dt);
                most = most.max(world.piece(id).unwrap().velocity.length());
                high = high.max(sizes(&thick)[1].y);
            }
            assert!(most < 0.06 && high < 0.11, "{name} {dt}: {most} {high}");
        }
    }
}

#[test]
fn what_is_pressed_flat_between_two_plates_stays_whole_and_comes_free_again() {
    for (name, matter) in kinds() {
        for dt in RATES {
            let told = format!("{name} {dt}");
            let (mut world, mut thick) = bed(matter, 0.025);
            let plate = Piece::new(Kind::Moved, [block(Vec3::new(0.135, 0.02, 0.135))]);
            let at = |high: f32| Vec3::Y * (high + 0.02);
            let id = world.add(plate.placed(at(DEEP + 0.02), Quat::IDENTITY));
            let was = thick.volume();
            let mut high = DEEP + 0.02;
            while high > 0.002 {
                high = f32::max(high - 0.6 * dt, 0.001);
                world.carry(id, at(high), Quat::IDENTITY, dt);
                pass((&mut world, &mut thick), &flat, dt, dt);
            }
            let [low, top] = sizes(&thick);
            assert_eq!(thick.volume(), was, "{told}");
            assert!(
                low.min_element() > -0.155 && low.y > -0.0105,
                "{told}: {low}"
            );
            assert!(top.x.max(top.z) < 0.155, "{told}: {top}");
            world.carry(id, at(0.4), Quat::IDENTITY, dt);
            pass((&mut world, &mut thick), &flat, dt, dt);
            world.remove(id);
            rests((&mut world, &mut thick), dt, 6.0, &told);
            let [low, top] = sizes(&thick);
            assert_eq!(thick.volume(), was, "{told}");
            assert!(
                low.min_element() > -0.146 && low.y > -0.0105,
                "{told}: {low}"
            );
            assert!(top.x.max(top.z) < 0.146, "{told}: {top}");
        }
    }
}

#[test]
fn it_goes_on_from_a_far_place_as_near_the_middle() {
    let far = Vec3::new(4096.0, 0.0, -2048.0);
    let ends = [Vec3::ZERO, far].map(|from| {
        let (mut world, mut thick) = lump(mud(), Vec3::splat(0.04), from + Vec3::Y * 0.1);
        world.add(free(dense(orb(0.03), 2000.0), from + Vec3::Y * 0.25));
        pass((&mut world, &mut thick), &flat, TICK, 0.5);
        sizes(&thick).map(|at| at - from)
    });
    let off = ends[0].iter().zip(&ends[1]).map(|(a, b)| a.distance(*b));
    let off = off.fold(0.0, f32::max);
    assert!(off < 1e-3, "{off}");
}

fn heap(thick: &mut Thick, world: &World, x: f32) {
    let form = part(Vec3::new(0.05, 0.04, 0.05), Vec3::new(x, 0.041, 0.0));
    assert!(thick.fill(form, Vec3::ZERO, world, &flat) > 0.0);
}

#[test]
fn what_lies_on_one_lump_rests_whatever_another_in_the_same_world_bears() {
    for (name, matter) in kinds() {
        for dt in RATES {
            let mut world = World::default();
            let mut both = [-0.3, 0.3].map(|x| {
                let mut thick = Thick::live(matter);
                heap(&mut thick, &world, x);
                let ball = free(dense(orb(0.03), 1000.0), Vec3::new(x, 0.115, 0.0));
                (thick, world.add(ball))
            });
            let mut left = 4.0;
            while left > 0.0 {
                world.step(dt, &flat);
                for (thick, _) in &mut both {
                    thick.step(dt, &mut world, &flat);
                }
                left -= dt;
            }
            for (thick, id) in &both {
                assert!(thick.asleep(), "{name} {dt}: it still moves");
                assert!(world.piece(*id).unwrap().asleep(), "{name} {dt}");
            }
        }
    }
}

#[test]
fn a_plank_across_two_lumps_or_half_on_a_box_comes_to_rest() {
    for (name, matter) in kinds() {
        for (dt, boxed) in RATES
            .into_iter()
            .flat_map(|dt| [false, true].map(|own| (dt, own)))
        {
            let told = format!("{name} {dt} {boxed}");
            let mut world = World::default();
            let mut thick = Thick::live(matter);
            heap(&mut thick, &world, 0.08);
            if boxed {
                let stand = Vec3::new(0.03, 0.04, 0.05);
                world.add(fixed(block(stand), Vec3::new(-0.08, stand.y, 0.0)));
            } else {
                heap(&mut thick, &world, -0.08);
            }
            let plank = dense(block(Vec3::new(0.12, 0.01, 0.03)), 800.0);
            let id = world.add(free(plank, Vec3::Y * 0.1));
            rests((&mut world, &mut thick), dt, 6.0, &told);
            assert!(world.piece(id).unwrap().asleep(), "{told}");
            let at = world.piece(id).unwrap().centre();
            assert!((0.08..0.096).contains(&at.y), "{told}: {at}");
        }
    }
}

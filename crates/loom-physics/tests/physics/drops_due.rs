use crate::drops::{DROP, NONE, dropped, only, pass_over, still};
use crate::drops_kept::bits;
use crate::{TICK, block, fixed, flat};
use loom_physics::{Drops, Rain, Vec2, Vec3, World};

fn tap(rate: f32) -> Rain {
    Rain::new(Vec3::new(3.0, 50.0, 0.0), Vec2::ZERO, rate, [DROP; 2])
}

fn names(drops: &Drops) -> Vec<u32> {
    drops.beads().map(|bead| bead.name).collect()
}

fn lying(rough: bool, most: u32) -> Drops {
    let mut drops = dropped(Vec3::Y * 0.002, DROP, Vec3::ZERO);
    drops.rough = rough;
    pass_over(&mut drops, &World::default(), 30, &flat);
    drops.most = most;
    drops
}

#[test]
fn what_is_gone_makes_room_from_then_on_and_not_before() {
    for (rough, rate) in [(false, 240.0), (true, 60.0)] {
        let step = 1.0 / rate;
        for (share, dries) in [
            (0.25, false),
            (0.9, false),
            (0.3, true),
            (1.5, false),
            (1.2, true),
        ] {
            let mut drops = lying(rough, 2);
            let at = Vec3::new(1.0, if dries { 0.0 } else { 9.0 }, 0.0);
            let radius = if dries { 6e-5 } else { DROP };
            let other = drops.add(at, radius, Vec3::ZERO).unwrap();
            if dries {
                pass_over(&mut drops, &World::default(), 1, &flat);
                drops.dries = 1e-5 / (step * share);
            } else {
                drops.falls = step * share;
            }
            drops.rain.push(tap(rate));
            drops.step(step, &World::default(), &flat);
            let left = if share < 1.0 {
                vec![0, 2]
            } else {
                vec![other, 2]
            };
            assert_eq!(names(&drops), left, "{rough} {share} {dries}");
        }
    }
}

#[test]
fn no_rain_comes_before_its_time_however_near_that_is() {
    for (rough, rate) in [(false, 240.0), (true, 60.0)] {
        for share in [0.9_f32, 0.9995, 0.99999, 0.999_999] {
            let mut drops = lying(rough, 1);
            drops.rain.push(tap(rate));
            drops.step(share / rate, &World::default(), &flat);
            assert_eq!(names(&drops), [0], "{rough} {share}");
            let mut on = drops.clone();
            drops.rain[0].rate = 0.0;
            for drops in [&mut drops, &mut on] {
                drops.step((1.001 - share) / rate, &World::default(), &flat);
            }
            assert_eq!(names(&drops), [0], "{rough} {share}: it was stopped");
            assert_eq!(names(&on), [1], "{rough} {share}: now it is time");
        }
        let mut drops = lying(rough, 1);
        drops.rain.push(tap(rate));
        for left in [vec![0], vec![], vec![1]] {
            drops.step(0.4 / rate, &World::default(), &flat);
            assert_eq!(names(&drops), left, "{rough}: a change within a step");
            drops.clear();
        }
    }
}

#[test]
fn rain_keeps_time_however_seldom_it_is_and_whatever_the_ticks_are() {
    for rough in [false, true] {
        for (rate, ticks, every) in [
            (1.0, 60_u16, 60_u32),
            (0.001, 60, 60_000),
            (0.7, 50, 500),
            (0.9, 100, 1000),
            (0.1, 144, 1440),
            (3.0, 25, 25),
            (0.01, 1000, 100_000),
        ] {
            let mut drops = still();
            drops.rough = rough;
            drops.falls = 0.5;
            drops.rain.push(tap(rate));
            let due = (f32::from(ticks).recip() * rate).recip();
            let mut came = Vec::new();
            for tick in 1..=every {
                let before = names(&drops).last().copied();
                drops.step(1.0 / f32::from(ticks), &World::default(), &NONE);
                let now = names(&drops).last().copied();
                if now > before {
                    came.push((tick, now.unwrap()));
                }
            }
            let what = format!("{rough} {rate} {ticks}: {came:?}");
            assert_eq!(came.last().unwrap().0, every, "{what}");
            for (tick, name) in &came {
                let right = u16::try_from(name + 1).map(f32::from).unwrap() * due;
                let tick = u16::try_from(*tick).map_or(right, f32::from);
                assert!((-1e-2..1.01).contains(&(tick - right)), "{what}");
            }
        }
        let mut drops = dropped(Vec3::ZERO, DROP, Vec3::ZERO);
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        world.step(0.0, &flat);
        (drops.rough, drops.falls) = (rough, 700.0);
        pass_over(&mut drops, &world, 699 * 60 + 59, &NONE);
        assert_eq!(drops.beads().count(), 1, "{rough}");
        pass_over(&mut drops, &world, 2, &NONE);
        assert_eq!(drops.beads().count(), 0, "{rough}");
    }
}

#[test]
fn a_drop_that_slows_never_goes_back_however_often_it_is_looked_at() {
    for rough in [false, true] {
        for speed in [0.01, 0.07, 0.2, 1.0] {
            for cling in [0.05, 0.3, 1.0] {
                for parts in [4_u8, 7, 16] {
                    let mut drops = dropped(Vec3::Y * 0.001, 0.001, Vec3::new(speed, -0.1, 0.0));
                    drops.rough = rough;
                    drops.liquid.cling = cling;
                    let mut whole = drops.clone();
                    let what = format!("{rough} {speed} {cling} {parts}");
                    let mut before = only(&drops);
                    for _ in 0..12 {
                        for _ in 0..parts {
                            let dt = TICK / f32::from(parts);
                            drops.step(dt, &World::default(), &flat);
                            let now = only(&drops);
                            let gone = now.at.x - before.at.x;
                            assert!(now.velocity.x >= 0.0 && gone >= 0.0, "{what}: {now:?}");
                            let most = before.velocity.x.max(now.velocity.x) * dt;
                            assert!(gone <= most * 1.01 + 1e-7, "{what}: {gone} {most}");
                            before = now;
                        }
                        whole.step(TICK, &World::default(), &flat);
                        assert_eq!(only(&drops), only(&whole), "{what}");
                    }
                    assert!(before.at.x > 0.0, "{what}");
                }
            }
        }
    }
}

#[test]
fn drops_that_were_kept_apart_join_once_nothing_does() {
    let near = |rough: bool, tension: f32, x: f32, radius: f32| {
        let mut drops = still();
        drops.rough = rough;
        drops.liquid.tension = tension;
        for x in [-x, x] {
            drops.add(Vec3::new(x, 0.005, 0.0), radius, Vec3::ZERO);
        }
        drops
    };
    let ridge = |at: Vec2| if at.x.abs() < 0.005 { 1.0 } else { 0.0 };
    for rough in [false, true] {
        for on_ground in [false, true] {
            let mut world = World::default();
            let wall = fixed(block(Vec3::new(0.005, 0.5, 0.5)), Vec3::Y * 0.5);
            let id = (!on_ground).then(|| world.add(wall));
            let ground: &dyn Fn(Vec2) -> f32 = if on_ground { &ridge } else { &flat };
            let mut drops = near(rough, 1.0, 0.0052, 0.005);
            pass_over(&mut drops, &world, 60, ground);
            assert_eq!(drops.beads().count(), 2);
            let mut other: Drops = serde_json::from_str(&bits(&drops)).unwrap();
            id.map(|id| world.remove(id));
            pass_over(&mut drops, &world, 3, &flat);
            assert_eq!(drops.beads().count(), 1, "{rough} {on_ground}");
            pass_over(&mut other, &world, 3, &flat);
            assert_eq!(bits(&drops), bits(&other));
        }
        for (x, radius, thicker) in [(0.0043, 0.0038, true), (0.0041, 0.00362, false)] {
            let mut drops = near(rough, 0.072, x, radius);
            pass_over(&mut drops, &World::default(), 120, &flat);
            assert_eq!(drops.beads().count(), 2, "they can take in no more");
            if thicker {
                drops.liquid.tension = 0.09;
            } else {
                drops.dries = 1e-4;
            }
            pass_over(&mut drops, &World::default(), 30, &flat);
            assert_eq!(drops.beads().count(), 1, "{rough} {thicker}: now they can");
        }
    }
}

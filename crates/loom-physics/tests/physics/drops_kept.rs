use crate::drops::{DROP, dropped, hover, only, pass, slope, still};
use crate::{TICK, cube, fixed, flat};
use loom_physics::{Drops, Frame, Landing, Liquid, Quat, Rain, Shape, Vec2, Vec3, World};
use std::cell::Cell;

pub(crate) fn stormy(live: bool) -> (World, Drops) {
    let (mut world, _) = slope(0.5);
    world.add(fixed(
        Shape::Ball { radius: 0.05 },
        Vec3::new(0.1, 1.2, 0.0),
    ));
    let mut drops = if live {
        Drops::live()
    } else {
        Drops::default()
    };
    let mut rain = Rain::new(Vec3::Y * 1.6, Vec2::splat(0.2), 300.0, [0.0005, 0.002]);
    rain.velocity = Vec3::NEG_Y * 5.0;
    let tap = Rain::new(Vec3::new(0.1, 1.4, 0.0), Vec2::ZERO, 3.0, [0.002; 2]);
    drops.rain = vec![rain, tap];
    drops.wind = Vec3::X;
    (world, drops)
}

pub(crate) fn bits(drops: &Drops) -> String {
    serde_json::to_string(drops).unwrap()
}

#[test]
fn the_same_calls_give_the_same_bits_and_a_saved_one_goes_on_as_if_nothing_were() {
    for live in [false, true] {
        let (world, mut one) = stormy(live);
        let (_, mut other) = stormy(live);
        for tick in 0..120 {
            one.step(TICK, &world, &flat);
            other.step(TICK, &world, &flat);
            assert_eq!(one.frame(), other.frame());
            if tick % 25 == 7 {
                other = serde_json::from_str(&bits(&other)).unwrap();
            }
        }
        assert_eq!(bits(&one), bits(&other));
        assert!(one.beads().count() > 100);
    }
}

#[test]
fn a_film_saves_one_frame_each_and_reads_them_in_any_order() {
    let (world, mut drops) = stormy(false);
    let mut saved = Vec::new();
    let mut seen = Vec::new();
    for _ in 0..48 {
        drops.step(1.0 / 24.0, &world, &flat);
        let frame = drops.frame();
        assert_eq!(frame.landings, drops.landings());
        assert_eq!(frame.beads, drops.beads().collect::<Vec<_>>());
        saved.push(serde_json::to_string(&frame).unwrap());
        seen.push(frame);
    }
    for at in [40, 3, 47, 0, 3] {
        let frame: Frame = serde_json::from_str(&saved[at]).unwrap();
        assert_eq!(frame, seen[at]);
    }
    let names = |at: usize| seen[at].beads.iter().map(|bead| bead.name);
    let both = names(30).filter(|name| names(31).any(|own| own == *name));
    assert!(both.count() * 10 > seen[30].beads.len() * 8);
}

#[test]
fn each_landing_is_told_once_with_what_a_sound_and_a_stain_need() {
    let mut world = World::default();
    let hard = world.add(fixed(cube(0.05), Vec3::ZERO));
    let mut drops = dropped(Vec3::new(0.0, 0.25, 0.0), 0.002, Vec3::X * 0.1);
    drops.liquid.tension = 0.8;
    let mut told = Vec::new();
    let mut time = 0.0;
    for _ in 0..60 {
        drops.step(TICK, &world, &flat);
        for landing in drops.landings() {
            told.push((*landing, time + landing.after));
        }
        time += TICK;
    }
    assert_eq!(told.len(), 1, "{told:?}");
    let (landing, when) = told[0];
    assert_eq!(landing.on, Some(loom_physics::Thing::Piece(hard)));
    assert_eq!(landing.normal, Vec3::Y);
    let secs = (2.0_f32 * 0.198 / 9.81).sqrt();
    assert!((when - secs).abs() < 0.003, "{when} and not {secs}");
    assert!((landing.speed - secs * 9.81).abs() < 0.03, "{landing:?}");
    assert!((landing.slide - 0.1).abs() < 0.005, "{landing:?}");
    let weight = 4.0 / 3.0 * std::f32::consts::PI * 8e-9 * 1000.0;
    assert!((landing.impulse / (weight * landing.speed) - 1.0).abs() < 1e-3);
    assert!(landing.wide > landing.radius && landing.wide < 0.02);
    assert!(landing.volume() > 0.0 && landing.volume() <= weight / 1000.0 * 1.001);
    let saved = serde_json::to_string(&landing).unwrap();
    assert_eq!(landing, serde_json::from_str(&saved).unwrap());
    hover(&mut drops, &world, 1);
    assert_eq!(drops.landings(), []);
}

#[test]
fn every_drop_that_comes_lands_and_is_told() {
    let world = World::default();
    let mut drops = still();
    drops.liquid.tension = 10.0;
    let rain = Rain::new(Vec3::Y * 0.5, Vec2::splat(5.0), 200.0, [0.001, 0.002]);
    drops.rain.push(rain);
    let mut landings = pass(&mut drops, &world, 120);
    drops.rain[0].rate = 0.0;
    landings.extend(pass(&mut drops, &world, 60));
    assert!((399..=400).contains(&landings.len()), "{}", landings.len());
    let mut names: Vec<u32> = landings.iter().map(|landing| landing.drop).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), landings.len(), "each once");
    assert!(landings[0].at.distance(Vec3::new(-5.0, 0.0, -5.0)) < 1e-3);
    for corner in [
        Vec2::ONE,
        Vec2::new(-1.0, 1.0),
        Vec2::new(1.0, -1.0),
        -Vec2::ONE,
    ] {
        let own = |landing: &&Landing| {
            let at = Vec2::new(landing.at.x, landing.at.z) * corner;
            at.min_element() > 0.0
        };
        let count = landings.iter().filter(own).count();
        assert!((85..=115).contains(&count), "{corner}: {count}");
    }
    let small = landings
        .iter()
        .filter(|landing| landing.radius < 0.0015)
        .count();
    assert!((170..=230).contains(&small), "{small}");
    let first: f32 = landings.iter().map(|landing| landing.after).sum();
    let mean = first / landings.iter().map(|_| 1.0).sum::<f32>();
    assert!(
        (mean - TICK * 0.5).abs() < TICK * 0.1,
        "spread in time: {mean}"
    );
}

#[test]
fn a_live_frame_never_holds_more_than_its_limit_and_goes_on_raining() {
    let (world, mut drops) = stormy(true);
    assert!(drops.rough && drops.most == 2000 && drops.dries > 2e-4);
    drops.most = 400;
    drops.dries = 0.0;
    for rain in &mut drops.rain {
        rain.rate *= 3.0;
    }
    let mut burst = 0;
    for tick in 0..600 {
        let landings = pass(&mut drops, &world, 1);
        let count = drops.beads().count();
        assert!(count <= 400, "{count}");
        if tick > 300 {
            assert!(count > 300, "{count}");
            assert!(!landings.is_empty(), "{tick}");
            let away = drops.beads().filter(|bead| bead.normal.is_none());
            burst += away.filter(|bead| bead.radius < 0.0005).count();
        }
    }
    assert!(burst > 300, "one a frame at the least: {burst}");
    for most in [0, 1] {
        drops.most = most;
        pass(&mut drops, &world, 60);
        assert!(drops.beads().count() <= usize::try_from(most).unwrap());
    }
}

#[test]
fn where_there_is_no_room_the_one_that_lay_longest_goes_and_none_that_falls() {
    let world = World::default();
    let mut drops = still();
    drops.most = 3;
    let mut names = Vec::new();
    for x in [0.0, 0.1, 0.2] {
        names.push(
            drops
                .add(Vec3::new(x, 0.01, 0.0), DROP, Vec3::ZERO)
                .unwrap(),
        );
        pass(&mut drops, &world, 10);
    }
    let last = drops.add(Vec3::Y * 9.0, DROP, Vec3::ZERO).unwrap();
    let left: Vec<u32> = drops.beads().map(|bead| bead.name).collect();
    assert_eq!(left, [names[1], names[2], last]);
    drops.clear();
    for _ in 0..3 {
        assert!(drops.add(Vec3::Y * 9.0, DROP, Vec3::ZERO).is_some());
    }
    assert!(drops.add(Vec3::Y * 9.0, DROP, Vec3::ZERO).is_none());
}

#[test]
fn what_lies_dries_a_small_one_first() {
    let world = World::default();
    let mut drops = still();
    for (x, radius) in [(0.0, 0.0005), (0.1, 0.002)] {
        drops.add(Vec3::new(x, 0.003, 0.0), radius, Vec3::ZERO);
    }
    pass(&mut drops, &world, 60);
    assert_eq!(drops.beads().count(), 2);
    drops.dries = 0.0005;
    pass(&mut drops, &world, 90);
    let left = only(&drops).radius;
    assert!((left - 0.00125).abs() < 2e-5, "{left}");
    pass(&mut drops, &world, 180);
    assert_eq!(drops.beads().count(), 0);
}

#[test]
fn the_smaller_setting_does_as_the_other_does_with_less() {
    let ways = [false, true].map(|rough| {
        let (world, _) = slope(0.6);
        let mut drops = dropped(crate::drops::on_slope(0.6, -0.35), 0.003, Vec3::ZERO);
        drops.rough = rough;
        hover(&mut drops, &world, 30);
        only(&drops).at
    });
    assert!(ways[0].distance(ways[1]) < 0.01, "{ways:?}");
    let asked = [false, true].map(|rough| {
        let mut drops = dropped(Vec3::Y * 0.02, 0.002, Vec3::NEG_Y * 8.0);
        drops.rough = rough;
        let count = Cell::new(0_u32);
        drops.step(TICK, &World::default(), &|_| {
            count.set(count.get() + 1);
            0.0
        });
        (drops.beads().count(), count.get())
    });
    assert!(asked[1].0 < asked[0].0 && asked[1].0 > 1, "{asked:?}");
    assert!(asked[1].1 < asked[0].1, "{asked:?}");
}

#[test]
fn a_drop_asks_for_little_ground() {
    let asked = |high: f32, live: bool| {
        let mut drops = if live {
            Drops::live()
        } else {
            Drops::default()
        };
        for i in 0..100_u16 {
            let at = Vec3::new(f32::from(i), high, 0.0);
            drops.add(at, 0.0005, Vec3::NEG_Y * 0.1);
        }
        let world = World::default();
        pass(&mut drops, &world, 10);
        let count = Cell::new(0_u32);
        drops.step(TICK, &world, &|_| {
            count.set(count.get() + 1);
            0.0
        });
        count.get()
    };
    let lies = asked(0.001, false);
    assert_eq!(lies, 500, "one that lies asks how high and how steep it is");
    assert!(asked(50.0, false) <= 4400, "{}", asked(50.0, false));
    assert!(asked(50.0, true) <= 1100, "{}", asked(50.0, true));
}

#[test]
fn a_pause_changes_nothing_and_a_long_tick_counts_as_a_twentieth() {
    let (world, mut drops) = stormy(false);
    pass(&mut drops, &world, 20);
    let before = drops.beads().collect::<Vec<_>>();
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        drops.step(dt, &world, &flat);
        assert_eq!(drops.beads().collect::<Vec<_>>(), before, "{dt}");
        assert_eq!(drops.landings(), []);
    }
    let mut other = drops.clone();
    drops.step(9.0, &world, &flat);
    other.step(0.05, &world, &flat);
    assert_eq!(bits(&drops), bits(&other));
}

#[test]
fn whatever_numbers_it_is_given_it_stays_sound_and_loads_again() {
    let bad = [0.0, -1.0, 1e-38, 1e30, f32::MAX, f32::NAN, f32::INFINITY];
    for (i, of) in bad.into_iter().enumerate() {
        for (j, other) in bad.into_iter().enumerate() {
            let (mut world, mut drops) = stormy(false);
            world.gravity = Vec3::new(0.0, if of.is_finite() { other } else { -9.81 }, 0.0);
            world.step(0.0, &flat);
            drops.liquid = Liquid {
                density: of,
                tension: other,
                viscosity: of,
                cling: other,
            };
            drops.wind = Vec3::splat(of);
            drops.dries = if i == j { of } else { 0.0 };
            drops.most = 300;
            drops.rain[0].at = Vec3::new(of, 2.0, 0.0);
            drops.rain[0].half = Vec2::splat(other);
            drops.rain[0].radius = [of, other];
            drops.rain[0].velocity = Vec3::splat(other);
            drops.rain[1].rate = other;
            drops.add(Vec3::Y * 1.3, other, Vec3::splat(of));
            pass(&mut drops, &world, 10);
            for bead in drops.beads() {
                assert!(bead.matrix().is_finite(), "{of} {other}: {bead:?}");
            }
            let mut again: Drops = serde_json::from_str(&bits(&drops))
                .unwrap_or_else(|error| panic!("{of} {other}: {error}"));
            pass(&mut again, &world, 2);
        }
    }
    let mut drops = still();
    assert!(drops.add(Vec3::NAN, DROP, Vec3::ZERO).is_none());
    assert!(drops.add(Vec3::ZERO, f32::INFINITY, Vec3::ZERO).is_none());
    assert!(drops.add(Vec3::ZERO, DROP, Vec3::splat(f32::NAN)).is_none());
}

#[test]
fn a_bead_is_drawn_as_wide_as_it_lies_and_as_a_ball_while_it_falls() {
    let (world, _) = slope(0.6);
    let mut drops = dropped(Vec3::Y * 1.02, 0.0005, Vec3::ZERO);
    let ball = only(&drops);
    let across = |way: Vec3| ball.matrix().transform_vector3(way).length();
    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
        assert!((across(way) - 0.0005).abs() < 1e-8);
    }
    hover(&mut drops, &world, 20);
    let bead = only(&drops);
    let up = Quat::from_rotation_z(-0.6) * Vec3::Y;
    let top = bead.matrix().transform_point3(Vec3::Y);
    assert!(top.distance(bead.at + up * bead.high) < 1e-6);
    let half = 2.0 / 3.0 * std::f32::consts::PI * bead.wide * bead.wide * bead.high;
    assert!(
        (half / bead.volume() - 1.0).abs() < 1e-3,
        "as much as it was"
    );
}

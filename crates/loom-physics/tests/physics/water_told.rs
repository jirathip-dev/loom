use crate::water::{BASE, Ground, THICK, cup, deep, pass};
use crate::{TICK, block, fixed, flat, none, orb, weightless};
use loom_physics::{Kind, Part, Splash, Tap, Vec3, Water, World};

fn volume(of: &Splash) -> f32 {
    4.0 / 3.0 * std::f32::consts::PI * of.radius.powi(3)
}

fn sheet_at(at: Vec3, layers: f32, grain: f32) -> Part {
    let half = Vec3::new(1.5 * grain, 0.5 * layers * grain, 1.5 * grain);
    Part {
        at,
        ..block(half).into()
    }
}

#[test]
fn what_lands_once_is_told_of_once_and_is_no_more_than_fell() {
    let ground: Ground = &flat;
    for (speed, grain) in [(1.0, 0.006), (4.0, 0.006), (4.0, 0.003), (9.0, 0.006)] {
        for layers in [1.0, 4.0] {
            for high in [0.004, 0.02, 0.2] {
                for dt in [TICK, 1.0 / 24.0, 1.0 / 120.0] {
                    let mut world = World::default();
                    let mut water = Water::new(grain);
                    let at = Vec3::Y * (high + 0.5 * layers * grain);
                    let form = sheet_at(at, layers, grain);
                    let came = water.fill(form, Vec3::NEG_Y * speed, &world, ground);
                    let splashes = pass((&mut world, &mut water), ground, dt, 20);
                    let told = format!("{speed} {grain} {layers} {high} {dt}");
                    let hits: f32 = splashes.iter().map(volume).sum();
                    assert!(hits < 1.4 * came, "{told}: {hits} {came}");
                    assert!(hits > 0.3 * came, "{told}: {hits} {came}");
                    let due = (speed * speed + 2.0 * 9.81 * high).sqrt();
                    let first = splashes[0];
                    assert!((first.speed / due - 1.0).abs() < 0.12, "{told}: {first:?}");
                    assert!(first.normal.y > 0.99 && first.slide < 0.1 * due, "{told}");
                    let push: f32 = splashes.iter().map(|own| own.impulse).sum();
                    assert!(push < 1.5 * came * 1000.0 * due, "{told}: {push}");
                }
            }
        }
    }
}

#[test]
fn a_jet_on_a_wall_or_a_ball_is_told_of_as_much_as_it_is() {
    let wall = block(Vec3::new(0.01, 0.2, 0.2));
    for (on, face) in [(wall, 0.09), (orb(0.05), 0.05)] {
        for speed in [2.0, 6.0] {
            let mut world = weightless();
            let id = world.add(fixed(on, Vec3::X * 0.1));
            let mut water = Water::live();
            water.most = 1.0;
            let tap = Tap::new(Vec3::X * (0.1 - face), 0.006, Vec3::X * speed);
            water.taps.push(tap);
            water.taps[0].at.x -= 0.03;
            let splashes = pass((&mut world, &mut water), &none, TICK, 30);
            let hits = splashes.iter().filter(|own| own.on == Some(id.into()));
            let all: f32 = hits.clone().map(volume).sum();
            let came = water.volume();
            assert!(
                all > 0.3 * came && all < 1.6 * came,
                "{on:?} {speed}: {all} {came}"
            );
            let fastest = hits.map(|own| own.speed).fold(0.0, f32::max);
            assert!((fastest / speed - 1.0).abs() < 0.1, "{fastest}");
        }
    }
}

#[test]
fn water_that_comes_aslant_to_a_floor_is_told_with_both_its_speeds() {
    let ground: Ground = &flat;
    for slide in [0.5, 2.0, 5.0] {
        let mut world = World::default();
        let mut water = Water::live();
        let form = sheet_at(Vec3::Y * 0.03, 2.0, 0.006);
        water.fill(form, Vec3::new(slide, -3.0, 0.0), &world, ground);
        let first = pass((&mut world, &mut water), ground, TICK, 4)[0];
        assert!(
            (first.slide - slide).abs() < 0.1 * slide + 0.05,
            "{first:?}"
        );
        assert!((first.speed - 3.05).abs() < 0.3, "{first:?}");
    }
}

fn pool(wide: f32) -> (World, Water) {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, wide, 0.2, THICK));
    let mut water = Water::live();
    water.most = 1e-3;
    water.fill(deep(wide, 0.03), Vec3::ZERO, &world, &none);
    pass((&mut world, &mut water), &none, TICK, 40);
    (world, water)
}

#[test]
fn what_falls_aslant_into_a_level_pool_is_told_by_the_way_out_of_the_pool() {
    let (world, water) = pool(0.06);
    for slide in [0.0, 0.5, 1.5] {
        for fall in [1.0, 3.0] {
            for half in [0.003, 0.009] {
                let (mut world, mut water) = (world.clone(), water.clone());
                let high = BASE + 0.036 + 0.03 * fall;
                let back = -slide * 0.03;
                let form = Part {
                    at: Vec3::new(back, high + half, 0.0),
                    ..block(Vec3::new(half, half, half)).into()
                };
                water.fill(form, Vec3::new(slide, -fall, 0.0), &world, &none);
                let splashes = pass((&mut world, &mut water), &none, TICK, 5);
                let into = splashes.iter().find(|own| own.water).unwrap();
                let told = format!("{slide} {fall} {half}: {into:?}");
                assert!(into.normal.y > 0.95, "{told}");
                assert!(
                    (into.slide - slide).abs() < 0.3 * slide + 0.2 * fall,
                    "{told}"
                );
                let due = (fall * fall + 2.0 * 9.81 * 0.03 * fall).sqrt();
                assert!((into.speed / due - 1.0).abs() < 0.25, "{told}");
            }
        }
    }
}

#[test]
fn what_falls_into_a_pool_is_told_of_once() {
    let (mut world, mut water) = pool(0.06);
    let was = water.volume();
    let form = Part {
        at: Vec3::Y * (BASE + 0.1),
        ..block(Vec3::splat(0.009)).into()
    };
    let came = water.fill(form, Vec3::NEG_Y * 2.0, &world, &none);
    let splashes = pass((&mut world, &mut water), &none, TICK, 15);
    let into = splashes.iter().filter(|own| own.water).map(volume);
    let into: f32 = into.sum();
    assert!(into > 0.2 * came && into < 1.5 * came, "{into} {came}");
    assert!((water.volume() - was - came).abs() < 1e-9);
}

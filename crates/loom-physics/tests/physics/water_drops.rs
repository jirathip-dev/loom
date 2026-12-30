use crate::drops::{still, wet};
use crate::drops_soft::{leaf, sheet};
use crate::water::{BASE, Ground, THICK, cup, deep, pass};
use crate::wet::lasting;
use crate::{TICK, block, flat, none};
use loom_physics::{
    Drops, Kind, Landing, Part, Quat, Rain, Soak, Soft, Splash, Tap, Vec2, Vec3, Water, World,
};

const WIDE: f32 = 0.03;

fn pool(water: Water, depth: f32) -> (World, Water) {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, WIDE, 0.1, THICK));
    let mut water = water;
    water.most = 1e-3;
    water.fill(deep(WIDE, depth), Vec3::ZERO, &world, &none);
    (world, water)
}

fn step(
    (world, water, drops): (&mut World, &mut Water, &mut Drops),
    ground: Ground,
    dt: f32,
) -> (Vec<Landing>, Vec<Splash>) {
    pass((world, water), ground, dt, 1);
    drops.step(dt, world, ground);
    let was = water.volume() + wet(drops);
    water.mix(drops);
    let now = water.volume() + wet(drops);
    assert!((now - was).abs() < 1e-4 * was, "{was} {now}");
    let into = water.splashes().iter().filter(|own| own.water);
    (drops.landings().to_vec(), into.copied().collect())
}

fn kinds() -> [Drops; 2] {
    let mut live = Drops::live();
    live.dries = 0.0;
    [still(), live]
}

#[test]
fn a_drop_that_falls_into_water_splashes_there_and_never_comes_to_the_bottom() {
    let (world, water) = pool(Water::live(), 0.024);
    for speed in [0.5, 3.0, 5.0, 9.0, 20.0] {
        for radius in [0.0005, 0.001, 0.0025] {
            for slide in [0.0, 1.0] {
                for (drops, dt) in kinds().into_iter().zip([TICK, 1.0 / 24.0]) {
                    let told = format!("{speed} {radius} {slide} {dt}");
                    let (mut world, mut water) = (world.clone(), water.clone());
                    let mut drops = drops;
                    let was = water.volume();
                    let from = Vec3::new(-slide * 0.02, BASE + 0.045, 0.0);
                    drops.add(from, radius, Vec3::new(slide, -speed, 0.0));
                    let came = wet(&drops);
                    let mut into = Vec::new();
                    for _ in 0..4 {
                        let all = (&mut world, &mut water, &mut drops);
                        let (lands, own) = step(all, &none, dt);
                        assert!(lands.is_empty(), "{told}: {lands:?}");
                        into.extend(own);
                    }
                    assert_eq!(drops.beads().count(), 0, "{told}");
                    let more = water.volume() - was;
                    assert!((more - came).abs() < 0.01 * came + 1e-10, "{told}: {more}");
                    assert_eq!(into.len(), 1, "{told}");
                    let own = into[0];
                    let due = (speed * speed + 2.0 * 9.81 * 0.017_f32).sqrt();
                    assert!((own.speed / due - 1.0).abs() < 0.2, "{told}: {own:?}");
                    assert!(own.normal.y > 0.85, "{told}: {own:?}");
                    assert!((own.radius - radius).abs() < 1e-6 && own.impulse > 0.0);
                    assert!((own.at.y - BASE - 0.027).abs() < 0.008, "{told}: {own:?}");
                    assert!(own.after <= dt, "{told}: {own:?}");
                }
            }
        }
    }
}

#[test]
fn rain_and_what_bursts_from_it_go_into_a_puddle_and_land_beside_it() {
    let ground: Ground = &flat;
    for grain in [0.006, 0.003] {
        let mut world = World::default();
        let mut water = Water::new(grain);
        water.rough = grain > 0.005;
        let form = Part {
            at: Vec3::Y * 0.012,
            ..block(Vec3::new(0.02, 0.012, 0.02)).into()
        };
        water.fill(form, Vec3::ZERO, &world, ground);
        pass((&mut world, &mut water), ground, TICK, 40);
        let mut drops = still();
        let mut rain = Rain::new(Vec3::Y * 0.3, Vec2::splat(0.12), 400.0, [0.0006, 0.0015]);
        rain.velocity = Vec3::NEG_Y * 7.0;
        drops.rain.push(rain);
        let was = water.volume();
        let (mut lands, mut into) = (0, 0);
        for _ in 0..15 {
            let places = water.skin().places;
            let all = (&mut world, &mut water, &mut drops);
            let (own, splashes) = step(all, ground, TICK);
            for land in &own {
                let over = places.iter().filter(|at| {
                    let off = (**at - land.at).with_y(0.0);
                    off.length() < 0.6 * grain && at.y > 0.5 * grain
                });
                assert_eq!(over.count(), 0, "{grain}: {land:?}");
            }
            lands += own.len();
            into += splashes.len();
        }
        assert!(lands > 5 && into > 2, "{grain}: {lands} {into}");
        assert!(water.volume() > was, "{grain}");
    }
}

#[test]
fn a_drop_with_no_room_in_the_water_falls_through_it_and_lands_once() {
    let (mut world, mut water) = pool(Water::live(), 0.024);
    water.most = water.volume();
    let was = water.volume();
    let mut drops = still();
    drops.add(Vec3::Y * (BASE + 0.04), 0.0015, Vec3::NEG_Y * 0.3);
    let mut lands = 0;
    for _ in 0..12 {
        lands += step((&mut world, &mut water, &mut drops), &none, TICK)
            .0
            .len();
    }
    assert!((water.volume() - was).abs() < 1e-3 * 2.2e-7);
    assert_eq!(lands, 1);
    water.most *= 1.5;
    for _ in 0..2 {
        step((&mut world, &mut water, &mut drops), &none, TICK);
    }
    assert_eq!(drops.beads().count(), 0);
}

#[test]
fn drops_of_all_sizes_become_water_as_far_as_there_is_room_and_no_further() {
    for grain in [0.003, 0.006] {
        for radius in [0.0004, 0.003, 0.008, 0.012] {
            for share in [0.5, 1.0, 2.5] {
                let told = format!("{grain} {radius} {share}");
                let (mut world, mut water) = pool(Water::new(grain), 0.024);
                let was = water.volume();
                let own = 4.18879 * radius * radius * radius;
                water.most = was + share * own;
                let mut drops = still();
                for x in [-0.01, 0.01] {
                    drops.add(Vec3::new(x, BASE + 0.045, 0.0), radius, Vec3::NEG_Y);
                }
                water
                    .taps
                    .push(Tap::new(Vec3::Y * 0.2, 0.002, Vec3::NEG_Y * 0.1));
                let mut most = was;
                for _ in 0..5 {
                    step((&mut world, &mut water, &mut drops), &none, TICK);
                    most = most.max(water.volume());
                }
                let whole = grain * grain * grain;
                assert!(most <= water.most + 0.02 * whole, "{told}: {most}");
                let took = most - was;
                let due = if share < 1.0 { 0.0 } else { own };
                assert!(took > due - 0.02 * whole - 0.01 * own, "{told}: {took}");
            }
        }
    }
}

#[test]
fn no_water_is_lost_where_there_is_no_room_for_more_drops() {
    let ground: Ground = &flat;
    for rains in [false, true] {
        let mut world = World::default();
        let mut drops = still();
        drops.most = 60;
        for at in 0..60_u8 {
            let (x, z) = (f32::from(at % 10), f32::from(at / 10));
            drops.add(
                Vec3::new(0.5 + x * 0.02, 0.003, z * 0.02),
                0.001,
                Vec3::ZERO,
            );
        }
        if rains {
            let over = Rain::new(
                Vec3::new(1.0, 0.3, 0.0),
                Vec2::splat(0.1),
                600.0,
                [0.0006, 0.0015],
            );
            drops.rain.push(over);
        }
        let mut water = Water::live();
        for x in [0.0, 0.05, 0.1] {
            let form = Part {
                at: Vec3::new(x, 0.08, 0.0),
                ..block(Vec3::splat(0.003)).into()
            };
            water.fill(form, Vec3::NEG_Y, &world, ground);
        }
        let came = water.volume();
        for _ in 0..20 {
            step((&mut world, &mut water, &mut drops), ground, TICK);
            assert!(drops.beads().count() <= 60);
        }
        if !rains {
            assert!((water.volume() - came).abs() < 1e-10);
            drops.most = 100;
            for _ in 0..3 {
                step((&mut world, &mut water, &mut drops), ground, TICK);
            }
            assert!(water.volume() < 0.5 * came, "{}", water.volume());
        }
    }
}

#[test]
fn drops_under_a_cloth_or_a_leaf_do_not_become_the_water_on_it() {
    let ends = [-0.05, -0.025, 0.0, 0.025, 0.05];
    let rim = ends
        .into_iter()
        .flat_map(|x| [(x, -0.05), (x, 0.05), (-0.05, x), (0.05, x)]);
    let rim = rim.map(|(x, z)| Vec3::new(x, 0.0, z));
    let cloth = rim.fold(sheet(0.05), Soft::held);
    let mut board = leaf(0.1, 0.1, 0.001, 4).held(Vec3::X * 0.1);
    board.firmness = 3e8;
    let board = board.placed(Vec3::new(-0.05, 0.3, 0.0), Quat::IDENTITY);
    for soft in [cloth.placed(Vec3::Y * 0.3, Quat::IDENTITY), board] {
        for radius in [0.0005, 0.001, 0.0015, 0.002] {
            let mut world = World::default();
            let id = world.add_soft(soft.clone());
            let mut water = Water::live();
            let form = Part {
                at: Vec3::Y * 0.312,
                ..block(Vec3::new(0.018, 0.009, 0.018)).into()
            };
            water.fill(form, Vec3::ZERO, &world, &none);
            water.most = 1.0;
            pass((&mut world, &mut water), &none, TICK, 25);
            let was = water.volume();
            let mut drops = still();
            for x in [-0.008, 0.0, 0.008] {
                let low = world.soft(id).unwrap().skin();
                let low = low.map(|own| own.0.y).fold(f32::INFINITY, f32::min);
                let at = Vec3::new(x, low - radius - 0.002, 0.0);
                drops.add(at, radius, Vec3::Y * 0.8);
            }
            let mut hung = 0;
            for _ in 0..12 {
                step((&mut world, &mut water, &mut drops), &none, TICK);
                assert!(water.volume() < was + 1e-11, "{radius}");
                hung += drops.beads().filter(|own| own.on.is_some()).count();
            }
            assert!(hung >= 3, "{radius}: {hung}");
        }
    }
}

#[test]
fn what_hits_something_all_by_itself_wets_it_in_that_tick() {
    let ground: Ground = &flat;
    for speed in [0.5, 1.0, 2.0, 4.0] {
        for soak in [Soak::default(), Soak::hard()] {
            let mut world = World::default();
            let mut water = Water::live();
            let form = Part {
                at: Vec3::Y * (0.004 + 0.4 * speed * TICK),
                ..block(Vec3::splat(0.003)).into()
            };
            let came = water.fill(form, Vec3::NEG_Y * speed, &world, ground);
            let (mut drops, mut wetness) = (still(), lasting(soak));
            let mut touched = false;
            for _ in 0..10 {
                pass((&mut world, &mut water), ground, TICK, 1);
                drops.step(TICK, &world, ground);
                wetness.step(TICK, &mut drops, &world, ground);
                let wets = !water.touches().is_empty();
                water.mix(&mut drops);
                wetness.dip(&mut water, &world, ground);
                let all = water.volume() + wet(&drops) + wetness.volume();
                assert!((all / came - 1.0).abs() < 2e-3, "{speed}: {all} {came}");
                if wets && !touched {
                    touched = true;
                    assert!(wetness.volume() > 0.0, "{speed}: it stayed dry");
                }
            }
            assert!(touched, "{speed}");
            assert_eq!(water.volume(), 0.0, "{speed}: it is no drop");
        }
    }
}

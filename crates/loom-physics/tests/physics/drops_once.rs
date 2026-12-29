use crate::drops::{DROP, NONE, Scene, dropped, pass, pass_by, still};
use crate::drops_kept::{bits, stormy};
use crate::{TICK, block, fixed, flat};
use loom_physics::{Drops, Rain, Vec2, Vec3, World};

const PACES: [(bool, f32); 2] = [(false, 240.0), (true, 60.0)];

pub(crate) fn alike(start: &Drops, scene: Scene, dt: f32, ticks: u16, parts: &[u16]) -> usize {
    let (world, ground) = scene;
    let run = |parts: u16| {
        let (mut drops, short) = (start.clone(), dt / f32::from(parts));
        let each = (0..ticks).map(|_| {
            let mut told = Vec::new();
            for part in 0..parts {
                drops.step(short, world, ground);
                let own = drops.landings().iter();
                told.extend(own.map(|own| (own.drop, own.at, f32::from(part) * short + own.after)));
                assert!(drops.beads().count() <= usize::try_from(drops.most).unwrap());
            }
            (told, drops.frame().beads, bits(&drops))
        });
        each.collect::<Vec<_>>()
    };
    let whole = run(1);
    for parts in parts {
        for (tick, (one, other)) in whole.iter().zip(run(*parts)).enumerate() {
            let (told, own) = (one.0.iter(), other.0.iter());
            let saved = !parts.is_power_of_two() || one.2 == other.2;
            assert!(
                one.0.len() == other.0.len() && one.1 == other.1 && saved,
                "{parts} {tick}"
            );
            let same = told
                .zip(own)
                .all(|(a, b)| (a.0, a.1) == (b.0, b.1) && (a.2 - b.2).abs() < 1e-5);
            assert!(same, "{parts} {tick}: {:?} not {:?}", other.0, one.0);
        }
    }
    whole.iter().map(|own| own.0.len()).sum()
}

pub(crate) fn landed_alike(start: &Drops, world: &World, dt: f32, ticks: u16) -> usize {
    alike(start, (world, &NONE), dt, ticks, &[2, 3, 4, 5, 6, 7, 8])
}

#[test]
fn the_same_time_gives_the_same_bits_whatever_the_ticks_are() {
    for live in [false, true] {
        let (world, mut drops) = stormy(live);
        for (dt, ticks, parts) in [
            (0.05, 10, [3, 6, 12]),
            (TICK, 40, [2, 4, 8]),
            (TICK * 2.0, 20, [2, 5, 16]),
        ] {
            let landed = alike(&drops, (&world, &flat), dt, ticks, &parts);
            assert!(landed > 50, "{landed}");
        }
        (drops.most, drops.liquid.cling) = (150, 0.05);
        assert!(alike(&drops, (&world, &flat), TICK, 60, &[8]) > 100);
        for (high, speed) in [(0.009, 7.0), (0.014, 1.0), (0.003, 0.0), (0.12, 3.0)] {
            let mut drops = dropped(Vec3::Y * high, 0.001, Vec3::NEG_Y * speed);
            (drops.most, drops.rough) = (1, live);
            alike(
                &drops,
                (&World::default(), &flat),
                TICK * 2.0,
                1,
                &[2, 4, 8, 16],
            );
        }
    }
}

fn low_rain(x: f32, rate: f32, over: f32, speed: f32) -> Rain {
    let at = Vec3::new(x, 0.001 + over, 0.0);
    let mut rain = Rain::new(at, Vec2::splat(20.0), rate, [0.001; 2]);
    rain.velocity = Vec3::NEG_Y * speed;
    rain
}

#[test]
fn rain_that_lands_as_it_comes_is_told_once_at_any_rate() {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(200.0, 0.5, 30.0)), Vec3::NEG_Y * 0.5));
    for (rough, _) in PACES {
        for rate in [25_u16, 48, 50, 75, 90, 100, 144, 165, 1000] {
            for (share, over, speed) in [
                (1.0, 0.0, 1.0),
                (1.0, 0.001, 1.0),
                (1.0, 0.0, 0.0),
                (0.5, 0.0, 1.0),
                (3.0, 0.0, 1.0),
                (0.7, 1e-5, 3.0),
            ] {
                let mut drops = still();
                drops.rough = rough;
                drops.liquid.tension = 1.0;
                let every = f32::from(rate) * share;
                drops.rain = vec![
                    low_rain(0.0, every, over, speed),
                    low_rain(100.0, every * 2.0, over, speed),
                ];
                let dt = f32::from(rate).recip();
                let mut landed = pass_by(&mut drops, (&world, &NONE), dt, 50);
                drops.rain.clear();
                landed.extend(pass_by(
                    &mut drops,
                    (&world, &NONE),
                    dt,
                    usize::from(rate) / 20 + 1,
                ));
                landed.sort_unstable_by_key(|own| own.drop);
                let landed: Vec<_> = landed.iter().map(|own| (own.drop, own.at)).collect();
                let lie = drops.beads().map(|bead| (bead.name, bead.at));
                let lie: Vec<(u32, Vec3)> = lie.collect();
                let what = format!("{rough} {rate} {share} {over} {speed}");
                assert!(lie.len() > 50, "{what}: {}", lie.len());
                assert_eq!(landed, lie, "{what}");
            }
        }
    }
}

#[test]
fn a_drop_let_go_where_a_tick_ends_lands_and_is_told_once() {
    let ways = [(6e-4, 9.0), (0.0021, 9.0), (0.5, 0.0022), (0.5, 0.004)];
    for (rough, pace) in PACES {
        let mut again = 0;
        for speed in [0.6_f32, 1.0, 2.0, 4.0, 8.0] {
            for (under, wall) in ways {
                let mut world = World::default();
                let shelf = block(Vec3::new(0.05, 0.05, 1.0));
                world.add(fixed(shelf, Vec3::new(-0.05, -0.05, 0.0)));
                let floor = block(Vec3::new(5.0, 0.05, 1.0));
                world.add(fixed(floor, Vec3::Y * (-0.05 - under)));
                world.add(fixed(block(Vec3::ONE), Vec3::X * (1.0 + wall)));
                let from = Vec3::new(-0.01, 0.001, 0.0);
                let mut drops = dropped(from, 0.001, Vec3::new(speed, -0.1, 0.0));
                drops.rough = rough;
                drops.liquid.cling = 0.0;
                drops.liquid.viscosity = 1e-5;
                again += landed_alike(&drops, &world, pace.recip(), 40) - 1;
            }
        }
        assert!(again > 5, "{rough}: {again} let go and landed");
    }
}

#[test]
fn what_dries_where_a_tick_ends_makes_room_at_one_time() {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(30.0, 0.5, 30.0)), Vec3::NEG_Y * 0.5));
    for (rough, pace) in PACES {
        for parts in 2..=8_u8 {
            for at in 1..parts {
                let mut drops = dropped(Vec3::X, 6e-5, Vec3::ZERO);
                drops.rough = rough;
                pass(&mut drops, &world, 1);
                let every = pace * f32::from(parts) / f32::from(at);
                drops.dries = 1e-5 * every;
                drops.most = 1;
                let mut rain = low_rain(0.0, every, 0.0, 1.0);
                rain.radius = [DROP; 2];
                drops.rain.push(rain);
                landed_alike(&drops, &world, pace.recip(), 1);
            }
        }
    }
}

use crate::drops::{DROP, NONE, dropped, only, pass_over, still};
use crate::{block, fixed, flat};
use loom_physics::{Drops, Rain, Vec2, Vec3, World};

fn floating(velocity: Vec3, rough: bool) -> (World, Drops) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world.step(0.0, &flat);
    let mut drops = dropped(Vec3::ZERO, DROP, velocity);
    drops.wind = velocity;
    drops.rough = rough;
    (world, drops)
}

fn running(rough: bool, speed: f32) -> (World, Drops) {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(9.0, 0.5, 9.0)), Vec3::NEG_Y * 0.5));
    let mut drops = dropped(Vec3::Y * 0.002, 0.002, Vec3::new(speed * 2.0, -0.2, 0.0));
    drops.rough = rough;
    drops.liquid.cling = 0.0;
    drops.liquid.tension = 10.0;
    drops.liquid.viscosity = 1e-5;
    pass_over(&mut drops, &world, 2, &NONE);
    (world, drops)
}

#[test]
fn no_time_is_lost_whatever_the_rate_is() {
    for rough in [false, true] {
        for rate in [240.2_f32, 239.8, 60.01, 59.97, 144.0, 90.0, 1000.0] {
            let (world, mut drops) = floating(Vec3::X, rough);
            let mut time = 0.0_f64;
            while time < 20.0 {
                drops.step(1.0 / rate, &world, &NONE);
                time += f64::from(1.0 / rate);
            }
            let off = f64::from(only(&drops).at.x) - time;
            assert!(off.abs() < 1e-4, "{rough} {rate}: off by {off}");
        }
    }
}

#[test]
fn a_drop_that_runs_is_shown_where_it_is_by_the_time_of_the_caller() {
    for rough in [false, true] {
        for rate in [240_u16, 144, 1000] {
            let (world, mut drops) = running(rough, 10.0);
            let dt = 1.0 / f32::from(rate);
            let mut from = only(&drops);
            assert!(from.normal.is_some() && from.velocity.x > 5.0, "{from:?}");
            for _ in 0..rate / 20 {
                drops.step(dt, &world, &NONE);
                let to = only(&drops);
                let even = (to.at.x - from.at.x) / (from.velocity.x * dt);
                assert!((even - 1.0).abs() < 0.05, "{rough} {rate}: {even} {to:?}");
                from = to;
            }
        }
    }
}

#[test]
fn a_wall_put_before_a_drop_that_runs_stops_it_between_steps_too() {
    for rough in [false, true] {
        for before in 0..4 {
            for on_ground in [false, true] {
                let (mut world, mut drops) = running(rough, 10.0);
                let at = only(&drops).at.x + 0.04;
                let tick = |drops: &mut Drops, world: &World, wall: f32| {
                    let ground = |at: Vec2| if at.x > wall { 1.0 } else { f32::NAN };
                    drops.step(1.0 / 960.0, world, &ground);
                };
                for _ in 0..before {
                    tick(&mut drops, &world, 1e3);
                }
                let mut wall = 1e3;
                if on_ground {
                    wall = at;
                } else {
                    let half = Vec3::new(0.005, 1.0, 9.0);
                    world.add(fixed(block(half), Vec3::X * (at + half.x)));
                }
                for _ in 0..30 {
                    tick(&mut drops, &world, wall);
                    let bead = only(&drops);
                    let what = format!("{rough} {before} {on_ground}");
                    assert!(bead.at.x < at + 1e-4, "{what}: {bead:?} past {at}");
                }
                assert!(only(&drops).at.x > at - 0.01);
            }
        }
    }
}

#[test]
fn a_drop_loses_no_time_as_it_lands() {
    for rough in [false, true] {
        for high in [0.0021_f32, 0.004, 0.007, 0.01] {
            let mut world = World::default();
            world.add(fixed(block(Vec3::new(9.0, 0.5, 9.0)), Vec3::NEG_Y * 0.5));
            let mut drops = dropped(Vec3::Y * high, 0.002, Vec3::new(4.0, -1.0, 0.0));
            drops.rough = rough;
            drops.liquid.cling = 0.0;
            drops.liquid.tension = 10.0;
            drops.liquid.viscosity = 1e-5;
            let dt = 1.0 / 480.0;
            let mut landed = false;
            for _ in 0..16 {
                let from = only(&drops);
                drops.step(dt, &world, &NONE);
                landed |= !drops.landings().is_empty();
                let gone = only(&drops).at.x - from.at.x;
                assert!(gone > 1.9 * dt, "{rough} {high}: it stood still, {gone}");
            }
            assert!(landed);
        }
    }
}

#[test]
fn rain_that_is_stopped_taken_away_or_moved_sends_none_from_before() {
    let ways: [fn(&mut Drops); 3] = [
        |drops| drops.rain[0].rate = 0.0,
        |drops| drops.rain.clear(),
        |drops| drops.rain[0].at.x = 5.0,
    ];
    for (i, change) in ways.into_iter().enumerate() {
        for rough in [false, true] {
            for rate in [120_u16, 1000] {
                let mut drops = still();
                drops.rough = rough;
                drops.most = 1;
                drops.add(Vec3::Y * 0.002, DROP, Vec3::ZERO);
                pass_over(&mut drops, &World::default(), 30, &flat);
                let lies = only(&drops).name;
                let rain = Rain::new(Vec3::Y * 9.0, Vec2::ZERO, 75.0, [DROP; 2]);
                drops.rain.push(rain);
                let dt = 1.0 / f32::from(rate);
                let mut time = 0.0;
                while time + dt < 0.0126 {
                    drops.step(dt, &World::default(), &flat);
                    time += dt;
                }
                change(&mut drops);
                for _ in 0..rate / 50 {
                    drops.step(dt, &World::default(), &flat);
                    let bead = only(&drops);
                    let what = format!("{i} {rough} {rate}: {bead:?}");
                    assert!(bead.name == lies || (i == 2 && bead.at.x > 4.0), "{what}");
                }
                assert_eq!(only(&drops).name == lies, i < 2);
            }
        }
    }
}

#[test]
fn a_drop_falls_for_as_long_as_it_is_let() {
    for mut drops in [Drops::default(), Drops::live()] {
        drops.dries = 0.0;
        drops.add(Vec3::Y * 200.0, 0.0005, Vec3::ZERO);
        drops.liquid.tension = 10.0;
        let mut other = drops.clone();
        other.falls = 10.0;

        let landings = pass_over(&mut drops, &World::default(), 60 * 60, &flat);
        assert!(landings.len() == 1 && drops.beads().count() == 1);
        for (ticks, left) in [(597, 1), (6, 0)] {
            assert_eq!(pass_over(&mut other, &World::default(), ticks, &NONE), []);
            assert_eq!(other.beads().count(), left);
        }
    }
}

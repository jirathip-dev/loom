use crate::drops::NONE;
use crate::drops::{DROP, dropped, only, pass_over, slope, still};
use crate::drops_once::landed_alike;
use crate::{TICK, block, fixed};
use loom_physics::{Bead, Drops, Rain, Vec2, Vec3, World};

const HALF: Vec3 = Vec3::new(1.0, 0.05, 1.0);

fn hanging(rough: bool, count: u8, gap: f32) -> (World, Drops) {
    let mut world = World::default();
    world.add(fixed(block(HALF), Vec3::Y * HALF.y));
    let mut drops = still();
    drops.rough = rough;
    for i in 0..count {
        let at = Vec3::new(f32::from(i) * 0.05, -0.001, 0.0);
        drops.add(at, 0.001, Vec3::Y * 0.1).unwrap();
    }
    world.add(fixed(block(HALF), Vec3::NEG_Y * (HALF.y + gap)));
    pass_over(&mut drops, &world, 30, &NONE);
    let hangs = |bead: Bead| bead.normal == Some(Vec3::NEG_Y);
    assert!(drops.beads().count() == usize::from(count) && drops.beads().all(hangs));
    (world, drops)
}

#[test]
fn drops_that_let_go_and_burst_in_one_step_keep_to_the_limit() {
    for rough in [false, true] {
        for gap in [0.002_05, 0.0025, 0.003] {
            for count in [1_u8, 2, 5] {
                for over in [0_u8, 1, 4, 100] {
                    let (world, mut drops) = hanging(rough, count, gap);
                    drops.most = (count + over).into();
                    drops.liquid.tension = 1e-6;
                    let landed = landed_alike(&drops, &world, TICK, 8);
                    let what = format!("{rough} {gap} {count} {over}: {landed}");
                    assert!(landed >= usize::from(count), "{what}");
                    assert!(over < 100 || landed > usize::from(count) * 3, "{what}");
                }
            }
        }
    }
}

#[test]
fn a_drop_that_lets_go_or_starts_to_run_gives_way_to_none_and_one_that_lies_does() {
    for rough in [false, true] {
        for rate in [60_u16, 144, 240, 1000] {
            for (runs, lies) in [(false, false), (false, true), (true, false)] {
                let (world, mut drops) = if runs {
                    let mut drops = dropped(Vec3::Y * 1.02, 0.001, Vec3::ZERO);
                    drops.rough = rough;
                    drops.liquid.cling = 1.0;
                    (slope(0.5).0, drops)
                } else {
                    hanging(rough, 1, 0.5)
                };
                if lies {
                    drops.add(Vec3::Y * 0.1015, DROP, Vec3::ZERO);
                }
                pass_over(&mut drops, &world, 60, &NONE);
                let before = drops.frame();
                pass_over(&mut drops, &world, 5, &NONE);
                assert_eq!(drops.frame(), before, "all lie");
                drops.most = u32::from(lies) + 1;
                drops.liquid.cling = 0.0;
                drops.liquid.tension = if runs { 0.072 } else { 1e-3 };
                let at = Vec3::new(0.3, 5.0, 0.0);
                drops.rain.push(Rain::new(at, Vec2::ZERO, 300.0, [DROP; 2]));
                for _ in 0..=(rate / 50) {
                    drops.step(1.0 / f32::from(rate), &world, &NONE);
                }
                let names: Vec<u32> = drops.beads().map(|bead| bead.name).collect();
                let left = if lies { vec![0, 2] } else { vec![0] };
                assert_eq!(names, left, "{rough} {rate} {runs}");
                assert!(lies || only(&drops).velocity.length() > 0.01);
            }
        }
    }
}

#[test]
fn who_gives_way_does_not_hang_on_the_ticks() {
    for rough in [false, true] {
        for gap in [0.002_05, 0.0025, 0.02] {
            for (most, tension) in [(6, 1e-6), (7, 1e-6), (9, 1e-3), (5, 1e-3)] {
                let (world, mut drops) = hanging(rough, 5, gap);
                drops.add(Vec3::Y * 0.1015, DROP, Vec3::ZERO);
                pass_over(&mut drops, &world, 10, &NONE);
                drops.most = most;
                drops.liquid.tension = tension;
                let mut rain = Rain::new(Vec3::Y * 0.105, Vec2::splat(0.4), 400.0, [0.0005; 2]);
                rain.velocity = Vec3::NEG_Y * 2.0;
                drops.rain.push(rain);
                assert!(landed_alike(&drops, &world, TICK, 20) > 5);
            }
        }
    }
}

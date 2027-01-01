use crate::cloth::{grained, sheet};
use crate::cloth_cross::crosses;
use crate::saved_before::RATES;
use crate::stuffed_turned::saved;
use crate::tearing_twins::{OVER, UP, WIDE, pair_met, tear};
use loom_physics::{Quat, SoftId, Vec3, World};

const MID: f32 = WIDE * 0.5;
const FAST: [f32; 4] = [0.0, 1.0, 3.0, 8.0];

fn steps(seconds: f32, dt: f32) -> u16 {
    let wanted = (seconds / dt).round();
    (0..u16::MAX).find(|i| f32::from(*i) >= wanted).unwrap()
}

fn halves(grain: f32, dt: f32) -> (World, [SoftId; 2]) {
    let mut world = World::default();
    let id = world.add_soft(sheet(WIDE, WIDE, grained(grain)));
    let both = tear(&mut world, id, MID, dt);
    (world, both)
}

fn lands(mut world: World, [lower, upper]: [&[SoftId]; 2], way: (f32, f32)) {
    let (speed, dt) = way;
    for id in upper {
        let own = world.soft_mut(*id).unwrap();
        own.throw(Vec3::NEG_Y * speed, Vec3::ZERO);
    }
    let both = [lower[0], *upper.last().unwrap()];
    let mut met = false;
    for _ in 0..24 {
        for id in lower {
            world.lead(*id, &|at| at, 0.0);
        }
        world.step(dt, &|_| f32::NEG_INFINITY);
        met |= pair_met(&world, both);
        let [one, other] = both.map(|id| world.soft(id).unwrap());
        assert!(!crosses(one, other), "through, {speed} at {dt}");
    }
    assert!(met, "nothing met, {speed} at {dt}");
}

#[test]
fn two_halves_of_one_cloth_meet_once_they_were_apart() {
    for dt in RATES {
        for grain in [0.05, 0.025] {
            let (mut world, [lower, upper]) = halves(grain, dt);
            world.gravity = Vec3::ZERO;
            for i in 1..=steps(1.0, dt) {
                let share = (f32::from(i) * dt * 2.0).min(1.0);
                let by = Vec3::new(-OVER, UP, 0.0) * share;
                world.lead(lower, &|at| at, 0.0);
                world.lead(upper, &|at| at + by, 0.0);
                world.step(dt, &|_| f32::NEG_INFINITY);
            }
            world.gravity = World::default().gravity;
            let kept = saved(&world);
            for speed in FAST {
                for world in [&world, &kept] {
                    lands(world.clone(), [&[lower], &[upper]], (speed, dt));
                }
            }
        }
    }
}

#[test]
fn a_torn_cloth_that_lies_as_one_lands_on_another_such() {
    for dt in RATES {
        for grain in [0.05, 0.025] {
            let [one, other] = [(); 2].map(|()| halves(grain, dt));
            for upper_first in [false, true] {
                let mut world = World::default();
                let mut add = |(from, both): &(World, [SoftId; 2]), at: Vec3| {
                    both.map(|id| {
                        let own = from.soft(id).unwrap().clone();
                        world.add_soft(own.placed(at, Quat::IDENTITY))
                    })
                };
                let over = Vec3::new(-OVER, UP, 0.0);
                let (lower, upper) = if upper_first {
                    let upper = add(&other, over);
                    (add(&one, Vec3::ZERO), upper)
                } else {
                    (add(&one, Vec3::ZERO), add(&other, over))
                };
                for speed in FAST {
                    lands(world.clone(), [&lower, &upper], (speed, dt));
                }
            }
        }
    }
}

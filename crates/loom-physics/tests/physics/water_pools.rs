use crate::drops::{dropped, still, wet};
use crate::drops_soft::sheet;
use crate::water::{BASE, Ground, THICK, cup, deep, pass};
use crate::{TICK, block, fixed, flat, none};
use loom_physics::{Drops, Kind, Part, Quat, Soft, Vec3, Water, World};
use std::f32::consts::FRAC_PI_2;

const WIDE: f32 = 0.03;
const DEEP: f32 = 0.024;

fn curtain() -> Soft {
    let half = WIDE - 0.001;
    let ends = [-1.0, -0.6, -0.2, 0.2, 0.6, 1.0].map(|at| at * half);
    let all = ends
        .iter()
        .flat_map(|x| ends.map(|z| Vec3::new(*x, 0.0, z)));
    let cloth = all.fold(sheet(half), Soft::held);
    cloth.placed(
        Vec3::Y * (BASE + half + 0.001),
        Quat::from_rotation_z(FRAC_PI_2),
    )
}

fn parted(water: &Water, by_cloth: bool) -> (World, [Water; 2]) {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, WIDE, 0.1, THICK));
    if by_cloth {
        world.add_soft(curtain());
    } else {
        let board = block(Vec3::new(0.005, WIDE, WIDE));
        world.add(fixed(board, Vec3::Y * (BASE + WIDE)));
    }
    let sides = [-1.0, 1.0].map(|side| {
        let mut own = water.clone();
        own.most = 1e-3;
        let form = Part {
            at: Vec3::new(side * WIDE * 0.5, BASE + DEEP * 0.5, 0.0),
            ..block(Vec3::new(WIDE * 0.5, DEEP * 0.5, WIDE)).into()
        };
        assert!(own.fill(form, Vec3::ZERO, &world, &none) > 0.0);
        own
    });
    (world, sides)
}

fn turn(
    (world, sides, drops): (&mut World, &mut [Water; 2], &mut Drops),
    [steps, mixes]: [[usize; 2]; 2],
) {
    world.step(TICK, &none);
    for own in steps {
        sides[own].step(TICK, world, &none);
    }
    drops.step(TICK, world, &none);
    for own in mixes {
        sides[own].mix(drops);
    }
}

const ORDERS: [[usize; 2]; 2] = [[0, 1], [1, 0]];

#[test]
fn a_drop_goes_into_the_water_on_its_side_of_a_wall_whichever_is_mixed_first() {
    for (water, off) in [(Water::live(), 0.005), (Water::new(0.004), 0.003)] {
        for (by_cloth, off) in [(true, off), (false, 0.0065)] {
            let (world, sides) = parted(&water, by_cloth);
            for (speed, radius) in [(3.0, 0.001), (0.0, 0.001), (9.0, 0.0005), (3.0, 0.002)] {
                for side in [0, 1] {
                    let mut told = Vec::new();
                    for orders in ORDERS.map(|own| ORDERS.map(|other| [own, other])).concat() {
                        let (mut world, mut sides) = (world.clone(), sides.clone());
                        let x = if side == 0 { -off } else { off };
                        let from = Vec3::new(x, BASE + 0.045, 0.004);
                        let mut drops = dropped(from, radius, Vec3::NEG_Y * speed);
                        let came = wet(&drops);
                        let was = sides.each_ref().map(Water::volume);
                        for _ in 0..if speed > 0.0 { 2 } else { 5 } {
                            turn((&mut world, &mut sides, &mut drops), orders);
                        }
                        let own = format!("{by_cloth} {speed} {radius} {side} {orders:?}");
                        assert_eq!(drops.beads().count(), 0, "{own}");
                        let more = [0, 1].map(|at| sides[at].volume() - was[at]);
                        assert!(
                            (more[side] - came).abs() < 0.01 * came + 2e-11,
                            "{own}: {more:?}"
                        );
                        assert!(
                            more[1 - side].abs() < 0.01 * came + 2e-11,
                            "{own}: {more:?}"
                        );
                        if orders[0] == ORDERS[0] {
                            told.push(serde_json::to_string(&(&world, &sides, &drops)).unwrap());
                        }
                    }
                    assert!(told[0] == told[1], "{by_cloth} {speed} {radius} {side}");
                }
            }
        }
    }
}

#[test]
fn a_drop_that_waits_in_full_water_goes_into_that_and_not_over_through_a_cloth() {
    for mixes in ORDERS {
        for side in [0, 1] {
            let (mut world, mut sides) = parted(&Water::live(), true);
            let was = sides.each_ref().map(Water::volume);
            sides[side].most = was[side];
            let x = if side == 0 { -0.005 } else { 0.005 };
            let mut drops = dropped(Vec3::new(x, BASE + 0.02, 0.004), 0.001, Vec3::ZERO);
            let came = wet(&drops);
            for _ in 0..3 {
                turn((&mut world, &mut sides, &mut drops), [ORDERS[0], mixes]);
                assert_eq!(drops.beads().count(), 1, "{mixes:?} {side}");
            }
            sides[side].most = 1e-3;
            turn((&mut world, &mut sides, &mut drops), [ORDERS[0], mixes]);
            assert_eq!(drops.beads().count(), 0, "{mixes:?} {side}");
            let more = [0, 1].map(|at| sides[at].volume() - was[at]);
            assert!((more[side] - came).abs() < 0.01 * came + 2e-11, "{more:?}");
            assert!(more[1 - side].abs() < 0.01 * came + 2e-11, "{more:?}");
        }
    }
}

#[test]
fn where_two_waters_meet_a_drop_goes_into_the_one_that_has_room() {
    for full in [0, 1] {
        for mixes in ORDERS {
            let mut world = World::default();
            world.add(cup(Kind::Fixed, 0.03, 0.1, THICK));
            let mut sides = [Water::live(), Water::live()];
            for own in &mut sides {
                own.most = 1e-3;
                own.fill(deep(0.03, DEEP), Vec3::ZERO, &world, &none);
            }
            sides[full].most = sides[full].volume();
            let was = sides.each_ref().map(Water::volume);
            let mut drops = dropped(Vec3::Y * (BASE + 0.012), 0.001, Vec3::ZERO);
            let came = wet(&drops);
            turn((&mut world, &mut sides, &mut drops), [ORDERS[0], mixes]);
            assert_eq!(drops.beads().count(), 0, "{full} {mixes:?}");
            let more = sides[1 - full].volume() - was[1 - full];
            assert!(
                (more - came).abs() < 0.01 * came + 2e-11,
                "{full} {mixes:?}: {more}"
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Keeps {
    Nothing,
    Water,
    All,
    Saved,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    Clears,
    ClearsLate,
    Replaces,
}

fn heap(dt: f32) -> (World, Water) {
    let ground: Ground = &flat;
    let mut world = World::default();
    let mut water = Water::live();
    let form = Part {
        at: Vec3::Y * 0.024,
        ..block(Vec3::new(0.03, 0.024, 0.03)).into()
    };
    water.fill(form, Vec3::ZERO, &world, ground);
    pass((&mut world, &mut water), ground, dt, 1);
    (world, water)
}

fn emptied(keeps: Keeps, ends: Ends, dt: f32) -> (String, f32) {
    let ground: Ground = &flat;
    let (mut world, mut water) = heap(dt);
    if keeps == Keeps::Saved {
        let text = serde_json::to_string(&(&world, &water)).unwrap();
        (world, water) = serde_json::from_str(&text).unwrap();
    }
    let kept = match keeps {
        Keeps::Water => Some((World::default(), water.clone())),
        Keeps::All => Some((world.clone(), water.clone())),
        Keeps::Nothing | Keeps::Saved => None,
    };
    match ends {
        Ends::Clears => water.clear(&mut world),
        Ends::ClearsLate => {}
        Ends::Replaces => water = Water::live(),
    }
    let mut drops = dropped(Vec3::Y * (0.05 + 3.0 * dt), 0.001, Vec3::NEG_Y * 6.0);
    let mut low = f32::INFINITY;
    let mut told = Vec::new();
    for tick in 0..3 {
        pass((&mut world, &mut water), ground, dt, 1);
        if ends == Ends::ClearsLate && tick == 0 {
            water.clear(&mut world);
        }
        drops.step(dt, &world, ground);
        water.mix(&mut drops);
        let now = drops.beads().map(|own| own.at.y);
        low = now.fold(low, f32::min);
        told.push(
            serde_json::to_string(&(&world, &water, &drops, drops.landings().len())).unwrap(),
        );
    }
    drop(kept);
    (told.concat(), low)
}

#[test]
fn water_that_was_taken_away_stops_no_drop_whatever_copies_of_it_are_kept() {
    for dt in [TICK, 1.0 / 24.0, 1.0 / 144.0] {
        for ends in [Ends::Clears, Ends::ClearsLate, Ends::Replaces] {
            let (plain, low) = emptied(Keeps::Nothing, ends, dt);
            if dt >= TICK {
                assert!(low < 0.0011, "{ends:?} {dt}: it stopped at {low}");
            }
            for keeps in [Keeps::Water, Keeps::All, Keeps::Saved] {
                let (own, _) = emptied(keeps, ends, dt);
                assert!(own == plain, "{keeps:?} {ends:?} {dt}: it went otherwise");
            }
        }
    }
}

#[test]
fn cleared_water_is_gone_at_once_for_drops_and_a_kept_world_still_has_its_own() {
    let ground: Ground = &flat;
    let (mut world, mut water) = heap(TICK);
    let mut drops = dropped(Vec3::Y * 0.1, 0.001, Vec3::NEG_Y * 6.0);
    let (kept, mut other, mut others) = (world.clone(), water.clone(), drops.clone());
    let was = other.volume();
    water.clear(&mut world);
    drops.step(TICK, &world, ground);
    assert_eq!(drops.landings().len(), 1);
    others.step(TICK, &kept, ground);
    assert_eq!(others.landings(), []);
    other.mix(&mut others);
    assert!(other.volume() > was && others.beads().count() == 0);
}

type Scene = (World, [Water; 2], Drops);

fn rains((world, sides, drops): &mut Scene, tick: u8) {
    let x = if tick.is_multiple_of(2) {
        0.005
    } else {
        -0.005
    };
    drops.add(Vec3::new(x, BASE + 0.05, 0.0), 0.001, Vec3::NEG_Y * 3.0);
    turn((world, sides, drops), [ORDERS[0]; 2]);
    if tick == 6 {
        sides[0].clear(world);
    }
}

#[test]
fn kept_copies_change_nothing_of_how_two_waters_and_their_drops_go_on() {
    let run = |keeps: Keeps| {
        let (world, sides) = parted(&Water::live(), true);
        let mut scene = (world, sides, still());
        let mut kept = Vec::new();
        for tick in 0..12 {
            rains(&mut scene, tick);
            match keeps {
                Keeps::Nothing => {}
                Keeps::Water | Keeps::All => kept.push(scene.clone()),
                Keeps::Saved => {
                    let text = serde_json::to_string(&scene).unwrap();
                    scene = serde_json::from_str(&text).unwrap();
                }
            }
        }
        if keeps == Keeps::All {
            scene.clone_from(&kept[5]);
            for tick in 6..12 {
                rains(&mut scene, tick);
            }
        }
        serde_json::to_string(&scene).unwrap()
    };
    let plain = run(Keeps::Nothing);
    for keeps in [Keeps::Water, Keeps::All, Keeps::Saved] {
        assert!(run(keeps) == plain, "{keeps:?}: it went otherwise");
    }
}

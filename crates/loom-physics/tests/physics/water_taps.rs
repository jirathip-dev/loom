use crate::drops_soft::sheet;
use crate::water::{Ground, pass};
use crate::{TICK, block, drum, fixed, flat, none, orb};
use loom_physics::{Kind, Part, Piece, Quat, Soft, Tap, Vec3, Water, World};
use std::f32::consts::PI;

const HIGH: f32 = 0.5;

fn running(tap: Tap) -> Water {
    let mut water = Water::live();
    water.most = 1.0;
    water.taps.push(tap);
    water
}

fn came(tap: Tap, seconds: usize, dt: f32, world: &mut World) -> f32 {
    let mut water = running(tap);
    let ticks = (1..=u16::MAX)
        .find(|own| f32::from(*own) * dt >= 0.999)
        .unwrap();
    pass((world, &mut water), &none, dt, usize::from(ticks) * seconds);
    water.volume()
}

#[test]
fn a_tap_gives_all_that_goes_through_it_however_slow_or_narrow_it_is() {
    let grain = Water::live().grain();
    let taps = [
        (0.006, 0.05),
        (0.006, 0.01),
        (0.001, 1.5),
        (0.002, 0.4),
        (0.0031, 0.1),
        (0.02, 0.02),
    ];
    for (radius, speed) in taps {
        for dt in [1.0 / 120.0, TICK, 1.0 / 24.0] {
            let tap = Tap::new(Vec3::Y * HIGH, radius, Vec3::NEG_Y * speed);
            let came = came(tap, 2, dt, &mut World::default());
            let due = 2.0 * PI * radius * radius * speed;
            let layer = grain * (2.0 * radius).max(grain) * (2.0 * radius).max(grain);
            assert!(
                (came - due).abs() < 1.3 * layer,
                "{radius} {speed} {dt}: {came} {due}"
            );
        }
    }
}

#[test]
fn a_tap_with_no_opening_or_no_speed_is_shut() {
    for (radius, speed) in [(0.0, 1.0), (0.0, 30.0), (-0.01, 1.0), (0.01, 0.0)] {
        let tap = Tap::new(Vec3::Y * HIGH, radius, Vec3::NEG_Y * speed);
        let came = came(tap, 1, TICK, &mut World::default());
        assert_eq!(came, 0.0, "{radius} {speed}");
    }
}

#[test]
fn a_tap_that_is_opened_wider_gives_no_burst_of_what_it_owed() {
    let mut water = running(Tap::new(Vec3::Y * HIGH, 0.0005, Vec3::NEG_Y));
    let mut world = World::default();
    pass((&mut world, &mut water), &none, TICK, 10);
    let was = water.volume();
    water.taps[0].radius = 0.01;
    pass((&mut world, &mut water), &none, TICK, 3);
    let due = PI * 1e-4 * 3.0 * TICK;
    let layer = 0.006 * 0.02 * 0.02;
    assert!(water.volume() - was < due + layer, "{}", water.volume());
}

fn boards() -> Vec<(Piece, Vec3)> {
    let up = Vec3::Y * HIGH;
    let slab = |half: f32| block(Vec3::new(half, 0.4, 0.4));
    let turn = Quat::from_rotation_y(0.5);
    vec![
        (fixed(slab(0.005), up), Vec3::NEG_X * 0.005),
        (fixed(slab(0.04), up), Vec3::NEG_X * 0.04),
        (
            Piece::new(Kind::Moved, [slab(0.006)]).placed(up, Quat::IDENTITY),
            Vec3::NEG_X * 0.006,
        ),
        (
            Piece::new(Kind::Fixed, [slab(0.005)]).placed(up, turn),
            Vec3::NEG_X * 0.005 / 0.5_f32.cos(),
        ),
    ]
}

#[test]
fn no_water_comes_out_behind_what_stands_before_a_tap() {
    for (board, face) in boards() {
        let (_, turn) = board.place();
        for speed in [2.0, 7.0, 15.0, 40.0] {
            for gap in [0.0, 0.002, 0.007, 0.02] {
                for radius in [0.003, 0.012] {
                    let mut world = World::default();
                    let id = world.add(board.clone());
                    let at = Vec3::Y * HIGH + face - Vec3::X * gap;
                    let mut water = running(Tap::new(at, radius, Vec3::X * speed));
                    for tick in 0..6_u8 {
                        pass((&mut world, &mut water), &none, TICK, 1);
                        let skin = water.skin().places;
                        let far = skin.iter().map(|to| {
                            let own = turn.inverse() * (*to - Vec3::Y * HIGH);
                            let within = own.y.abs() < 0.39 && own.z.abs() < 0.39;
                            if within { own.x } else { f32::NEG_INFINITY }
                        });
                        let far = far.fold(f32::NEG_INFINITY, f32::max);
                        let told = format!("{face} {speed} {gap} {radius} {tick}");
                        assert!(far < 0.0, "{told}: {far}");
                    }
                    assert!(world.piece(id).is_some());
                }
            }
        }
    }
}

#[test]
fn no_water_comes_out_under_the_ground_or_behind_a_cloth_or_a_stem() {
    let ground: Ground = &flat;
    let cloth = |world: &mut World| {
        let ends = [-0.1, -0.05, 0.0, 0.05, 0.1];
        let rim = ends
            .into_iter()
            .flat_map(|x| [(x, -0.1), (x, 0.1), (-0.1, x), (0.1, x)]);
        let rim = rim.map(|(x, z)| Vec3::new(x, 0.0, z));
        let soft = rim.fold(sheet(0.1), Soft::held);
        world.add_soft(soft.placed(Vec3::Y * HIGH, Quat::IDENTITY));
    };
    for speed in [2.0, 7.0, 15.0] {
        for gap in [0.002, 0.007, 0.02] {
            let mut world = World::default();
            let mut water = running(Tap::new(Vec3::Y * gap, 0.006, Vec3::NEG_Y * speed));
            pass((&mut world, &mut water), ground, TICK, 3);
            let low = water.skin().places.into_iter().map(|at| at.y);
            assert!(low.fold(0.0, f32::min) > -0.003, "{speed} {gap}");
            let mut world = World::default();
            cloth(&mut world);
            let mut water = running(Tap::new(Vec3::Y * (HIGH + gap), 0.006, Vec3::NEG_Y * speed));
            pass((&mut world, &mut water), &none, TICK, 1);
            let own = world.softs().next().unwrap().1;
            let least = own.skin().map(|own| own.0.y).fold(f32::INFINITY, f32::min);
            let low = water.skin().places.into_iter().map(|at| at.y);
            let low = low.fold(f32::INFINITY, f32::min);
            assert!(low > least - 0.004, "{speed} {gap}: {low} {least}");
        }
    }
}

#[test]
fn a_tap_flows_freely_out_of_its_own_spout_and_along_a_wall() {
    let at = Vec3::Y * HIGH;
    let (radius, speed) = (0.006, 1.0);
    let due = PI * radius * radius * speed;
    let spout = |up: f32| Part {
        at: at + Vec3::Y * up,
        ..drum(0.02, 0.012).into()
    };
    let wall = Part {
        at: at + Vec3::X * 0.016,
        ..block(Vec3::new(0.005, 0.4, 0.4)).into()
    };
    let things: [(Part, &str); 4] = [
        (spout(0.02), "at its end"),
        (spout(0.018), "just within it"),
        (
            Part {
                at,
                ..orb(0.008).into()
            },
            "in a knob",
        ),
        (wall, "along a wall"),
    ];
    for (part, told) in things {
        let mut world = World::default();
        world.add(Piece::new(Kind::Fixed, [part]));
        let tap = Tap::new(at, radius, Vec3::NEG_Y * speed);
        let came = came(tap, 1, TICK, &mut world);
        assert!(
            came > 0.6 * due && came < 1.05 * due,
            "{told}: {came} {due}"
        );
    }
}

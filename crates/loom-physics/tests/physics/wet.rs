use crate::drops::{DROP, NONE, dropped, on_slope, slope, still, wet};
use crate::drops_kept::stormy;
use crate::drops_soft::{leaf, stuffed};
use crate::{TICK, block, capsule, cube, drum, fixed, flat, orb};
use loom_physics::{
    Cloth, Drops, Panel, Quat, Soak, Soft, Stain, Stains, Thing, Vec2, Vec3, Wetness, World,
};

pub(crate) fn lasting(of: Soak) -> Wetness {
    let mut wetness = Wetness::default();
    wetness.other = Soak { dries: 0.0, ..of };
    wetness
}

pub(crate) type Ground<'a> = &'a dyn Fn(Vec2) -> f32;

pub(crate) fn soak_by(
    (wetness, drops): (&mut Wetness, &mut Drops),
    (world, ground): (&World, Ground),
    dt: f32,
    ticks: usize,
) {
    for _ in 0..ticks {
        drops.step(dt, world, ground);
        wetness.step(dt, drops, world, ground);
    }
}

pub(crate) fn soak(wetness: &mut Wetness, drops: &mut Drops, world: &World, ticks: usize) {
    soak_by((wetness, drops), (world, &NONE), TICK, ticks);
}

pub(crate) fn cloth() -> Soft {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.1, 0.0, z * 0.1));
    let of = Cloth {
        grain: 0.05,
        ..Cloth::default()
    };
    Soft::cloth([Panel::Four(corners)], of)
}

fn many() -> Vec<(&'static str, World, Option<Thing>)> {
    let hard = |shape| {
        let mut world = World::default();
        let id = world.add(fixed(shape, Vec3::Y));
        (world, Some(id.into()))
    };
    let soft = |soft: Soft| {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(soft.placed(Vec3::Y, Quat::IDENTITY));
        world.gravity = Vec3::NEG_Y * 9.81;
        (world, Some(id.into()))
    };
    let each = [
        ("ball", hard(orb(0.05))),
        ("block", hard(cube(0.05))),
        ("post", hard(capsule(0.05, 0.03))),
        ("drum", hard(drum(0.05, 0.05))),
        ("board", hard(block(Vec3::new(0.05, 0.002, 0.05)))),
        ("stuffed ball", soft(stuffed(orb(0.05), 0.03))),
        ("stuffed block", soft(stuffed(cube(0.05), 0.05))),
        ("leaf", soft(leaf(0.1, 0.04, 0.0005, 2))),
        ("cloth", soft(cloth())),
        ("ground", (World::default(), None)),
    ];
    each.map(|(name, (world, on))| (name, world, on)).into()
}

fn all(wetness: &Wetness) -> Vec<Stain> {
    wetness.stains().each().to_vec()
}

#[test]
fn whatever_a_drop_lands_on_is_wet_there_and_nowhere_else_with_no_water_lost() {
    for (name, world, on) in many() {
        let ground = |at: Vec2| {
            if on.is_none() {
                flat(at) + 1.0
            } else {
                f32::NAN
            }
        };
        let mut drops = dropped(Vec3::new(0.012, 1.2, 0.012), DROP, Vec3::ZERO);
        let before = wet(&drops);
        let mut wetness = lasting(Soak::default());
        let both = (&mut wetness, &mut drops);
        soak_by(both, (&world, &ground), TICK, 1500);
        let stains = all(&wetness);
        assert!(!stains.is_empty(), "{name}");
        for stain in &stains {
            assert_eq!(stain.on, on, "{name}");
            assert!(stain.damp.soaked > 0.0, "{name}: {stain:?}");
            let aside = Vec2::new(stain.at.x - 0.012, stain.at.z - 0.012).length();
            assert!(aside < 0.08, "{name}: {stain:?}");
        }
        let now = wet(&drops) + wetness.volume();
        assert!(
            (now / before - 1.0).abs() < 1e-3,
            "{name}: {now} of {before}"
        );
        let lie = drops.beads().filter(|bead| bead.normal.is_some());
        assert_eq!(lie.count(), 0, "{name} drank it");
    }
}

fn drunk(of: Soak, ticks: usize) -> f32 {
    let mut world = World::default();
    world.add(fixed(cube(0.05), Vec3::ZERO));
    let mut drops = dropped(Vec3::Y * 0.052, DROP, Vec3::ZERO);
    let whole = wet(&drops);
    let mut wetness = lasting(of);
    soak(&mut wetness, &mut drops, &world, ticks);
    1.0 - wet(&drops) / whole
}

#[test]
fn it_soaks_in_at_the_speed_of_the_material_and_glass_keeps_a_film() {
    let of = |soaks: f32| Soak {
        soaks,
        ..Soak::default()
    };
    let [slow, fast] = [2e-5, 1e-4].map(|soaks| drunk(of(soaks), 60));
    assert!(slow > 0.02 && fast > 2.5 * slow, "{slow} {fast}");
    assert!(drunk(of(1e-4), 30) < 0.7 * fast);
    let glass = [30, 600].map(|ticks| drunk(Soak::hard(), ticks));
    assert!(
        glass[0] < 0.05 && (glass[0] - glass[1]).abs() < 1e-3,
        "{glass:?}"
    );
}

fn soaked_board(lean: f32, of: Soak, secs: usize) -> Vec<Stain> {
    let (world, _) = slope(lean);
    let mut drops = still();
    drops.liquid.cling = 100.0;
    let aside = Quat::from_rotation_z(-lean) * Vec3::Y * 0.001;
    drops.add(on_slope(lean, 0.0) + aside, 0.0025, Vec3::ZERO);
    let mut wetness = lasting(of);
    soak(&mut wetness, &mut drops, &world, 60 * secs);
    all(&wetness)
}

fn ends(stains: &[Stain]) -> [f32; 2] {
    let each = stains.iter().filter(|own| own.damp.soaked > 0.1);
    let far = each.map(|own| own.at.x);
    far.fold([f32::MAX, f32::MIN], |[low, high], x| {
        [low.min(x), high.max(x)]
    })
}

#[test]
fn it_spreads_evenly_where_it_is_flat_runs_down_where_it_is_steep_and_then_stops() {
    let of = Soak::default();
    let [low, high] = ends(&soaked_board(0.0, of, 40));
    assert!(
        (low + high).abs() < 0.0051 && high - low > 0.009,
        "{low} {high}"
    );
    let [up, down] = ends(&soaked_board(1.2, of, 40));
    assert!(down > -up + 0.009, "{up} {down}");
    let later = ends(&soaked_board(1.2, of, 200));
    assert!(down < 0.08 && later[1] < down + 0.02, "{down} {later:?}");
}

#[test]
fn it_dries_from_the_top_until_nothing_is_wet() {
    let mut world = World::default();
    world.add(fixed(cube(0.05), Vec3::ZERO));
    let mut drops = dropped(Vec3::Y * 0.052, 0.001, Vec3::ZERO);
    let mut wetness = Wetness::default();
    wetness.other.dries = 2e-5;
    soak(&mut wetness, &mut drops, &world, 300);
    let mut last = wetness.volume();
    assert!(last > 0.0);
    for _ in 0..40 {
        soak(&mut wetness, &mut drops, &world, 60);
        let now = wetness.volume();
        assert!(now < last || now == 0.0, "{now} after {last}");
        last = now;
    }
    assert_eq!(all(&wetness), []);
}

#[test]
fn what_is_wet_stays_so_where_it_is_on_a_thing_that_moves_and_turns() {
    let mut world = World::default();
    let id = world.add(fixed(orb(0.05), Vec3::Y));
    let mut drops = dropped(Vec3::Y * 1.06, DROP, Vec3::ZERO);
    let mut wetness = lasting(Soak::default());
    soak(&mut wetness, &mut drops, &world, 600);
    let before = all(&wetness);
    world.put(id, Vec3::X * 3.0, Quat::from_rotation_z(0.4));
    soak(&mut wetness, &mut drops, &world, 1);
    let after = all(&wetness);
    assert_eq!(before.len(), after.len());
    let same = before.iter().zip(&after);
    assert!(same.clone().all(|(a, b)| a.at == b.at && a.on == b.on));
    world.remove(id);
    soak(&mut wetness, &mut drops, &world, 1);
    assert_eq!(all(&wetness), []);
}

pub(crate) fn state(wetness: &Wetness) -> String {
    serde_json::to_string(wetness).unwrap()
}

#[test]
fn the_same_calls_give_the_same_bits_and_a_saved_one_goes_on_as_if_nothing_were() {
    for live in [false, true] {
        let make = || {
            let (world, drops) = stormy(live);
            let wetness = if live {
                Wetness::live()
            } else {
                Wetness::default()
            };
            (world, drops, wetness)
        };
        let (world, mut drops, mut wetness) = make();
        let (_, mut others, mut other) = make();
        for tick in 0..120 {
            soak_by((&mut wetness, &mut drops), (&world, &flat), TICK, 1);
            soak_by((&mut other, &mut others), (&world, &flat), TICK, 1);
            assert_eq!(wetness.stains(), other.stains(), "{live} {tick}");
            if tick % 25 == 7 {
                other = serde_json::from_str(&state(&other)).unwrap();
                others = serde_json::from_str(&serde_json::to_string(&others).unwrap()).unwrap();
            }
        }
        assert_eq!(state(&wetness), state(&other));
        assert!(all(&wetness).len() > 100);
    }
}

#[test]
fn a_film_saves_it_once_a_frame_and_reads_it_in_any_order() {
    let (world, mut drops) = stormy(false);
    let mut wetness = Wetness::default();
    let mut saved = Vec::new();
    for _ in 0..30 {
        let both = (&mut wetness, &mut drops);
        soak_by(both, (&world, &flat), 1.0 / 24.0, 1);
        let stains = wetness.stains();
        saved.push((serde_json::to_string(&stains).unwrap(), stains));
    }
    for at in [20, 3, 29, 0, 3] {
        let (text, seen) = &saved[at];
        assert_eq!(&serde_json::from_str::<Stains>(text).unwrap(), seen);
    }
}

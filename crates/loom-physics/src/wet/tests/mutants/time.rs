use crate::wet::form::Spot;
use crate::wet::patch::Patch;
use crate::wet::{Soak, Wetness};
use crate::{Drops, Kind, Piece, Shape, Thing, World};
use glam::{Vec2, Vec3};

const NONE: fn(Vec2) -> f32 = |_| f32::NAN;
const TICK: f32 = 1.0 / 60.0;
const STILL: Soak = Soak {
    grain: 0.01,
    holds: 4e-4,
    soaks: 0.0,
    spreads: 0.0,
    runs: 0.0,
    dries: 0.0,
};

fn still() -> Wetness {
    Wetness {
        other: STILL,
        ..Wetness::default()
    }
}

fn with(places: &[f32], grain: f32) -> (World, Wetness) {
    let mut world = World::default();
    let mut wetness = still();
    wetness.other.grain = grain;
    more(&mut world, &mut wetness, places, grain);
    (world, wetness)
}

fn more(world: &mut World, wetness: &mut Wetness, places: &[f32], grain: f32) {
    let half = Vec3::splat(8.0);
    let id = world.add(Piece::new(Kind::Fixed, [Shape::Block { half }]));
    let on = Some(Thing::Piece(id));
    wetness.make(on, Soak { grain, ..STILL });
    let mut patch = Patch::new(on, grain, world).unwrap();
    let mut room = 100;
    for (at, soaked) in (0_u8..).zip(places) {
        let x = (f32::from(at) + 0.5) * grain;
        let spot = Spot {
            at: Vec3::new(x, 8.0, 0.5 * grain),
            out: Vec3::Y,
        };
        patch.cover(spot, 0.0, 0.0, (&mut room, &NONE));
        patch.each.last_mut().unwrap().soaked = *soaked;
    }
    wetness.patches.push(patch);
}

fn step(wetness: &mut Wetness, world: &World, dt: f32) {
    wetness.step(dt, &mut Drops::default(), world, &NONE);
}

fn counts(wetness: &Wetness) -> Vec<usize> {
    wetness.patches.iter().map(|own| own.each.len()).collect()
}

#[test]
fn it_goes_in_steps_of_a_sixtieth_and_keeps_what_is_left_over() {
    let world = World::default();
    let mut wetness = still();
    for (dt, steps) in [(TICK, 1), (TICK, 2), (1.0 / 24.0, 4), (1.0 / 24.0, 7)] {
        step(&mut wetness, &world, dt);
        assert_eq!(wetness.steps, steps);
    }
    for _ in 0..54 {
        step(&mut wetness, &world, TICK);
    }
    assert_eq!(wetness.steps, 1);
    let mut rough = Wetness::live();
    for steps in [0, 0, 0, 1, 1, 1, 1, 2] {
        step(&mut rough, &world, TICK);
        assert_eq!(rough.steps, steps);
    }
}

#[test]
fn a_step_takes_as_long_as_it_is() {
    for (rough, by) in [(false, 1.0 / 60.0), (true, 1.0 / 15.0)] {
        let (world, mut wetness) = with(&[4e-4], 0.01);
        let on = wetness.patches[0].on;
        wetness.make(
            on,
            Soak {
                dries: 1e-4,
                ..STILL
            },
        );
        wetness.rough = rough;
        for _ in 0..4 {
            step(&mut wetness, &world, TICK);
        }
        let steps = if rough { 1.0 } else { 4.0 };
        let left = wetness.patches[0].each[0].soaked;
        assert!((left - (4e-4 - 1e-4 * by * steps)).abs() < 1e-9, "{left}");
    }
}

#[test]
fn dry_places_are_forgotten_once_they_are_more_than_half_or_there_is_no_room() {
    for (places, most, count) in [
        (&[1e-4, 0.0, 0.0][..], 100, 1),
        (&[1e-4, 0.0], 100, 2),
        (&[1e-4, 0.0], 2, 1),
        (&[1e-4, 1e-4, 1e-4, 0.0], 100, 4),
    ] {
        let (world, mut wetness) = with(places, 0.01);
        wetness.most = most;
        step(&mut wetness, &world, TICK);
        assert_eq!(counts(&wetness), [count], "{places:?} {most}");
        assert_eq!(wetness.patches[0].grain, 0.01);
    }
    let (world, mut wetness) = with(&[0.0], 0.01);
    step(&mut wetness, &world, TICK);
    assert_eq!(counts(&wetness), []);
}

#[test]
fn at_the_limit_what_has_most_places_gets_half_as_many_unless_they_are_a_metre_apart() {
    let (mut world, mut wetness) = with(&[1e-4; 5], 1.0);
    more(&mut world, &mut wetness, &[1e-4; 2], 0.01);
    more(&mut world, &mut wetness, &[1e-4; 4], 0.01);
    wetness.most = 12;
    step(&mut wetness, &world, TICK);
    assert_eq!(counts(&wetness), [5, 2, 4]);
    wetness.most = 11;
    step(&mut wetness, &world, TICK);
    assert_eq!(counts(&wetness), [5, 2, 2]);
    let grains: Vec<f32> = wetness.patches.iter().map(|own| own.grain).collect();
    assert_eq!(grains, [1.0, 0.01, 0.02]);
}

#[test]
fn ground_is_looked_at_again_once_in_sixty_steps() {
    let world = World::default();
    let mut wetness = still();
    let mut patch = Patch::new(None, 0.01, &world).unwrap();
    let mut room = 1;
    let spot = Spot {
        at: Vec3::new(0.005, 0.0, 0.005),
        out: Vec3::Y,
    };
    patch.cover(spot, 1.0, 1.0, (&mut room, &|_| 0.0));
    wetness.patches.push(patch);
    let mut drops = Drops::default();
    for tick in 1..=60 {
        wetness.step(TICK, &mut drops, &world, &|_| 0.5);
        let high = wetness.patches[0].each[0].spot().at.y;
        assert_eq!(high > 0.4, tick == 60, "{tick}");
    }
}

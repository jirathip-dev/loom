use crate::drops::{DROP, NONE, dropped, still, wet};
use crate::wet::{Ground, lasting, soak_by, state};
use crate::{TICK, block, fixed};
use loom_physics::{Drops, Landing, Soak, Stain, Thing, Vec2, Vec3, Wetness, World};

const LIVE: f32 = 1.0 / 15.0;
const HIGH: f32 = 0.01;

fn own_at(landing: &Landing) -> Vec3 {
    let high = if landing.on.is_some() { HIGH } else { 0.0 };
    landing.at + Vec3::Y * high
}

fn board() -> (World, Option<Thing>) {
    let mut world = World::default();
    let half = Vec3::new(0.2, HIGH, 0.2);
    let id = world.add(fixed(block(half), Vec3::NEG_Y * half.y));
    (world, Some(id.into()))
}

fn split(
    (world, wetness): (&World, &Wetness),
    (drops, frame): (&Drops, f32),
    count: usize,
) -> (Vec<(f32, Landing)>, Wetness, Drops) {
    let (mut wetness, mut drops) = (wetness.clone(), drops.clone());
    let (mut landings, mut start) = (Vec::new(), 0.0);
    for _ in 0..count {
        soak_by((&mut wetness, &mut drops), (world, &NONE), frame, 1);
        let each = drops.landings().iter();
        landings.extend(each.map(|own| (start + own.after, *own)));
        start += frame;
    }
    (landings, wetness, drops)
}

fn full(each: &[Stain]) -> f32 {
    each.iter().map(|own| own.damp.soaked).fold(0.0, f32::max)
}

#[test]
fn a_drop_soaks_in_as_much_however_the_time_is_cut_into_frames() {
    let (world, _) = board();
    let mut late = 0;
    for part in 0..60_u8 {
        let high = DROP + 0.0011 * f32::from(part);
        let mut drops = Drops::live();
        drops.add(Vec3::Y * high, DROP, Vec3::NEG_Y).unwrap();
        for wetness in [Wetness::live(), lasting(Soak::default())] {
            let of = wetness.other;
            let by = |frame, count| split((&world, &wetness), (&drops, frame), count);
            for steps in [1, 2, 3] {
                let (landings, own, left) = by(TICK, 4 * steps);
                let own = own.stains();
                let took = wet(&left);
                let times: Vec<f32> = landings.iter().map(|own| own.0).collect();
                let secs = LIVE * [0.0, 1.0, 2.0, 3.0][steps];
                let first = times.iter().copied().fold(secs, f32::min);
                let most = of.soaks * (secs - first) / of.holds;
                let told = format!("{part} {steps} {first}");
                assert!(full(own.each()) <= most * 1.001, "{told}: {own:?}");
                late += usize::from(first > LIVE * 0.7 && first < LIVE);
                for (frame, count) in [(TICK * 2.0, 2), (TICK * 0.5, 8), (TICK * 0.25, 16)] {
                    let (_, other, left) = by(frame, count * steps);
                    let other = other.stains();
                    let told = format!("{told} {frame}");
                    assert!(full(other.each()) <= most * 1.001, "{told}: {other:?}");
                    let much = [&own, &other].map(|own| full(own.each()));
                    assert!((much[0] - much[1]).abs() < 1e-3, "{told}: {much:?}");
                    assert!((wet(&left) / took - 1.0).abs() < 5e-3, "{told}");
                }
            }
        }
    }
    assert!(late > 5, "{late}");
}

#[test]
fn a_drop_that_came_late_in_a_step_is_seen_at_once_and_soaks_in_later() {
    let (world, on) = board();
    let of = Soak {
        dries: 1e-4,
        ..Soak::default()
    };
    let mut wetness = Wetness::live();
    wetness.other = Soak { grain: 0.01, ..of };
    let drops = dropped(Vec3::Y * 0.056, DROP, Vec3::NEG_Y);
    let (landings, mut own, _) = split((&world, &wetness), (&drops, TICK), 3);
    let [(when, landing)] = landings[..] else {
        panic!("{landings:?}");
    };
    assert!(when > LIVE * 0.5, "{when}");
    let struck = own_at(&landing);
    let damp = own.stains().at(on, struck, Vec3::Y);
    assert!(damp.film > 0.01 && damp.soaked == 0.0, "{damp:?}");
    let before = own.volume();
    let loaded: Wetness = serde_json::from_str(&state(&own)).unwrap();
    own.step(TICK, &mut Drops::default(), &world, &NONE);
    assert_eq!(own.volume(), before);
    assert_eq!(own.stains().at(on, struck, Vec3::Y).soaked, 0.0);
    let mut loaded = loaded;
    loaded.step(TICK, &mut Drops::default(), &world, &NONE);
    assert_eq!(state(&own), state(&loaded));
    for _ in 0..4 {
        own.step(TICK, &mut Drops::default(), &world, &NONE);
    }
    assert!(own.volume() < before);
    assert!(own.stains().at(on, struck, Vec3::Y).soaked > 0.0);
}

fn crowded(count: u16, live: bool) -> (World, Wetness) {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(1.0, 0.01, 1.0)), Vec3::NEG_Y));
    let mut drops = still();
    drops.liquid.cling = 100.0;
    for own in 0..count {
        let [x, z] = [own % 80, own / 80].map(|own| f32::from(own) * 0.02 - 0.795);
        let at = Vec3::new(x, -0.9885, z);
        drops.add(at, 0.001, Vec3::ZERO).unwrap();
    }
    let still = Soak {
        spreads: 0.0,
        ..Soak::hard()
    };
    let mut wetness = lasting(still);
    if live {
        wetness = Wetness::live();
        wetness.other = Soak {
            grain: 0.01,
            dries: 0.0,
            ..still
        };
    }
    soak_by((&mut wetness, &mut drops), (&world, &NONE), TICK, 8);
    assert_eq!(wetness.stains().each().len(), usize::from(count));
    (world, wetness)
}

struct Struck {
    name: &'static str,
    half: Vec3,
    speed: Vec3,
    drops: u8,
}

fn strikes(ground: Ground, count: u16, spare: u32, live: bool, on: &Struck) {
    let (mut world, mut wetness) = crowded(count, live);
    if on.half != Vec3::ZERO {
        world.add(fixed(block(on.half), Vec3::NEG_Y * on.half.y));
    }
    wetness.most = u32::from(count) + spare;
    let mut drops = still();
    drops.liquid.cling = 0.0;
    for own in 0..on.drops {
        let z = f32::from(own) * 0.03 - 0.0475;
        let at = Vec3::new(-0.002 - on.speed.x * 0.0005, 0.0025, z);
        drops.add(at, DROP, on.speed).unwrap();
    }
    let before = wet(&drops) + wetness.volume();
    drops.step(1.0 / 24.0, &world, ground);
    let landings = drops.landings().to_vec();
    assert_eq!(landings.len(), usize::from(on.drops), "{landings:?}");
    wetness.step(1.0 / 24.0, &mut drops, &world, ground);
    let told = format!("{} {count} {spare} {live}", on.name);
    let stains = wetness.stains();
    let count = u32::try_from(stains.each().len()).unwrap();
    assert!(count <= wetness.most, "{told}: {count}");
    for landing in &landings {
        let film = stains.at(landing.on, own_at(landing), Vec3::Y).film;
        assert!(film > 0.01, "{told}: {film} at {landing:?}");
    }
    let now = wet(&drops) + wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-3, "{told}");
}

#[test]
fn at_the_limit_each_drop_still_wets_where_it_struck() {
    let cases = [
        Struck {
            name: "narrow board",
            half: Vec3::new(0.01, 0.01, 0.1),
            speed: Vec3::new(3.0, -2.0, 0.0),
            drops: 2,
        },
        Struck {
            name: "slow on a board",
            half: Vec3::new(0.2, 0.01, 0.1),
            speed: Vec3::new(0.2, -2.0, 0.0),
            drops: 4,
        },
        Struck {
            name: "far over a board",
            half: Vec3::new(0.3, 0.01, 0.1),
            speed: Vec3::new(5.0, -2.0, 0.0),
            drops: 4,
        },
        Struck {
            name: "ground",
            half: Vec3::ZERO,
            speed: Vec3::new(3.0, -2.0, 0.0),
            drops: 3,
        },
    ];
    let flat = |_: Vec2| 0.0;
    for on in &cases {
        let ground: Ground = if on.half == Vec3::ZERO { &flat } else { &NONE };
        for spare in [0, 1, 2, 3, 5] {
            for (count, live) in [(120, false), (120, true), (3999, true)] {
                strikes(ground, count, spare, live, on);
            }
        }
    }
}

#[test]
fn what_is_wet_itself_makes_room_for_more_of_it() {
    let (world, on) = board();
    for spare in [1, 2, 3] {
        for live in [false, true] {
            let mut wetness = lasting(Soak::hard());
            wetness.rough = live;
            let mut drops = still();
            drops.liquid.cling = 100.0;
            for own in 0..12_u8 {
                let at = Vec3::new(f32::from(own) * 0.03 - 0.1775, 0.0015, 0.0025);
                drops.add(at, DROP, Vec3::ZERO).unwrap();
            }
            soak_by((&mut wetness, &mut drops), (&world, &NONE), TICK, 8);
            let count = wetness.stains().each().len();
            wetness.most = u32::try_from(count).unwrap() + spare;
            let mut drops = still();
            drops.liquid.cling = 0.0;
            for own in 0..4_u8 {
                let at = Vec3::new(-0.19, 0.0025, f32::from(own) * 0.04 - 0.0975);
                drops.add(at, DROP, Vec3::new(4.0, -2.0, 0.0)).unwrap();
            }
            let before = wet(&drops) + wetness.volume();
            drops.step(TICK, &world, &NONE);
            wetness.step(TICK, &mut drops, &world, &NONE);
            let stains = wetness.stains();
            assert_eq!(drops.landings().len(), 4);
            for (landing, bead) in drops.landings().iter().zip(drops.beads()) {
                for part in 0..=10_u8 {
                    let at = own_at(landing).lerp(bead.at + Vec3::Y * HIGH, f32::from(part) * 0.1);
                    let film = stains.at(on, at, Vec3::Y).film;
                    assert!(film > 0.005, "{spare} {live} {part}: {film}");
                }
            }
            assert!(stains.each().len() <= count + usize::try_from(spare).unwrap());
            let now = wet(&drops) + wetness.volume();
            assert!((now / before - 1.0).abs() < 1e-3, "{spare} {live}");
        }
    }
}

use glam::{DVec3, Vec3};

use super::{Blend, Emitter, MAX_EMITTER_PARTICLES, Particle, travelled};
use crate::cases::Cases;

fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = *state;
    let z = (z ^ (z / (1 << 30))).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (z ^ (z / (1 << 27))).wrapping_mul(0x94D0_49BB_1331_11EB)
}

struct PlainDice(u64);

impl PlainDice {
    fn new(seed: u64, index: u32, round: f64) -> Self {
        let round = f32::from(u16::try_from(whole(round)).unwrap()).to_bits();
        let own = u64::from(index) * (1 << 32) + u64::from(round);
        let mut state = seed ^ own.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        split_mix(&mut state);
        Self(state)
    }

    fn in_ball(&mut self) -> DVec3 {
        let mut signed = || {
            let high = u32::try_from(split_mix(&mut self.0) / (1 << 48)).unwrap();
            f64::from(high) / 32_768.0 - 1.0
        };
        let at = DVec3::new(signed(), signed(), signed());
        at / at.length().max(1.0)
    }
}

fn whole(value: f64) -> u32 {
    (0..=10_000).find(|n| f64::from(*n) >= value).unwrap()
}

fn carried(speed: DVec3, pull: DVec3, drag: f64, t: f64) -> DVec3 {
    let slowed = drag * t;
    if slowed < 1e-3 {
        let less = 1.0 - slowed / 2.0 + slowed.powi(2) / 6.0;
        let fallen = 0.5 - slowed / 6.0 + slowed.powi(2) / 24.0;
        return speed * t * less + pull * t * t * fallen;
    }
    let gone = -(-slowed).exp_m1();
    speed * gone / drag + pull * (t - gone / drag) / drag
}

fn mixed(keys: [f32; 3], share: f64) -> f64 {
    let [first, middle, last] = keys.map(f64::from);
    if share < 0.5 {
        first * (1.0 - 2.0 * share) + middle * 2.0 * share
    } else {
        middle * (2.0 - 2.0 * share) + last * (2.0 * share - 1.0)
    }
}

fn plain(of: &Emitter, index: u32) -> Option<(DVec3, f64, [f64; 4])> {
    let life = f64::from(of.life).max(0.01);
    let first = if of.burst {
        0.0
    } else {
        life * f64::from(index) / f64::from(of.count)
    };
    let since = f64::from(of.time) - first;
    if since < 0.0 || of.burst && since >= life {
        return None;
    }
    let round = (since / life).floor();
    let born = first + round * life;
    if of.stop.is_some_and(|stop| born > f64::from(stop)) {
        return None;
    }
    let age = f64::from(of.time) - born;
    let mut dice = PlainDice::new(of.seed, index, round);
    let from = of.at.as_dvec3() + dice.in_ball() * f64::from(of.scatter);
    let speed = of.velocity.as_dvec3() + dice.in_ball() * f64::from(of.spread);
    let at = from + carried(speed, of.gravity.as_dvec3(), of.drag.into(), age);
    let share = age / life;
    let colour = [0, 1, 2, 3].map(|c| mixed(of.colour.map(|key| key[c]), share));
    let size = mixed(of.size, share);
    let [r, g, b, a] = colour;
    let bright = |c: f64| c.clamp(0.0, 1024.0);
    (size > 0.0 && a > 0.0).then(|| (at, size, [bright(r), bright(g), bright(b), a.min(1.0)]))
}

fn any_emitter(cases: &mut Cases) -> Emitter {
    let mut any = |low: f32, high: f32| {
        low + (high - low) * (f32::from(cases.below(10_007)) + 0.37) / 10_007.0
    };
    let mut way =
        |reach: f32| Vec3::new(any(-reach, reach), any(-reach, reach), any(-reach, reach));
    let (at, velocity, gravity) = (way(5.0), way(3.0), way(9.0));
    let mut key = || {
        [
            any(-0.1, 3.0),
            any(0.0, 2000.0),
            any(0.0, 1.0),
            any(-0.1, 1.5),
        ]
    };
    let colour = [key(), key(), key()];
    let size = [any(0.0, 0.5), any(-0.05, 0.5), any(-0.05, 0.5)];
    let (life, time, scatter) = (any(0.3, 3.0), any(0.0, 12.0), any(0.0, 2.0));
    let (spread, drag, stop) = (any(0.0, 2.0), any(0.0, 1.5), any(0.0, 9.0));
    Emitter {
        seed: cases.bits(),
        at,
        time,
        stop: (cases.below(2) == 0).then_some(stop),
        burst: cases.below(4) == 0,
        count: cases.pick(&[1, 7, 40]),
        life,
        scatter,
        velocity,
        spread,
        gravity,
        drag: cases.pick(&[0.0, drag, drag * 8.0]),
        colour,
        size,
        blend: cases.pick(&[Blend::Alpha, Blend::Additive]),
        lit: cases.pick(&[0.0, 0.3, 1.0]),
        soft: cases.pick(&[0.0, 0.25, 2.0]),
    }
}

fn same(got: &Particle, (at, size, colour): (DVec3, f64, [f64; 4]), name: &str) {
    let place = Vec3::from_array(got.at).as_dvec3();
    assert!(place.distance(at) < 2e-3, "{name}: {place}, not {at}");
    assert!((f64::from(got.size) - size).abs() < 1e-4, "{name}: {got:?}");
    for (got, want) in got.colour.iter().zip(colour) {
        let near = 1e-3 * want.max(1.0);
        assert!(
            (f64::from(*got) - want).abs() < near,
            "{name}: {got}, not {want}"
        );
    }
}

#[test]
fn every_particle_flies_as_a_plain_account_of_its_life_says() {
    let mut cases = Cases::new(198);
    for case in 0..1_500 {
        let of = any_emitter(&mut cases);
        let want: Vec<_> = (0..of.count)
            .filter_map(|index| plain(&of, index))
            .collect();
        let got = of.particles();
        assert_eq!(got.len(), want.len(), "case {case}: {of:?}");
        for (n, (got, want)) in got.iter().zip(want).enumerate() {
            same(got, want, &format!("case {case}, particle {n}"));
            let additive = f32::from(u8::from(of.blend == Blend::Additive));
            assert_eq!((got.additive, got.lit), (additive, of.lit));
            assert_eq!((got.soft, got.pad), (of.soft.max(0.001), 0.0));
        }
    }
}

fn steady() -> Emitter {
    Emitter {
        count: 4,
        life: 1.0,
        colour: [[1.0; 4]; 3],
        ..Emitter::default()
    }
}

fn alive(change: impl FnOnce(&mut Emitter)) -> usize {
    let mut of = steady();
    change(&mut of);
    of.particles().len()
}

#[test]
fn a_particle_is_born_on_its_moment_and_a_burst_dies_on_its_own() {
    let at = |time| alive(|of| of.time = time);
    let lives = [-0.5, 0.0, 0.25, 0.5, 0.75, 1.0, 9.0].map(at);
    assert_eq!(lives, [0, 1, 2, 3, 4, 4, 4]);
    let burst = |time| alive(|of| (of.time, of.burst) = (time, true));
    assert_eq!([-0.5, 0.0, 0.5, 1.0].map(burst), [0, 4, 4, 0]);
    let stopped = |(stop, time)| alive(|of| (of.stop, of.time) = (Some(stop), time));
    let stops = [(0.5, 0.75), (0.499, 0.75), (f32::NAN, 0.75), (0.5, 1.6)];
    assert_eq!(
        stops.map(stopped),
        [3, 2, 1, 0],
        "one born at the stop lives"
    );
}

#[test]
fn an_emitter_keeps_to_its_limits() {
    let most = usize::try_from(MAX_EMITTER_PARTICLES).unwrap();
    assert_eq!(alive(|of| (of.count, of.time) = (u32::MAX, 5.0)), most);
    let burst = |(life, time)| alive(|of| (of.burst, of.life, of.time) = (true, life, time));
    let shortest = [(0.0, 0.009), (-1.0, 0.009), (f32::NAN, 0.009)];
    assert_eq!(shortest.map(burst), [4; 3]);
    assert_eq!([(9_000.0, 599.0), (9_000.0, 600.0)].map(burst), [4, 0]);
    let seen = |(size, opacity)| {
        alive(|of| {
            (of.time, of.size) = (5.0, [size; 3]);
            of.colour = [[1.0, 1.0, 1.0, opacity]; 3];
        })
    };
    assert_eq!([(0.0, 1.0), (0.1, 0.0), (0.1, 0.1)].map(seen), [0, 0, 4]);
}

#[test]
fn what_is_no_number_is_left_out_of_an_emitter() {
    for wrong in [f32::NAN, f32::INFINITY] {
        assert_eq!(alive(|of| of.time = wrong), 0);
        assert_eq!(alive(|of| of.at.y = wrong), 0);
        let of = Emitter {
            time: 0.4,
            burst: true,
            velocity: Vec3::new(wrong, 1.0, 0.0),
            gravity: Vec3::splat(wrong),
            spread: wrong,
            scatter: wrong,
            drag: wrong,
            lit: wrong,
            soft: wrong,
            ..steady()
        };
        let made = of.particles();
        assert_eq!(made.len(), 4);
        for one in made {
            assert!(Vec3::from_array(one.at).distance(Vec3::Y * 0.4) < 1e-6);
            assert_eq!((one.lit, one.soft), (0.0, 0.001));
        }
    }
}

#[test]
fn a_drag_too_small_or_too_large_to_divide_by_still_carries() {
    let (speed, pull) = (Vec3::X * 3.0, Vec3::Y * -8.0);
    for slowed in [
        0.0, 1e-20, 1e-6, 0.01, 0.2, 0.499, 0.5, 0.501, 0.9, 4.0, 90.0,
    ] {
        for age in [0.01_f32, 1.0, 7.0] {
            let drag = slowed / age;
            let got = travelled(speed, pull, drag, age).as_dvec3();
            let want = carried(speed.as_dvec3(), pull.as_dvec3(), drag.into(), age.into());
            assert!(
                got.distance(want) <= 1e-5 * want.length(),
                "{slowed} in {age} s: {got}, not {want}"
            );
        }
    }
    let stopped = travelled(speed, pull, f32::MAX, 600.0);
    assert!(stopped.length() < 1e-3, "{stopped}");
}

#[test]
fn a_ready_made_emitter_starts_where_it_is_told_and_magic_glows_in_its_colour() {
    let at = Vec3::new(1.0, 2.0, 3.0);
    let (fire, smoke) = (Emitter::fire(5, at, 0.7), Emitter::smoke(6, at, 0.8));
    let magic = Emitter::magic(7, at, 0.9, [0.5, 0.25, 0.125]);
    for (of, seed, time) in [(fire, 5, 0.7), (smoke, 6, 0.8), (magic, 7, 0.9)] {
        assert_eq!((of.seed, of.at, of.time), (seed, at, time));
        assert_ne!(of.particles().len(), 0);
    }
    let glow = magic.colour.map(|[r, g, b, _]| [r, g, b]);
    let dimmer = |by: f32| [3.0 * by, 1.5 * by, 0.75 * by];
    assert_eq!(glow, [6.0, 4.0, 1.0].map(|by| dimmer(by / 6.0)));
}

use super::{Sums, Tally, left, luma, rounds, sides, tally};
use crate::take::Frame;
use crate::tests::Chance;

fn split(samples: u32, grain: f32, moments: u32) -> Vec<[u32; 2]> {
    let ask = Frame {
        samples,
        grain,
        ..Frame::default()
    };
    rounds(&ask, moments)
        .map(|round| [round.start, round.end])
        .collect()
}

#[test]
fn a_frame_without_a_level_takes_its_samples_in_one_go() {
    for (samples, moments) in [(1, 1), (320, 1), (320, 16), (5, 16)] {
        assert_eq!(split(samples, 0.0, moments), [[0, samples]]);
    }
}

#[test]
fn both_halves_of_every_round_see_the_whole_shutter_and_the_last_ends_at_the_most() {
    assert_eq!(split(100, 0.1, 1), [[0, 32], [32, 48], [48, 72], [72, 100]]);
    assert_eq!(split(100, 0.1, 10), [[0, 40], [40, 60], [60, 100]]);
    assert_eq!(split(20, 0.1, 1), [[0, 20]], "too few to stop before");
    assert_eq!(split(20, 0.1, 16), [[0, 20]]);
    assert_eq!(split(100, 0.1, 1000), [[0, 100]]);
    for moments in 1..40 {
        let rounds = split(320, 0.1, moments);
        let mut from = 0;
        for [start, end] in rounds {
            assert_eq!(start, from);
            from = end;
            assert!(end == 320 || (end - start).is_multiple_of(2 * moments));
        }
        assert_eq!(from, 320);
    }
}

type Sample = ([f32; 3], [f32; 3], [f32; 3]);

fn taken(samples: &[Sample]) -> Sums {
    let mut sums = Sums::default();
    let squares = |own: [f32; 3]| {
        0.2126 * own[0] * own[0] + 0.7152 * own[1] * own[1] + 0.0722 * own[2] * own[2]
    };
    for (things, front, open) in samples {
        let mut whole = [0.0; 3];
        for at in 0..3 {
            sums.light[at] += things[at] + front[at];
            sums.front[at] += front[at];
            sums.open[at] += open[at];
            whole[at] = things[at] + front[at] + open[at];
        }
        sums.cover += if things.iter().any(|own| *own > 0.0) {
            1.0
        } else {
            0.0
        };
        sums.colours += squares(whole);
        sums.parts += squares(*things) + squares(*front) + squares(*open);
    }
    sums
}

const NONE: [f32; 3] = [0.0; 3];

#[test]
fn a_pixels_error_is_that_of_the_mean_of_its_samples() {
    let grey = |light: f32| ([light; 3], NONE, NONE);
    let two = tally(&taken(&[grey(1.0), grey(3.0)]), 2);
    assert!((two.grey - 2.0).abs() < 1e-6 && (two.spread - 1.0).abs() < 1e-6);
    let still = tally(&taken(&[grey(2.0); 3]), 3);
    assert!(still.spread < 1e-6);
    let [nan, infinite] = [f32::NAN, f32::INFINITY];
    for (light, squares, samples) in [
        (1.0, 1.0, 1),
        (nan, 1.0, 9),
        (1.0, infinite, 9),
        (1.0, nan, 9),
    ] {
        for (colours, parts) in [(squares, 1.0), (1.0, squares)] {
            let sums = Sums {
                light: [light; 3],
                colours,
                parts,
                ..Sums::default()
            };
            let broken = tally(&sums, samples);
            assert!(broken.grey.is_finite() && broken.spread.is_infinite());
        }
    }
}

#[test]
fn what_is_as_bright_still_has_an_error_by_its_colour_its_parts_and_its_cover() {
    let error = |samples: &[Sample; 2]| {
        let own = tally(&taken(samples), 2);
        assert!((own.grey - 1.0).abs() < 1e-6, "as bright: {}", own.grey);
        own.spread
    };
    let one = [1.0; 3];
    assert!(error(&[(one, NONE, NONE); 2]) < 1e-6);
    let [red, green] = [[1.0 / 0.2126, 0.0, 0.0], [0.0, 1.0 / 0.7152, 0.0]];
    let colours = error(&[(red, NONE, NONE), (green, NONE, NONE)]);
    assert!(
        (colours - 0.25 * (1.0 / 0.2126 + 1.0 / 0.7152)).abs() < 1e-5,
        "{colours}"
    );
    for two in [
        [(one, NONE, NONE), (NONE, NONE, one)],
        [(one, NONE, NONE), (NONE, one, NONE)],
        [(NONE, one, NONE), (NONE, NONE, one)],
    ] {
        let parts = error(&two);
        assert!((parts - 0.5).abs() < 1e-6, "{parts}");
    }
    let cover = Sums {
        light: [2.0; 3],
        cover: 1.0,
        colours: 2.0,
        parts: 2.0,
        ..Sums::default()
    };
    let cover = tally(&cover, 2).spread;
    assert!((cover - 0.25).abs() < 1e-6, "{cover}");
}

fn row(own: &[(f64, f64)]) -> Vec<f64> {
    let seen = own.iter().map(|(grey, error)| Tally {
        grey: *grey,
        spread: error * error,
    });
    let seen: Vec<_> = seen.collect();
    left([u32::try_from(own.len()).unwrap(), 1], &seen).unwrap()
}

#[test]
fn grain_is_a_share_of_the_light_and_less_of_one_in_the_dark() {
    let even = row(&[(2.0, 0.1); 9]);
    assert!(even.iter().all(|own| (own - 0.05).abs() < 1e-9), "{even:?}");
    let brighter = row(&[(200.0, 10.0); 9]);
    assert!(
        brighter
            .iter()
            .zip(&even)
            .all(|(a, b)| (a - b).abs() < 1e-9)
    );
    let mut half = [(0.04, 0.004); 40];
    half[20..].fill((3.96, 0.396));
    let half = row(&half);
    let dark = 0.004 / (0.04_f64 * 2.0).sqrt();
    assert!((half[5] - dark).abs() < 1e-9, "{}", half[5]);
    assert!((half[35] - 0.1).abs() < 1e-9, "{}", half[35]);
    assert_eq!(row(&[(0.0, 0.0); 4]), [0.0; 4], "a black picture");
    let unknown = row(&[(0.0, f64::INFINITY); 4]);
    assert!(unknown.iter().all(|own| own.is_infinite()), "one sample");
}

#[test]
fn a_pixel_that_chance_showed_nothing_goes_on_while_those_about_it_do() {
    let mut own = [(1.0, 0.1); 11];
    own[5].1 = 0.0;
    let left = row(&own);
    assert!(left[5] > 0.08, "{left:?}");
    let mut speck = [(1.0, 0.0); 11];
    speck[5].1 = 0.5;
    let left = row(&speck);
    assert!((left[5] - 0.5).abs() < 1e-9 && left[0] <= 0.0, "{left:?}");
}

#[test]
fn a_tally_is_what_plain_sums_of_its_means_say() {
    const SHARES: [f64; 3] = [0.2126, 0.7152, 0.0722];
    let mut chance = Chance(3);
    let mut by_cover = 0;
    for case in 0..2_000 {
        let samples: u32 = 2 + case % 60;
        let n = f64::from(samples);
        let sums = Sums {
            light: chance.three(0.0, 40.0),
            front: chance.three(0.0, 9.0),
            open: chance.three(0.0, 40.0),
            cover: chance.next() * crate::words::real(samples),
            colours: chance.within(0.0, 90.0),
            parts: chance.within(0.0, 90.0),
        };
        let [light, front, open] =
            [sums.light, sums.front, sums.open].map(|own| own.map(|own| f64::from(own) / n));
        let whole = |of: &dyn Fn(usize) -> f64| (0..3).map(|at| SHARES[at] * of(at)).sum::<f64>();
        let grey = whole(&|at| light[at] + open[at]);
        let cover = f64::from(sums.cover) / n;
        let colours = f64::from(sums.colours) / n - whole(&|at| (light[at] + open[at]).powi(2));
        let things =
            whole(&|at| (light[at] - front[at]).powi(2) + front[at].powi(2) + open[at].powi(2));
        let parts = f64::from(sums.parts) / n - things;
        let edge = (cover - cover * cover) * grey * grey;
        by_cover += u32::from(edge > colours.max(parts));
        let spread = colours.max(parts).max(edge).max(0.0) / (n - 1.0);
        let got = tally(&sums, samples);
        assert!((got.grey - grey).abs() < 1e-9, "{sums:?}");
        assert!(
            (got.spread - spread).abs() < 1e-9 * (1.0 + spread),
            "{sums:?}: {got:?}, not {spread}"
        );
    }
    assert!((500..1_900).contains(&by_cover), "{by_cover}");
    assert!((luma([1.0, 10.0, 100.0]) - 14.5846).abs() < 1e-12);
}

#[test]
fn the_grain_of_a_pixel_is_judged_with_those_two_about_it_each_way() {
    let mut chance = Chance(17);
    for [width, height] in [[7_u32, 6_u32], [1, 9], [9, 1], [5, 5]] {
        let [wide, high] = sides([width, height]).unwrap();
        let seen: Vec<_> = (0..wide * high)
            .map(|_| Tally {
                grey: f64::from(chance.next()),
                spread: f64::from(chance.next()),
            })
            .collect();
        let mean = seen.iter().map(|own| own.grey).sum::<f64>() / f64::from(width * height);
        let got = left([width, height], &seen).unwrap();
        assert_eq!(got.len(), seen.len());
        for (at, got) in got.iter().enumerate() {
            let (x, y) = (at % wide, at / wide);
            let near = seen
                .iter()
                .enumerate()
                .filter(|(at, _)| (at % wide).abs_diff(x) <= 2 && (at / wide).abs_diff(y) <= 2);
            let near: Vec<_> = near.map(|(_, own)| own).collect();
            let many = f64::from(u32::try_from(near.len()).unwrap());
            let light = near.iter().map(|own| own.grey).sum::<f64>() / many;
            let spread = near.iter().map(|own| own.spread).sum::<f64>() / many;
            let error = seen[at].spread.max(spread).sqrt();
            let wanted = error / light.max((light * mean).sqrt());
            assert!((got - wanted).abs() < 1e-9, "{x} {y} of {width}x{height}");
        }
    }
}

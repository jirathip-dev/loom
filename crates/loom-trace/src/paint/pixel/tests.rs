use super::{Pixel, Rows, Taken, go_on, over, too_grainy};
use crate::Painted;
use crate::grain::rounds;
use crate::take::Frame;
use crate::tests::Chance;
use crate::words::real;

fn grey(samples: u32, error: f32) -> Taken {
    let many = real(samples);
    let square = 1.0 + error * error * (many - 1.0);
    let mut rows = Rows::default();
    rows[0] = [many; 4];
    rows[1][3] = many * square;
    rows[5][0] = many * square;
    Taken { rows, samples }
}

fn took(own: &mut Pixel, samples: u32, error: f32) {
    own.took(&[grey(samples / 2, error * 2.0_f32.sqrt()); 2]);
}

fn going(pixels: &[Pixel]) -> Vec<bool> {
    pixels.iter().map(Pixel::still).collect()
}

#[test]
fn a_pixel_that_stopped_takes_no_more_however_grainy_those_about_it_become() {
    let ask = Frame {
        size: [9, 1],
        samples: 72,
        grain: 0.1,
        ..Frame::default()
    };
    let mut pixels = [Pixel::default(); 9];
    for own in &mut pixels {
        took(own, 32, 0.05);
    }
    took(&mut pixels[0], 32, 0.2);
    assert!(go_on(&ask, &mut pixels).unwrap());
    let first = going(&pixels);
    assert_eq!(first, [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|at| at < 3));

    let mut anew = [Pixel::default(); 9];
    for (own, error) in anew.iter_mut().zip([0.2, 0.05, 0.9]) {
        took(own, 48, error);
    }
    assert!(go_on(&ask, &mut anew).unwrap());
    assert!(anew[3].still() && anew[4].still(), "a neighbour is seen");
    for (own, error) in pixels.iter_mut().zip([0.2, 0.05, 0.9]) {
        took(own, 48, error);
    }
    took(&mut pixels[3], 48, 0.9);
    assert!(go_on(&ask, &mut pixels).unwrap());
    assert_eq!(going(&pixels), first, "but the others had stopped");
    let taken = pixels.map(|own| own.samples);
    assert_eq!(taken, [48, 48, 48, 32, 32, 32, 32, 32, 32]);

    for own in &mut pixels[..3] {
        took(own, 72, 0.05);
    }
    assert!(!go_on(&ask, &mut pixels).unwrap(), "none is out of samples");
    assert_eq!(going(&pixels), [false; 9]);
}

#[test]
fn a_half_is_stopped_by_what_the_other_saw_and_never_by_itself() {
    let ask = Frame {
        size: [1, 1],
        samples: 48,
        grain: 0.1,
        ..Frame::default()
    };
    let (quiet, grainy) = (grey(16, 0.01), grey(16, 0.9));
    let mut own = [Pixel::default()];
    own[0].took(&[quiet, grainy]);
    assert!(go_on(&ask, &mut own).unwrap());
    assert_eq!(over(&ask, &own).unwrap(), 0, "there are samples left");
    let still = own[0].halves.map(|half| half.still);
    assert_eq!(still, [true, false], "the quiet half goes on");
    own[0].took(&[grey(24, 0.01), grey(24, 0.01)]);
    assert!(!go_on(&ask, &mut own).unwrap());
    let kept = own[0].halves.map(|half| half.taken.samples);
    assert_eq!((kept, own[0].samples), ([24, 16], 48));
    let [one, other] = own[0].halves.map(|half| half.taken.tally().grey);
    assert!((own[0].tally().grey - f64::midpoint(one, other)).abs() < 1e-12);
    assert!(!too_grainy(&ask, f64::from(0.1_f32)) && too_grainy(&ask, 0.11));
    let named = |samples, grain| {
        let ask = Frame {
            samples,
            grain,
            ..ask.clone()
        };
        over(&ask, &own).unwrap()
    };
    assert_eq!(named(48, 0.1), 1, "no half goes on, but one kept its grain");
    assert_eq!(named(48, 0.5), 0, "together they have less");
    assert_eq!(named(72, 0.1), 0, "it stopped before the samples ran out");
    assert_eq!(named(48, 0.0), 0, "no level was asked for");
}

#[test]
fn a_frame_that_never_stops_early_has_one_half_that_judges_itself() {
    let mut own = [Pixel::default()];
    own[0].took(&[grey(320, 0.05)]);
    let judge = |grain, own: &mut [Pixel; 1]| {
        let ask = Frame {
            size: [1, 1],
            grain,
            ..Frame::default()
        };
        go_on(&ask, own).unwrap()
    };
    assert!(judge(0.04, &mut own.clone()) && !judge(0.06, &mut own.clone()));
    assert!(!judge(0.0, &mut own), "no level was asked for");
    let mut out = Painted::default();
    own[0].developed(&mut out);
    assert!((out.detail[0].cover - 0.0).abs() < 1e-9 && out.light[0][3] >= 1.0);
    assert!((own[0].tally().spread.sqrt() - 0.05).abs() < 1e-4);
    let mut bright = grey(16, 0.1);
    bright.rows[0] = [48.0; 4];
    own[0] = Pixel::default();
    own[0].took(&[grey(16, 0.1), bright]);
    assert!((own[0].tally().grey - 2.0).abs() < 1e-6, "between 1 and 3");
}

#[test]
fn halves_of_unlike_length_weigh_the_same_and_their_error_says_so() {
    let ask = Frame {
        size: [1, 1],
        grain: 0.1,
        ..Frame::default()
    };
    let cover = |samples: u32, hits: u32| {
        let mut own = grey(samples, 0.0);
        own.rows[0][3] = real(hits);
        own
    };
    let mut own = [Pixel::default()];
    let mut first = cover(16, 8);
    first.rows[5][0] *= 9.0;
    own[0].took(&[cover(16, 16), first]);
    own[0].halves[1].still = false;
    own[0].took(&[cover(64, 64), cover(64, 0)]);
    go_on(&ask, &mut own).unwrap();
    let mut out = Painted::default();
    own[0].developed(&mut out);
    let light = out.light[0];
    assert!((light[3] - 0.75).abs() < 1e-6, "{light:?}");
    let wanted = (0.1875 * (80.0 / 79.0) * 0.25 * (1.0 / 64.0 + 1.0 / 16.0_f32)).sqrt();
    let cover = out.detail[0].cover;
    assert!((cover - wanted).abs() < 1e-6, "{cover}, not {wanted}");
}

fn strands(seed: u32) -> (f32, u32) {
    const WIDE: usize = 24;
    const CELLS: usize = WIDE * 16;
    let ask = Frame {
        size: [24, 16],
        samples: 320,
        grain: 0.2,
        ..Frame::default()
    };
    let mut chance = Chance(seed);
    let mut pixels = vec![Pixel::default(); CELLS];
    let mut drawn = vec![[Taken::default(); 2]; CELLS];
    for round in rounds(&ask, 1) {
        for (at, (own, drawn)) in pixels.iter_mut().zip(&mut drawn).enumerate() {
            let share = if at % WIDE % 3 == 1 { 0.1 } else { 0.0 };
            for _ in round.clone().step_by(2).take_while(|_| own.still()) {
                for half in &mut *drawn {
                    let hit = chance.hit(share);
                    let (light, fibre) = if hit { (20.0, 1.0) } else { (1.0, 0.0) };
                    half.samples += 1;
                    for (sum, own) in half.rows[0].iter_mut().zip([light, light, light, fibre]) {
                        *sum += own;
                    }
                    half.rows[1][3] += light * light;
                    half.rows[3][3] += fibre;
                    half.rows[5][0] += light * light;
                }
            }
            own.took(drawn);
        }
        if !go_on(&ask, &mut pixels).unwrap() {
            break;
        }
    }
    let mut out = Painted::default();
    for own in &pixels {
        own.developed(&mut out);
    }
    let fibre = out.detail.iter().map(|own| own.fibre).sum::<f32>();
    (fibre, pixels.iter().map(|own| own.samples).sum())
}

#[test]
fn pixels_that_stop_early_have_as_much_of_a_thin_strand_as_there_is() {
    const SEEDS: u32 = 200;
    let drawn = (1..=SEEDS).map(|seed| strands(seed.wrapping_mul(0x9E37_79B9)));
    let (fibre, samples) = drawn.fold((0.0, 0), |all, own| (all.0 + own.0, all.1 + own.1));
    let share = fibre / (0.1 * 8.0 * 16.0 * real(SEEDS));
    let taken = samples / (24 * 16 * SEEDS);
    assert!((33..200).contains(&taken), "some stop early: {taken}");
    assert!((share - 1.0).abs() < 0.015, "{share} of the strands");
}

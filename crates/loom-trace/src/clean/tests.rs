use super::Picture;
use crate::grain::sides;
use crate::{Detail, Painted};

const WIDTH: u32 = 48;
const HEIGHT: u32 = 32;
const ERROR: f32 = 0.05;

struct Chance(u32);

impl Chance {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f32::from(u16::try_from(self.0 >> 16).unwrap()) / 65_536.0
    }

    fn off(&mut self) -> f32 {
        (0..12).map(|_| self.next()).sum::<f32>() - 6.0
    }
}

fn real(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap())
}

fn wall(light: f32) -> (f32, Detail) {
    let detail = Detail {
        error: ERROR,
        parts: 0.8 * ERROR,
        normal: [0.0, 0.0, 1.0],
        colour: [0.5; 3],
        ..Detail::default()
    };
    (light, detail)
}

fn fibre(share: f32, light: f32) -> (f32, Detail) {
    let (behind, detail) = wall(0.5);
    let mixed = Detail {
        normal: [0.0, 0.6 * share, 1.0 - 0.2 * share],
        fibre: share,
        lies: [0.0, share],
        ..detail
    };
    (behind + (light - behind) * share, mixed)
}

fn picture(seed: u32, grain: f32, of: impl Fn(f32, f32) -> (f32, Detail)) -> Painted {
    let mut chance = Chance(seed);
    let mut out = Painted {
        size: [WIDTH, HEIGHT],
        ..Painted::default()
    };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (light, detail) = of(real(x), real(y));
            let light = light + grain * detail.error * chance.off();
            out.light.push([light, light, light, 1.0]);
            out.front.push([0.25 * light; 3]);
            out.open.push([0.0; 3]);
            out.detail.push(detail);
        }
    }
    out
}

fn greys(film: &Painted) -> Vec<f32> {
    film.light.iter().map(|light| light[1]).collect()
}

fn off(a: &[f32], b: &[f32]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum();
    (sum / real(u32::try_from(a.len()).unwrap())).sqrt()
}

#[test]
fn grain_goes_and_the_light_stays() {
    let still = greys(&picture(1, 0.0, |_, _| wall(0.5)));
    let drawn = picture(1, 1.0, |_, _| wall(0.5));
    let (before, clean) = (greys(&drawn), greys(&drawn.cleaned()));
    let (was, is) = (off(&before, &still), off(&clean, &still));
    assert!(is < 0.25 * was, "{was} became {is}");
    let sum = |all: &[f32]| all.iter().sum::<f32>();
    assert!((sum(&clean) / sum(&still) - 1.0).abs() < 0.005);
}

fn stray(x: f32, y: f32, moved: f32) -> f32 {
    let across = (x - 0.6 * y - 12.0 - moved).abs();
    (0.9 - across).clamp(0.0, 0.7)
}

#[test]
fn a_single_stray_fibre_stays() {
    for light in [0.9, 0.62] {
        let shown = |x, y| fibre(stray(x, y, 0.0), light);
        let still = greys(&picture(2, 0.0, shown));
        let drawn = picture(2, 1.0, shown).cleaned();
        let mean = |of: &[f32], on: bool| {
            let cells = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| [x, y]));
            let own = cells.zip(of).filter(|([x, y], _)| {
                let share = stray(real(*x), real(*y), 0.0);
                if on { share > 0.6 } else { share <= 0.0 }
            });
            let (sum, many) = own.fold((0.0, 0.0), |(sum, many), (_, own)| (sum + own, many + 1.0));
            sum / many
        };
        let clean = greys(&drawn);
        let stands = |of: &[f32]| mean(of, true) - mean(of, false);
        let (was, is) = (stands(&still), stands(&clean));
        assert!(
            (is / was - 1.0).abs() < 0.15,
            "it stood out by {was}, now {is}"
        );
        assert!(off(&clean, &still) < 0.5 * ERROR, "and the wall is clean");
    }
}

fn sparse(seed: u32, share: impl Fn(f32, f32) -> f32) -> Painted {
    let mut chance = Chance(seed);
    let mut out = Painted {
        size: [WIDTH, HEIGHT],
        ..Painted::default()
    };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let own = share(real(x), real(y));
            let hits = (0..32).filter(|_| chance.next() < own).count();
            let met = real(u32::try_from(hits).unwrap()) / 32.0;
            let off = (met * (1.0 - met) / 31.0).sqrt();
            out.light.push([0.1 * met, 0.1 * met, 0.1 * met, met]);
            out.front.push([0.0; 3]);
            out.open.push([1.0 - met; 3]);
            out.detail.push(Detail {
                error: 0.9 * off,
                parts: off,
                cover: off,
                fibre: met,
                errors: [0.0, off, 0.0, 0.0],
                ..Detail::default()
            });
        }
    }
    out
}

fn covers(film: &Painted, column: impl Fn(u32) -> bool) -> f32 {
    let own = (0..WIDTH).cycle().zip(&film.light);
    let own = own.filter(|(x, _)| column(*x));
    own.map(|(_, light)| light[3]).sum()
}

#[test]
fn a_strand_that_few_samples_met_is_not_mixed_into_the_sky() {
    for (share, least) in [(0.1, 0.93), (0.0625, 0.88)] {
        let strand = |x: u32| x % 12 == 6;
        let (mut was, mut is) = (0.0, 0.0);
        for seed in 1..=8 {
            let shown = |x: f32, _| {
                if (x % 12.0 - 6.0).abs() < 0.5 {
                    share
                } else {
                    0.0
                }
            };
            let drawn = sparse(seed, shown);
            was += covers(&drawn, strand);
            is += covers(&drawn.cleaned(), strand);
        }
        let kept = is / was;
        eprintln!("{share}: {kept}");
        assert!(kept > least && kept < 1.05, "{kept} of a strand of {share}");
    }
}

#[test]
fn a_wall_is_as_clean_beside_wool_and_where_a_strand_goes_by() {
    let far = Detail {
        fibre: 1.0,
        lies: [0.0, 1.0],
        ..wall(0.0).1
    };
    let thin = Detail {
        fibre: 0.2,
        lies: [0.0, 0.2],
        ..wall(0.0).1
    };
    let bare = |_, _| wall(0.5);
    let wool = |x: f32, _| if x < 20.0 { (0.5, far) } else { wall(0.5) };
    let by = |x: f32, _| {
        if x < 20.0 && x > 18.0 {
            (0.5, thin)
        } else {
            wall(0.5)
        }
    };
    let beside = |film: Painted| {
        let own = greys(&film.cleaned());
        let own = own.chunks(48).flat_map(|row| row[21..25].to_vec());
        let own: Vec<f32> = own.collect();
        off(&own, &vec![0.5; own.len()])
    };
    let clean = beside(picture(8, 1.0, bare));
    let others = [beside(picture(8, 1.0, wool)), beside(picture(8, 1.0, by))];
    eprintln!("{clean}, then {others:?}");
    assert!(others.iter().all(|own| *own < 1.5 * clean));
}

#[test]
fn an_edge_between_colours_or_ways_to_face_stays_under_the_grain() {
    let turned = Detail {
        normal: [0.0, 1.0, 0.0],
        ..wall(0.0).1
    };
    let painted = Detail {
        colour: [0.8, 0.5, 0.3],
        ..wall(0.0).1
    };
    for other in [turned, painted] {
        let shown = |x: f32, _| if x < 20.0 { wall(0.5) } else { (0.55, other) };
        let drawn = greys(&picture(3, 1.0, shown).cleaned());
        let column = |x: usize| {
            let own = drawn.iter().skip(x).step_by(48);
            own.sum::<f32>() / real(HEIGHT)
        };
        assert!((column(19) - 0.5).abs() < 0.02, "{}", column(19));
        assert!((column(20) - 0.55).abs() < 0.02, "{}", column(20));
    }
}

#[test]
fn a_bright_speck_goes_and_leaves_no_blot() {
    let mut drawn = picture(4, 0.0, |_, _| wall(0.5));
    let at = 16 * 48 + 24;
    drawn.light[at] = [3.0, 3.0, 3.0, 1.0];
    (drawn.detail[at].error, drawn.detail[at].parts) = (2.5, 2.0);
    let clean = greys(&drawn.cleaned());
    assert!(clean[at] < 0.6, "{}", clean[at]);
    let blot = clean.iter().map(|own| own - 0.5).fold(0.0, f32::max);
    assert!(blot < 0.1, "{blot}");
}

#[test]
fn a_broken_pixel_spoils_no_other() {
    for (light, error) in [(f32::NAN, 0.0), (f32::NAN, f32::NAN), (f32::INFINITY, 0.0)] {
        let mut drawn = picture(5, 1.0, |_, _| wall(0.5));
        let at = 16 * 48 + 24;
        drawn.light[at] = [light; 4];
        (drawn.detail[at].error, drawn.detail[at].parts) = (error, error);
        let broken = greys(&drawn.cleaned());
        let broken = broken.iter().filter(|own| !own.is_finite()).count();
        assert_eq!(broken, 1);
    }
}

#[test]
fn the_parts_of_the_light_are_cleaned_as_one() {
    let drawn = picture(6, 1.0, |_, _| wall(0.5)).cleaned();
    for (light, front) in drawn.light.iter().zip(&drawn.front) {
        assert!((0.25 * light[0] - front[0]).abs() < 1e-6);
        assert!((light[3] - 1.0).abs() < 1e-6);
    }
    assert!(drawn.open.iter().flatten().all(|own| *own <= 0.0));
}

#[test]
fn a_clean_frame_is_the_same_one_pixel_at_a_time_and_stays_as_it_is() {
    let drawn = picture(7, 1.0, |x, y| fibre(stray(x, y, 0.0), 0.9));
    let size = sides(drawn.size).unwrap();
    let alone = Picture::new(size, &drawn);
    let alone: Vec<f32> = (0..drawn.light.len())
        .map(|at| alone.cleaned(at)[1])
        .collect();
    let clean = drawn.cleaned();
    assert_eq!(greys(&clean), alone);
    assert_eq!(clean.detail, []);
    assert_eq!(clean.clone().cleaned(), clean);
}

#[test]
fn a_slow_move_of_the_camera_does_not_flicker() {
    let shown = |moved: f32| {
        move |x: f32, y: f32| {
            let bump = 0.5 + 0.1 * (0.2 * (x - moved)).sin();
            let share = stray(x, y, moved);
            let (light, detail) = fibre(share, 0.9);
            (light + (bump - 0.5) * (1.0 - share), detail)
        }
    };
    let (mut before, mut after, mut last) = (0.0, 0.0, None);
    for nth in 0..12 {
        let moved = 0.1 * real(nth);
        let still = greys(&picture(0, 0.0, shown(moved)));
        let drawn = picture(100 + nth, 1.0, shown(moved));
        let wrong = |film: &Painted| -> Vec<f32> {
            greys(film).iter().zip(&still).map(|(a, b)| a - b).collect()
        };
        let raw = wrong(&drawn);
        let own = [raw, wrong(&drawn.cleaned())];
        if let Some([raw, clean]) = last.replace(own.clone()) {
            before += off(&own[0], &raw);
            after += off(&own[1], &clean);
        }
    }
    assert!(after < 0.4 * before, "{before} became {after}");
}

fn of_parts(cells: &[[f32; 4]], error: f32) -> Painted {
    let mut out = Painted {
        size: [u32::try_from(cells.len()).unwrap(), 1],
        ..Painted::default()
    };
    for [things, front, open, cover] in cells {
        let light = things + front + open;
        out.light.push([light, light, light, *cover]);
        out.front.push([*front; 3]);
        out.open.push([*open; 3]);
        out.detail.push(Detail {
            error,
            parts: error,
            ..Detail::default()
        });
    }
    out
}

#[test]
fn light_of_one_brightness_is_kept_apart_by_where_it_comes_from() {
    let (things, front) = ([0.5, 0.0, 0.0, 1.0], [0.0, 0.5, 0.0, 0.0]);
    let (sky, thin) = ([0.0, 0.0, 0.5, 0.0], [0.5, 0.0, 0.0, 0.5]);
    for error in [0.0, 0.01] {
        for [a, b] in [[sky, front], [sky, things], [front, things], [things, thin]] {
            let drawn = of_parts(&[a, b], error);
            let clean = drawn.clone().cleaned();
            assert_eq!(clean.light, drawn.light, "{a:?} beside {b:?}");
            assert_eq!(clean.front, drawn.front, "{a:?} beside {b:?}");
            assert_eq!(clean.open, drawn.open, "{a:?} beside {b:?}");
        }
    }
}

#[test]
fn the_last_digits_of_a_sum_keep_no_pixels_apart() {
    let one = [0.5, 0.0, 0.0, 1.0];
    let other = [0.5 + 2.0 * f32::EPSILON, 0.0, 0.0, 1.0 - f32::EPSILON];
    let clean = of_parts(&[one, other], 0.0).cleaned();
    assert!(clean.light[0][0] > 0.5 && clean.light[0][3] < 1.0);
    assert_eq!(clean.light[0], clean.light[1]);
}

#[test]
fn a_broken_pixel_spoils_no_other_whatever_it_covers() {
    let mut drawn = of_parts(&[[0.5, 0.0, 0.0, 1.0]; 9], 0.01);
    drawn.light[4][..3].fill(f32::NAN);
    let clean = greys(&drawn.cleaned());
    assert_eq!(clean.iter().filter(|own| !own.is_finite()).count(), 1);
}

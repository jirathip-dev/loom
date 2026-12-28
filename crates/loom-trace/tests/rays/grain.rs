use crate::scenes::{flat, lens, small, stood, strands, thing};
use crate::tracer;
use loom_render::{Exposed, Gpu};
use loom_trace::{
    Ball, Body, Dome, Frame, Kind, Lens, Moment, Painted, Painter, Strands, Studio, Surface,
    Tracer, World,
};

const SIZE: [u32; 2] = [48, 32];

fn painter(tracer: Tracer) -> Painter {
    let stray = Strands {
        points: (0..4_u8)
            .map(|step| {
                [
                    1.2 + 0.1 * f32::from(step),
                    0.8 * f32::from(step) - 1.2,
                    1.0,
                    0.05,
                ]
            })
            .collect(),
        colours: vec![[0.8, 0.6, 0.4]],
        ..strands(1, 0)
    };
    let world = World {
        meshes: vec![flat()],
        strands: vec![strands(60, 0), stray],
        surfaces: vec![Surface {
            colour: [0.1, 0.25, 0.25],
            gloss: 0.0,
            ..Surface::default()
        }],
        ..World::default()
    };
    Painter::new(tracer, world).unwrap()
}

fn moment(eye: f32, tuft: f32) -> Moment {
    let mut fibres = thing(Body::Strands(0), 0);
    fibres.copies = vec![stood([tuft, -1.0, 1.0], 3.0)];
    Moment {
        lens: Lens {
            at: [eye, 0.0, 5.0],
            ..lens()
        },
        studio: Studio {
            dome: Dome {
                all: [0.3, 0.4, 0.5],
                ..Dome::default()
            },
            balls: vec![Ball {
                at: [3.0, 3.0, 4.0],
                radius: 0.6,
                light: [30.0, 24.0, 18.0],
            }],
            ..Studio::default()
        },
        things: vec![thing(Body::Mesh(0), 0), fibres, thing(Body::Strands(1), 0)],
    }
}

fn ask(number: u32, (samples, grain): (u32, f32), moments: Vec<Moment>) -> Frame {
    Frame {
        size: SIZE,
        samples,
        grain,
        number,
        moments,
    }
}

fn cells() -> u64 {
    u64::from(SIZE[0]) * u64::from(SIZE[1])
}

fn greys(film: &Painted) -> Vec<f32> {
    film.light.iter().map(|light| light[1]).collect()
}

fn less(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(a, b)| a - b).collect()
}

fn size_of(all: &[f32]) -> f32 {
    let many = small(u32::try_from(all.len()).unwrap());
    (all.iter().map(|own| own * own).sum::<f32>() / many).sqrt()
}

fn sum(film: &Painted) -> f32 {
    greys(film).iter().sum()
}

#[test]
fn a_pixel_takes_samples_until_its_grain_is_under_the_level() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |samples, grain| {
        let ask = ask(1, (samples, grain), vec![moment(0.0, -1.0)]);
        painter.paint(&ask).unwrap()
    };
    let (all, some) = (film(400, 0.0), film(400, 0.12));
    assert_eq!((all.samples, all.over), (400 * cells(), 0));
    let taken = some.samples;
    assert!(taken > 32 * cells() && taken < 300 * cells(), "{taken}");
    let light = sum(&some) / sum(&all);
    assert!((light - 1.0).abs() < 0.01, "no darker for it: {light}");
    assert_eq!(film(400, 0.12), some, "drawn twice");
    let left = |film: &Painted| film.grain.unwrap();
    assert!(left(&film(400, 0.08)) < left(&some));
}

#[test]
fn a_frame_that_ran_out_of_samples_with_too_much_grain_left_says_so() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |samples, grain| {
        let ask = ask(1, (samples, grain), vec![moment(0.0, -1.0)]);
        painter.paint(&ask).unwrap()
    };
    let short = film(40, 0.001);
    assert!(u64::from(short.over) > cells() / 2, "{}", short.over);
    let gap = less(&greys(&short), &greys(&film(40, 0.0)));
    assert!(size_of(&gap) < 1e-5, "it took them all");
    let easy = film(40, 10.0);
    assert_eq!((easy.over, easy.samples), (0, 32 * cells()));
}

#[test]
fn a_pixel_that_stops_early_has_seen_the_whole_shutter() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |samples, grain| {
        let moments = (0..8).map(|nth| moment(0.0, 0.2 * small(nth) - 0.7));
        let ask = ask(1, (samples, grain), moments.collect());
        painter.paint(&ask).unwrap()
    };
    let columns = |film: &Painted| -> Vec<f32> {
        let light = greys(film);
        let column = |x| light.iter().skip(x).step_by(48).sum::<f32>() / 32.0;
        (0..48).map(column).collect()
    };
    let (early, whole) = (film(400, 10.0), film(400, 0.0));
    assert_eq!(early.samples, 32 * cells());
    let gap = size_of(&less(&columns(&early), &columns(&whole)));
    let still = ask(1, (400, 0.0), vec![moment(0.0, -0.7)]);
    let first = columns(&painter.paint(&still).unwrap());
    let moved = size_of(&less(&first, &columns(&whole)));
    assert!(
        gap < 0.3 * moved,
        "{gap} off, where the first moment is {moved}"
    );
}

#[test]
fn a_clean_frame_is_nearer_the_truth_and_keeps_its_stray_fibre() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |number, samples| {
        let ask = ask(number, (samples, 0.0), vec![moment(0.0, -1.0)]);
        painter.paint(&ask).unwrap()
    };
    let truth = greys(&film(9, 1000));
    let drawn = film(1, 64);
    let detail = drawn.detail.clone();
    let raw = greys(&drawn);
    let clean = greys(&drawn.cleaned());
    let (was, is) = (size_of(&less(&raw, &truth)), size_of(&less(&clean, &truth)));
    assert!(is < 0.6 * was, "{was} became {is}");
    let right = |at: usize| at % 48 > 32;
    let mean = |of: &[f32], on: bool| {
        let own = of.iter().zip(&detail).enumerate();
        let own = own.filter(|(at, (_, met))| {
            right(*at)
                && if on {
                    met.fibre > 0.5
                } else {
                    met.fibre <= 0.0
                }
        });
        let own: Vec<f32> = own.map(|(_, (light, _))| *light).collect();
        assert!(own.len() > 9, "the stray fibre is there");
        own.iter().sum::<f32>() / small(u32::try_from(own.len()).unwrap())
    };
    let stands = |of: &[f32]| mean(of, true) - mean(of, false);
    let kept = stands(&clean) / stands(&truth);
    assert!(
        (kept - 1.0).abs() < 0.1,
        "{kept} of the stray fibre is left"
    );
}

#[test]
fn a_slow_move_of_the_camera_does_not_flicker() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |number, samples, nth| {
        let ask = ask(
            number,
            (samples, 0.0),
            vec![moment(0.02 * small(nth), -1.0)],
        );
        painter.paint(&ask).unwrap()
    };
    let wrong: Vec<[Vec<f32>; 2]> = (0..4)
        .map(|nth| {
            let truth = greys(&film(100 + nth, 600, nth));
            let drawn = film(nth, 64, nth);
            let raw = less(&greys(&drawn), &truth);
            [raw, less(&greys(&drawn.cleaned()), &truth)]
        })
        .collect();
    let flicker = |which: usize| -> f32 {
        let pairs = wrong.windows(2);
        pairs
            .map(|two| size_of(&less(&two[1][which], &two[0][which])))
            .sum()
    };
    let (raw, clean) = (flicker(0), flicker(1));
    assert!(clean < 0.6 * raw, "{raw} became {clean}");
}

pub fn shown(gpu: &mut Gpu, film: &Painted) -> Vec<f32> {
    let light = Exposed {
        size: SIZE.into(),
        light: &film.light,
        front: &film.front,
        sky: &film.open,
    };
    let by = gpu.settings();
    let pixels = gpu.develop(light, 1.0, &by).unwrap();
    pixels.chunks(4).map(|own| f32::from(own[1])).collect()
}

#[test]
fn snow_as_bright_as_the_sky_is_still_there_once_a_clean_frame_is_toned() {
    let Some(tracer) = tracer() else { return };
    let flake = Surface {
        kind: Kind::Falling { flake: true },
        colour: [0.3; 3],
        gloss: 0.0,
        ..Surface::default()
    };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![flake],
        ..World::default()
    };
    let mut falls = thing(Body::Mesh(0), 0);
    let places = (0..24_u8).map(|n| [f32::from(n % 6), f32::from(n / 6)]);
    let places = places.map(|[x, y]| [0.9 * x - 2.2, 0.9 * y - 1.3, 0.0]);
    falls.copies = places.map(|at| stood(at, 0.025)).collect();
    let sky = Moment {
        lens: lens(),
        studio: Studio {
            dome: Dome {
                all: [0.3; 3],
                ..Dome::default()
            },
            ..Studio::default()
        },
        things: vec![falls],
    };
    let painter = Painter::new(tracer, world).unwrap();
    let drawn = painter.paint(&ask(1, (256, 0.0), vec![sky])).unwrap();
    let even = greys(&drawn).iter().all(|own| (own - 0.3).abs() < 0.05);
    assert!(even, "the light alone tells no flake from the sky");
    let mut gpu = Gpu::offscreen(SIZE.into()).unwrap();
    gpu.modules.bloom.intensity = 0.0;
    let raw = shown(&mut gpu, &drawn);
    let clean = shown(&mut gpu, &drawn.cleaned());
    let stands = |of: &[f32]| {
        let sky = of[0];
        of.iter().map(|own| (own - sky).abs()).sum::<f32>()
    };
    let (was, is) = (stands(&raw), stands(&clean));
    assert!(was > 1000.0, "the picture shows the flakes: {was}");
    eprintln!("snow stands out by {was}, then {is}");
    assert!((is / was - 1.0).abs() < 0.05, "{was} became {is}");
    let far = less(&raw, &clean)
        .iter()
        .fold(0.0_f32, |far, own| far.max(own.abs()));
    assert!(far < 12.0, "{far} of 255 in one pixel");
}

#[test]
fn fibres_before_the_sky_are_cleaned_too() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |number, samples| {
        let mut open = moment(0.0, -1.0);
        open.things.remove(0);
        painter
            .paint(&ask(number, (samples, 0.0), vec![open]))
            .unwrap()
    };
    let mut gpu = Gpu::offscreen(SIZE.into()).unwrap();
    gpu.modules.bloom.intensity = 0.0;
    let truth = shown(&mut gpu, &film(9, 1000));
    let drawn = film(1, 64);
    let raw = size_of(&less(&shown(&mut gpu, &drawn), &truth));
    let clean = size_of(&less(&shown(&mut gpu, &drawn.cleaned()), &truth));
    eprintln!("before the sky: {raw} became {clean}");
    assert!(clean < 0.9 * raw, "{raw} became {clean}");
}

fn edge(tracer: Tracer, from: f32) -> (Painter, Moment) {
    let mut wall = thing(Body::Mesh(0), 0);
    wall.copies = vec![stood([from + 4.0, 0.0, 0.0], 1.0)];
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![Surface {
            colour: [0.0; 3],
            glow: [0.125; 3],
            gloss: 0.0,
            ..Surface::default()
        }],
        ..World::default()
    };
    let half = Moment {
        lens: lens(),
        studio: Studio {
            dome: Dome {
                all: [0.125; 3],
                ..Dome::default()
            },
            ..Studio::default()
        },
        things: vec![wall],
    };
    (Painter::new(tracer, world).unwrap(), half)
}

#[test]
fn an_edge_as_bright_as_the_sky_goes_on_until_the_tone_curve_shows_no_grain_there() {
    let Some(tracer) = tracer() else { return };
    let (painter, half) = edge(tracer, 0.0625);
    let film = |samples, grain| {
        let ask = ask(1, (samples, grain), vec![half.clone()]);
        painter.paint(&ask).unwrap()
    };
    let (adaptive, whole) = (film(320, 0.001), film(320, 0.0));
    let even = greys(&whole).iter().all(|own| (own - 0.125).abs() < 1e-5);
    assert!(even, "the light alone tells no edge");
    let edge = whole.light.iter().skip(24).step_by(48);
    let mut covers = edge.map(|light| light[3]);
    assert!(covers.all(|cover| (cover - 0.5).abs() < 0.15));
    let near = 5 * u64::from(SIZE[1]);
    assert_eq!(u64::from(adaptive.over), near, "the edge and two beside it");
    assert_eq!(adaptive.samples, 320 * near + 32 * (cells() - near));
    assert!(adaptive.grain.unwrap() > 0.001, "{:?}", adaptive.grain);

    let mut gpu = Gpu::offscreen(SIZE.into()).unwrap();
    gpu.modules.bloom.intensity = 0.0;
    let [short, adaptive, whole] =
        [film(32, 0.0), adaptive, whole].map(|film| shown(&mut gpu, &film.cleaned()));
    let off = |of: &[f32]| {
        let gaps = less(of, &whole).into_iter().map(f32::abs);
        gaps.fold(0.0, f32::max)
    };
    let (early, now) = (off(&short), off(&adaptive));
    assert!(early > 2.0, "32 samples show grain: {early} of 255");
    assert!(now <= 1.0, "{now} of 255 in one pixel");
}

#[test]
fn a_pixel_that_took_every_sample_is_named_by_the_grain_it_kept() {
    let Some(tracer) = tracer() else { return };
    let (painter, sliver) = edge(tracer, 1.9);
    let mut kept = [0; 2];
    for number in 0..64 {
        let ask = Frame {
            size: [1, 1],
            ..ask(number, (64, 0.04), vec![sliver.clone()])
        };
        let film = painter.paint(&ask).unwrap();
        let grain = film.grain.unwrap();
        let ran_out = film.samples == 64 && grain > 0.04;
        assert_eq!(
            film.over,
            u32::from(ran_out),
            "frame {number}: {} samples, {grain}",
            film.samples
        );
        kept[usize::from(ran_out)] += 1;
    }
    assert!(kept.iter().all(|many| *many > 0), "both are met: {kept:?}");
}

#[test]
fn one_sample_tells_no_grain_and_so_keeps_too_much() {
    let Some(tracer) = tracer() else { return };
    let painter = painter(tracer);
    let film = |grain| {
        let ask = ask(1, (1, grain), vec![moment(0.0, -1.0)]);
        painter.paint(&ask).unwrap()
    };
    let one = film(0.2);
    assert_eq!((one.grain, u64::from(one.over)), (None, cells()));
    assert_eq!(film(0.0).over, 0, "no level was asked for");
}

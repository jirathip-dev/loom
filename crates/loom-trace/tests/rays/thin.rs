use crate::grain::shown;
use crate::scenes::{flat, lens, looking, small, thing};
use crate::tracer;
use loom_render::Gpu;
use loom_trace::{
    Ball, Body, Dome, Frame, Moment, Painted, Painter, Strands, Studio, Surface, Tracer, World,
};

const SIZE: [u32; 2] = [48, 32];
const PIXEL: f32 = 0.125;
const MOST: u32 = 320;
const GRAIN: f32 = 0.2;

#[derive(Clone, Copy)]
struct Thin {
    wide: f32,
    aside: f32,
    slant: f32,
    wall: bool,
    sky: f32,
    ball: f32,
    colour: f32,
}

const DARK: Thin = Thin {
    wide: 0.1,
    aside: 0.5,
    slant: 0.0,
    wall: false,
    sky: 0.4,
    ball: 0.0,
    colour: 0.05,
};
const LIT: Thin = Thin {
    sky: 0.1,
    ball: 1000.0,
    colour: 0.8,
    ..DARK
};

impl Thin {
    fn painter(&self, tracer: Tracer) -> Painter {
        let mut points = Vec::new();
        for strand in 0..48 {
            let x = PIXEL * (3.0 * small(strand) - 71.0 + self.aside);
            let half = 0.5 * self.wide * PIXEL;
            points.extend([-3.0, -1.0, 1.0, 3.0].map(|y| [x + self.slant * y, y, 0.5, half]));
        }
        let world = World {
            meshes: vec![flat()],
            strands: vec![Strands {
                steps: 3,
                colours: vec![[self.colour; 3]; points.len() / 4],
                points,
                ..Strands::default()
            }],
            surfaces: vec![Surface {
                colour: [0.5; 3],
                gloss: 0.0,
                ..Surface::default()
            }],
            ..World::default()
        };
        Painter::new(tracer, world).unwrap()
    }

    fn moment(&self) -> Moment {
        let mut out = looking(Studio {
            dome: Dome {
                all: [self.sky; 3],
                ..Dome::default()
            },
            balls: vec![Ball {
                at: [3.0, 3.0, 4.0],
                radius: 0.6,
                light: [self.ball; 3],
            }],
            ..Studio::default()
        });
        out.lens = lens();
        out.things.push(thing(Body::Strands(0), 0));
        if self.wall {
            out.things.push(thing(Body::Mesh(0), 0));
        }
        out
    }

    fn drawn(&self, painter: &Painter, number: u32, grain: f32) -> Painted {
        let ask = Frame {
            size: SIZE,
            samples: MOST,
            grain,
            number,
            moments: vec![self.moment()],
        };
        painter.paint(&ask).unwrap()
    }
}

fn mean(of: impl Iterator<Item = f32>) -> f32 {
    let (sum, many) = of.fold((0.0, 0.0), |(sum, many), own| (sum + own, many + 1.0));
    sum / many
}

fn covered(film: &Painted) -> f32 {
    mean(film.detail.iter().map(|own| own.fibre))
}

fn stands(all: &[Vec<f32>]) -> Vec<f32> {
    let cells = 0..all[0].len();
    let own: Vec<f32> = cells
        .map(|at| mean(all.iter().map(|own| own[at])))
        .collect();
    let whole = mean(own.iter().copied());
    own.iter().map(|own| own - whole).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[test]
fn a_pixel_that_stops_early_misses_no_thin_fibre_on_average() {
    for wide in [0.1, 0.0625] {
        let Some(tracer) = tracer() else { return };
        let thin = Thin { wide, ..LIT };
        let painter = thin.painter(tracer);
        let over = |grain| {
            let films = (1..=16).map(|number| thin.drawn(&painter, number, grain));
            let films: Vec<_> = films.collect();
            let taken: u64 = films.iter().map(|film| film.samples).sum();
            (mean(films.iter().map(covered)), taken)
        };
        let ((some, few), (all, most)) = (over(GRAIN), over(0.0));
        eprintln!("{wide} of a pixel: the strands cover {some}, with all samples {all}");
        assert!(few < most / 2, "most pixels stop early: {few} of {most}");
        assert!((some / all - 1.0).abs() < 0.03, "{some}, not {all}");
    }
}

fn kept(thin: &Thin) -> Option<[f32; 2]> {
    let painter = thin.painter(tracer()?);
    let mut gpu = Gpu::offscreen(SIZE.into()).unwrap();
    gpu.modules.bloom.intensity = 0.0;
    let truth = (101..=108).map(|number| thin.drawn(&painter, number, 0.0));
    let truth: Vec<_> = truth.map(|film| shown(&mut gpu, &film)).collect();
    let films = (1..=6).map(|number| thin.drawn(&painter, number, GRAIN));
    let films: Vec<_> = films.collect();
    let raw: Vec<_> = films.iter().map(|film| shown(&mut gpu, film)).collect();
    let clean = films.into_iter().map(Painted::cleaned);
    let clean: Vec<_> = clean.map(|film| shown(&mut gpu, &film)).collect();
    let truth = stands(&truth);
    let there = dot(&truth, &truth);
    let strong = (there / mean(truth.iter().map(|_| 1536.0))).sqrt();
    assert!(strong > 0.3, "the finished picture shows them: {strong}");
    Some([raw, clean].map(|own| dot(&stands(&own), &truth) / there))
}

fn stay(scene: Thin, wide: f32) {
    for (slant, wall, least) in [
        (0.0, false, 0.85),
        (0.3, false, 0.7),
        (1.0, false, 0.8),
        (0.0, true, 0.75),
        (0.3, true, 0.65),
        (1.0, true, 0.8),
    ] {
        let thin = Thin {
            wide,
            slant,
            wall,
            ..scene
        };
        let Some([raw, clean]) = kept(&thin) else {
            return;
        };
        eprintln!("{wide} of a pixel, slant {slant}, wall {wall}: {raw} is left, cleaned {clean}");
        assert!(clean > least && clean < 1.1, "{clean} of the strands");
    }
}

#[test]
fn dark_strands_a_tenth_of_a_pixel_wide_stay_in_a_clean_and_finished_frame() {
    stay(DARK, 0.1);
}

#[test]
fn dark_strands_a_sixteenth_of_a_pixel_wide_stay_in_a_clean_and_finished_frame() {
    stay(DARK, 0.0625);
}

#[test]
fn bright_strands_a_tenth_of_a_pixel_wide_stay_in_a_clean_and_finished_frame() {
    stay(LIT, 0.1);
}

#[test]
fn bright_strands_a_sixteenth_of_a_pixel_wide_stay_in_a_clean_and_finished_frame() {
    stay(LIT, 0.0625);
}

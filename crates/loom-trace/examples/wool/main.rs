#![forbid(unsafe_code)]

mod film;
mod given;
mod number;
mod picture;
mod room;
mod tree;
mod vector;
mod wool;

use std::error::Error;
use std::f32::consts::TAU;
use std::io::{self, Write};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Instant;

use loom_trace::{Tracer, wgpu};
use vector::{V, add, cross, dot, mul, sub, unit};
use wool::{Fibres, Root, Wool};

const HOW: &str = "words are name=value: fibres (a ball), samples, marks=16,64 (pictures on the way), width, height, seed, zoom, x, y, from (a folder with fibres to draw), out (a folder)";

const BALLS: [[f32; 4]; 2] = [[-0.352, 0.0, 0.0, 0.29], [0.352, 0.015, 0.0, 0.29]];
const COLOURS: [V; 2] = [[0.75, 0.315, 0.165], [0.29, 0.150, 0.104]];
const NOSES: [V; 2] = [[-0.0385, 0.004, 0.0], [0.0385, 0.008, 0.0]];
const NOSE: V = [0.036, 0.029, 0.034];

const WOOLS: [Wool; 2] = [
    Wool {
        length: 0.040,
        short_coat: 0.020,
        width: 0.00075,
        curl: 3.6,
        rise: 0.44,
        clump: 0.80,
        tuft: 0.0090,
        strays: 0.035,
        felt: 0.55,
        seed: 40,
    },
    Wool {
        length: 0.030,
        short_coat: 0.014,
        width: 0.00070,
        curl: 3.4,
        rise: 0.36,
        clump: 0.80,
        tuft: 0.0072,
        strays: 0.02,
        felt: 0.60,
        seed: 41,
    },
];

struct Ask {
    fibres: usize,
    samples: u32,
    marks: Vec<u32>,
    size: [u32; 2],
    seed: u32,
    zoom: f32,
    aim: V,
    from: Option<PathBuf>,
    out: PathBuf,
}

fn read<T: FromStr>(value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("no number: {value}; {HOW}"))
}

fn asked(words: impl Iterator<Item = String>) -> Result<Ask, String> {
    let mut ask = Ask {
        fibres: 400_000,
        samples: 512,
        marks: Vec::new(),
        size: [1920, 1080],
        seed: 1,
        zoom: 1.12,
        aim: [0.0; 3],
        from: None,
        out: "target/wool".into(),
    };
    for word in words {
        let (name, value) = word.split_once('=').ok_or(HOW)?;
        match name {
            "fibres" => ask.fibres = read(value)?,
            "samples" => ask.samples = read(value)?,
            "marks" => ask.marks = value.split(',').map(read).collect::<Result<_, _>>()?,
            "width" => ask.size[0] = read(value)?,
            "height" => ask.size[1] = read(value)?,
            "seed" => ask.seed = read(value)?,
            "zoom" => ask.zoom = read(value)?,
            "x" => ask.aim[0] = read(value)?,
            "y" => ask.aim[1] = read(value)?,
            "from" => ask.from = Some(value.into()),
            "out" => ask.out = value.into(),
            _ => return Err(format!("no such word: {name}; {HOW}")),
        }
    }
    if ask.fibres == 0 || ask.samples == 0 || ask.size.contains(&0) {
        return Err(format!("nothing to draw; {HOW}"));
    }
    if ask.samples > film::MOST_SAMPLES {
        return Err(format!(
            "{} samples are too many to add up: {} at most; {HOW}",
            ask.samples,
            film::MOST_SAMPLES
        ));
    }
    if !(ask.zoom.is_finite() && ask.zoom > 0.0) {
        return Err(format!("zoom is not a number above 0: {}; {HOW}", ask.zoom));
    }
    if !ask.aim.iter().all(|n| n.is_finite()) {
        return Err(format!("x and y are not both plain numbers; {HOW}"));
    }
    if !film::can_see(&ask) {
        return Err(format!(
            "no camera can look that far aside or that wide; {HOW}"
        ));
    }
    Ok(ask)
}

fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ball(wool: &Wool, [x, y, z, radius]: [f32; 4], colour: V, nose: V, count: usize) -> Fibres {
    let middle = [x, y, z];
    let nose = unit(sub(nose, middle));
    wool.grow(count, |[high, round]| {
        let up = 1.0 - 2.0 * high;
        let wide = (1.0 - up * up).max(0.0).sqrt();
        let (sin, cos) = (round * TAU).sin_cos();
        let normal = [wide * cos, up, wide * sin];
        let off = cross(normal, nose);
        let off = if dot(normal, nose) > 0.0 {
            dot(off, off).sqrt()
        } else {
            1.0
        };
        Root {
            at: add(middle, mul(normal, radius)),
            normal,
            colour,
            length: 0.12 + 0.88 * smooth(0.10, 0.36, off),
        }
    })
}

fn balls(fibres: usize) -> [Fibres; 2] {
    [
        ball(&WOOLS[0], BALLS[0], COLOURS[0], NOSES[0], fibres),
        ball(&WOOLS[1], BALLS[1], COLOURS[1], NOSES[1], fibres),
    ]
}

fn woolly(ask: &mut Ask, limits: &wgpu::Limits) -> Result<[Fibres; 2], Box<dyn Error>> {
    if let Some(from) = ask.from.clone() {
        let [left, right] = given::found(&from)?;
        ask.fibres = left.count.max(right.count);
        room::fits(ask, limits)?;
        return Ok([left.read()?, right.read()?]);
    }
    room::fits(ask, limits)?;
    Ok(balls(ask.fibres))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut ask = asked(std::env::args().skip(1))?;
    let tracer = Tracer::open()?;
    let start = Instant::now();
    let woolly = woolly(&mut ask, &tracer.device.limits())?;
    let grown = start.elapsed().as_secs_f32();
    let start = Instant::now();
    let scene = tree::scene(&tracer, &woolly)?;
    let gpu = tracer.adapter.get_info();
    writeln!(
        io::stdout(),
        "{} through {}: {} fibres grown in {grown:.2} s, scene built in {:.2} s",
        gpu.name,
        gpu.backend,
        woolly.iter().map(|ball| ball.colours.len()).sum::<usize>(),
        start.elapsed().as_secs_f32(),
    )?;
    std::fs::create_dir_all(&ask.out)?;
    film::shoot(&tracer, &scene, &woolly, &ask, &ask.out)
}

#[cfg(test)]
mod tests {
    use super::{Ask, asked};

    pub(crate) fn words(line: &str) -> Result<Ask, String> {
        asked(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn samples_are_taken_up_to_the_last_that_adds_up() {
        assert_eq!(words("samples=65536").unwrap().samples, 65_536);
        for line in ["samples=65537", "samples=4294967295 marks=16"] {
            let why = words(line).err().unwrap();
            assert!(why.contains("65536 at most"), "{line}: {why}");
        }
    }

    #[test]
    fn a_camera_that_can_draw_is_taken() {
        let ask = words("zoom=0.5 x=-0.2 y=0.1").unwrap();
        assert_eq!((ask.zoom, ask.aim), (0.5, [-0.2, 0.1, 0.0]));
        for line in ["", "zoom=0.001 x=100", "width=8000 height=10", "y=-1000"] {
            assert!(words(line).is_ok(), "{line} was refused");
        }
    }

    #[test]
    fn a_camera_that_draws_nothing_is_refused() {
        for line in [
            "zoom=0",
            "zoom=-0",
            "zoom=-1",
            "zoom=NaN",
            "zoom=inf",
            "x=NaN",
            "x=inf",
            "y=NaN",
            "y=-inf",
            "zoom=1e-45",
            "zoom=1e-30",
            "zoom=3e38",
            "x=1e30",
            "y=1e30",
            "y=1e15",
        ] {
            assert!(words(line).is_err(), "{line} was taken");
        }
    }
}

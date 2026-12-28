use crate::Tracer;
use crate::gpu::{blank, bound, checked, dispatch, failed, held, most_bytes, pipeline, read};
use crate::grain::rounds;
use crate::scene::{Held, Scene, picture};
use crate::take::{Beam, FARTHEST, Frame, Moment, Pane, Studio, Sun, World};
use crate::words::{count, dot, floats, four, ints, unit};
use pixel::{Pixel, Rows, Taken, go_on, over};
use std::ops::Range;
use wgpu::BufferUsages;

mod pixel;

const TILE: u32 = 8;
const SUMS: u64 = 96;
const KEPT: u64 = 32;
const MOST_BALLS: usize = 8;
const MOST_SAMPLES: u32 = 1 << 16;
const BOUNCED_LIGHT_CAP: f32 = 60.0;
const CAP_ON_MATTE: f32 = 0.03;

const PARTS: [&str; 12] = [
    include_str!("shaders/stage.wgsl"),
    include_str!("shaders/frame.wgsl"),
    include_str!("shaders/chance.wgsl"),
    include_str!("shaders/meet.wgsl"),
    include_str!("shaders/fibre.wgsl"),
    include_str!("shaders/light.wgsl"),
    include_str!("shaders/air.wgsl"),
    include_str!("shaders/laid.wgsl"),
    include_str!("shaders/surface.wgsl"),
    include_str!("shaders/weather.wgsl"),
    include_str!("shaders/water.wgsl"),
    include_str!("shaders/path.wgsl"),
];

pub(crate) const ROLL: [&str; 3] = [
    include_str!("shaders/stage.wgsl"),
    include_str!("shaders/frame.wgsl"),
    include_str!("shaders/roll.wgsl"),
];

/// Why a frame could not be drawn. `Lost` names shapes the GPU built and no ray finds, which wgpu does not notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaintError {
    TooBig(String),
    Broken(String),
    Lost(Vec<u32>),
    Gpu(String),
}

impl std::fmt::Display for PaintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooBig(what) => write!(f, "too much for this GPU: {what}"),
            Self::Broken(what) => write!(f, "this cannot be drawn: {what}"),
            Self::Lost(which) => write!(f, "the GPU lost shapes of the scene: {which:?}"),
            Self::Gpu(why) => write!(f, "the GPU failed: {why}"),
        }
    }
}

impl std::error::Error for PaintError {}

/// A drawn frame in linear light, row by row from the top left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Painted {
    /// The frame's own `Frame::number`.
    pub number: u32,
    pub size: [u32; 2],
    /// The mean light of each pixel, and how much of it solid things cover, from 0 to 1.
    pub light: Vec<[f32; 4]>,
    /// The mean of the light before the sky that covers nothing, already within `light`: a pane, smoke, sparks, sunlight in the air.
    pub front: Vec<[f32; 3]>,
    /// The mean of the light behind everything, already within `light`.
    pub open: Vec<[f32; 3]>,
    /// What leads the cleanup of each pixel; none once the frame is cleaned.
    pub detail: Vec<Detail>,
    /// How many rays were sent.
    pub rays: u64,
    /// How many samples all pixels took together.
    pub samples: u64,
    /// The mean error of a pixel as it was drawn, of its colours, its parts and its cover, as a share of the mean light; none for one sample or a black picture.
    pub grain: Option<f64>,
    /// How many pixels had more than `Frame::grain` left when the samples ran out; 0 where that is 0.
    pub over: u32,
}

/// What the eye met in a pixel, the mean of its samples, and how far off its light may be.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Detail {
    /// The likely error of the pixel's light: of each colour, together by how bright they look.
    pub error: f32,
    /// The same with the light in three: the sky's, what stands before the sky, and what things give.
    pub parts: f32,
    /// How far off the cover may be.
    pub cover: f32,
    pub normal: [f32; 3],
    /// How much of the pixel is fibres.
    pub fibre: f32,
    /// How its fibres lie in the picture: the cosine and the sine of twice their angle, less the more they point at the eye.
    pub lies: [f32; 2],
    pub colour: [f32; 3],
    /// How far off `normal`, `fibre`, `lies` and `colour` may be, in this order.
    pub errors: [f32; 4],
}

/// Draws the frames of a film by following light, with the ray hardware.
pub struct Painter {
    tracer: Tracer,
    world: World,
    held: Held,
    path: wgpu::ComputePipeline,
    roll: wgpu::ComputePipeline,
}

fn three([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}

fn both(light: [f32; 4], open: [f32; 4]) -> [f32; 3] {
    let [r, g, b, _] = light;
    [r + open[0], g + open[1], b + open[2]]
}

fn numbers(bytes: &[u8; 96]) -> Rows {
    let mut each = bytes.as_chunks::<4>().0.iter();
    let mut next = || each.next().map_or(0.0, |own| f32::from_ne_bytes(*own));
    std::array::from_fn(|_| std::array::from_fn(|_| next()))
}

struct Film {
    view: wgpu::Buffer,
    sums: Vec<wgpu::Buffer>,
    kept: wgpu::Buffer,
    rays: wgpu::Buffer,
    still: wgpu::Buffer,
}

impl Film {
    fn new(tracer: &Tracer, cells: u64, halves: usize) -> Self {
        let usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
        let sums = (0..halves).map(|_| blank(tracer, cells * SUMS, usage));
        let sums = sums.collect();
        let [kept, rays] = [KEPT, 4].map(|each| blank(tracer, cells * each, usage));
        let view = blank(
            tracer,
            VIEW_BYTES,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let still = BufferUsages::STORAGE | BufferUsages::COPY_DST;
        let still = blank(tracer, cells * 4, still);
        Self {
            view,
            sums,
            kept,
            rays,
            still,
        }
    }
}

const VIEW_BYTES: u64 = 25 * 16 + 16 * 16;

fn seed(number: u32, sample: u32) -> [u32; 2] {
    [sample, (number ^ 0x5bd1_e995).wrapping_mul(0x9E37_79B9)]
}

fn view(ask: &Frame, moment: &Moment, sample: u32) -> Result<Vec<u8>, PaintError> {
    let Moment { lens, studio, .. } = moment;
    let balls = &studio.balls;
    if balls.len() > MOST_BALLS {
        let why = format!("{} balls of light; {MOST_BALLS} at most", balls.len());
        return Err(PaintError::TooBig(why));
    }
    let begins = lens.near >= 0.0 || (lens.parallel && lens.near.is_finite());
    if !(begins && lens.near < lens.far) {
        let (near, far) = (lens.near, lens.far);
        let why = format!("a lens that sees from {near} m to {far} m sees nothing");
        return Err(PaintError::Broken(why));
    }
    let [width, height] = ask.size;
    let [sample, seed] = seed(ask.number, sample);
    let numbers = [
        [width, height, sample, seed],
        [
            count(balls.len())?,
            u32::from(studio.pane.is_some()),
            u32::from(studio.beam.is_some()),
            0,
        ],
    ];
    let parallel = if lens.parallel { 1.0 } else { 0.0 };
    let camera = [
        four(lens.at, lens.opening),
        four(lens.right, lens.focus),
        four(lens.up, lens.tall),
        four(lens.ahead, 0.0),
        [lens.near, lens.far.min(FARTHEST), parallel, 0.0],
    ];
    let [wide, tall] = studio.sky.as_ref().map_or([0; 2], |sky| sky.size);
    let more = [
        count(studio.lamps.len())?,
        count(studio.decals.len())?,
        wide,
        tall,
    ];
    let mut lamps = [[0.0; 4]; 2 * MOST_BALLS];
    for (row, ball) in lamps.as_chunks_mut::<2>().0.iter_mut().zip(balls) {
        *row = [four(ball.at, ball.radius), four(ball.light, 0.0)];
    }
    Ok([
        floats(&camera),
        ints(numbers.as_flattened()),
        floats(&lights(studio)),
        ints(&more),
        floats(&lamps),
    ]
    .concat())
}

fn lights(studio: &Studio) -> [[f32; 4]; 17] {
    let (dome, haze) = (&studio.dome, &studio.haze);
    let (shafts, weather) = (studio.shafts, studio.weather);
    let pane = studio.pane.unwrap_or(Pane {
        towards: [0.0, 1.0, 0.0],
        half: 1.0,
        light: [0.0; 3],
    });
    let beam = studio.beam.unwrap_or(Beam {
        towards: [0.0, 0.0, 1.0],
        light: [0.0; 3],
        at: [0.0; 3],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        soft: 0.1,
    });
    let sun = studio.sun.unwrap_or(Sun {
        towards: [0.0, 1.0, 0.0],
        light: [0.0; 3],
        half: 0.0,
    });
    let shines = if studio.sun.is_some() { 1.0 } else { 0.0 };
    let long = |way: [f32; 3]| dot(way, way).sqrt();
    [
        [
            BOUNCED_LIGHT_CAP,
            CAP_ON_MATTE,
            shafts.density,
            shafts.reach,
        ],
        four(dome.all, 0.0),
        four(unit(dome.glow_towards), dome.glow_power),
        four(dome.glow, 0.0),
        four(dome.floor, 0.0),
        four(unit(pane.towards), pane.half),
        four(pane.light, 0.0),
        four(unit(beam.towards), 0.0),
        four(beam.light, 0.0),
        four(beam.at, beam.soft),
        four(unit(beam.right), long(beam.right)),
        four(unit(beam.up), long(beam.up)),
        four(unit(sun.towards), sun.half.cos()),
        four(sun.light, shines),
        [haze.density, haze.start, haze.falloff, haze.sun],
        four(haze.colour, studio.time),
        [weather.rain, weather.wet, weather.lying, studio.wind],
    ]
}

fn fits(tracer: &Tracer, ask: &Frame) -> Result<u64, PaintError> {
    let [width, height] = ask.size;
    let limits = tracer.device.limits();
    let cells = u64::from(width) * u64::from(height);
    if cells == 0 || ask.samples == 0 || ask.moments.is_empty() {
        let why = "a frame has pixels, samples and a moment".to_owned();
        return Err(PaintError::Broken(why));
    }
    if !(ask.grain >= 0.0 && ask.grain.is_finite()) {
        let why = format!("a pixel cannot keep a grain of {}", ask.grain);
        return Err(PaintError::Broken(why));
    }
    if ask.samples > MOST_SAMPLES {
        let why = format!("{} samples; {MOST_SAMPLES} at most", ask.samples);
        return Err(PaintError::TooBig(why));
    }
    let bytes = most_bytes(&limits);
    let groups = limits.max_compute_workgroups_per_dimension;
    if width.max(height).div_ceil(TILE) > groups || cells > bytes / SUMS {
        return Err(PaintError::TooBig(format!("{width}x{height} pixels")));
    }
    Ok(cells)
}

fn seen_at(sample: u32, samples: u32, moments: u32) -> u64 {
    let [middle, whole] = [2 * u64::from(sample) + 1, 2 * u64::from(samples)];
    let at = middle * u64::from(moments);
    let late = u64::from(2 * middle > whole);
    at.saturating_sub(late) / whole.max(1)
}

fn same(a: &Moment, b: &Moment) -> bool {
    let (one, other) = (&a.studio, &b.studio);
    a.things == b.things
        && one.lamps == other.lamps
        && one.decals == other.decals
        && one.sky == other.sky
}

type Stood<'a> = (&'a Moment, Scene, Vec<wgpu::BindGroup>);

fn shares(samples: u32, halves: u32) -> impl Iterator<Item = u32> {
    (1..=halves).map(move |nth| (samples + halves - nth) / halves)
}

struct Room {
    lamps: wgpu::Buffer,
    decals: wgpu::Buffer,
    sky: wgpu::Buffer,
}

impl Room {
    fn new(tracer: &Tracer, world: &World, studio: &Studio) -> Result<Self, PaintError> {
        let usage = BufferUsages::STORAGE;
        let lamps = studio.lamps.iter();
        let lamps = lamps.flat_map(|one| {
            let clear = if one.casts { one.clear } else { FARTHEST };
            [
                four(one.at, one.radius),
                four(one.light, one.reach),
                [clear, 0.0, 0.0, 0.0],
            ]
        });
        let lamps: Vec<_> = lamps.collect();
        let mut decals = Vec::new();
        for one in &studio.decals {
            let which = picture(world, one.picture)?;
            let [x, y, z] = one.place.map(|row| row[1]);
            decals.push(four(unit([x, y, z]), 0.0));
            decals.extend(one.inverse);
            decals.push(one.colour);
            decals.push([one.soft, f32::from_bits(which), 0.0, 0.0]);
        }
        let mut sky = Vec::new();
        if let Some(own) = &studio.sky {
            let cells = u64::from(own.size[0]) * u64::from(own.size[1]);
            if cells == 0 || cells != u64::from(count(own.texels.len())?) {
                let why = "a sky is not as large as it says".to_owned();
                return Err(PaintError::Broken(why));
            }
            sky.extend(own.texels.iter().map(|light| four(*light, 0.0)));
        }
        Ok(Self {
            lamps: held(tracer, &floats(&lamps), usage),
            decals: held(tracer, &floats(&decals), usage),
            sky: held(tracer, &floats(&sky), usage),
        })
    }
}

impl Painter {
    /// Builds the shapes of `world` on the GPU of `tracer`.
    pub fn new(tracer: Tracer, world: World) -> Result<Self, PaintError> {
        let (held, path, roll) = checked(&tracer, || {
            let held = Held::new(&tracer, &world)?;
            Ok((held, pipeline(&tracer, &PARTS), pipeline(&tracer, &ROLL)))
        })?;
        Ok(Self {
            tracer,
            world,
            held,
            path,
            roll,
        })
    }

    /// Draws a frame. It depends on `ask` and the world alone, never on a clock, so a frame drawn by itself equals the same frame of a whole film, byte by byte, on one machine.
    pub fn paint(&self, ask: &Frame) -> Result<Painted, PaintError> {
        let cells = fits(&self.tracer, ask)?;
        checked(&self.tracer, || {
            let rounds: Vec<_> = rounds(ask, count(ask.moments.len())?).collect();
            let halves = rounds.len().min(2);
            let film = Film::new(&self.tracer, cells, halves);
            let mut pixels = vec![Pixel::default(); usize::try_from(cells).map_err(failed)?];
            let mut last = None;
            for round in rounds {
                let still: Vec<u32> = pixels.iter().map(|own| u32::from(own.still())).collect();
                self.tracer
                    .queue
                    .write_buffer(&film.still, 0, &ints(&still));
                let samples: Vec<_> = shares(round.end, count(halves)?).collect();
                self.sent(ask, round, &film, &mut last)?;
                let sums = film.sums.iter().map(|half| read(&self.tracer, half));
                let sums = sums.collect::<Result<Vec<_>, _>>()?;
                let sums: Vec<_> = sums.iter().map(|half| half.as_chunks().0).collect();
                let mut drawn = [Taken::default(); 2];
                let drawn = drawn.get_mut(..halves).unwrap_or_default();
                for (at, own) in pixels.iter_mut().enumerate() {
                    for ((half, sums), samples) in drawn.iter_mut().zip(&sums).zip(&samples) {
                        half.rows = sums.get(at).map_or_else(Rows::default, numbers);
                        half.samples = *samples;
                    }
                    own.took(drawn);
                }
                if !go_on(ask, &mut pixels)? {
                    break;
                }
            }
            self.developed(ask, &film, &pixels)
        })
    }

    fn sent<'a>(
        &self,
        ask: &'a Frame,
        round: Range<u32>,
        film: &Film,
        last: &mut Option<Stood<'a>>,
    ) -> Result<(), PaintError> {
        let (took, many) = (count(round.len())?, count(ask.moments.len())?);
        let mut own = (0..took).zip(round).peekable();
        for (nth, moment) in (0_u64..).zip(&ask.moments) {
            let here = |(at, _): &(u32, u32)| seen_at(*at, took, many) == nth;
            if !own.peek().is_some_and(here) {
                continue;
            }
            let (scene, groups) = match last.take() {
                Some((before, scene, groups)) if same(before, moment) => (scene, groups),
                _ => self.stand(moment, film)?,
            };
            while let Some((_, sample)) = own.next_if(here) {
                let half = usize::try_from(sample).map_err(failed)? % groups.len();
                let Some(group) = groups.get(half) else {
                    continue;
                };
                let own = view(ask, moment, sample)?;
                self.tracer.queue.write_buffer(&film.view, 0, &own);
                let size = ask.size.map(|side| side.div_ceil(TILE));
                dispatch(&self.tracer, &self.path, group, size)?;
            }
            *last = Some((moment, scene, groups));
        }
        Ok(())
    }

    fn stand(
        &self,
        moment: &Moment,
        film: &Film,
    ) -> Result<(Scene, Vec<wgpu::BindGroup>), PaintError> {
        let Self {
            tracer,
            world,
            held,
            path,
            roll,
        } = self;
        let room = Room::new(tracer, world, &moment.studio)?;
        let scene = Scene::new(tracer, held, world, &moment.things)?;
        let lost = scene.lost(tracer, roll, held)?;
        if !lost.is_empty() {
            return Err(PaintError::Lost(lost));
        }
        let buffers = |sums| {
            [
                &film.view,
                &scene.records,
                &held.meshes.corners,
                &held.meshes.indices,
                &scene.posed,
                &held.surfaces,
                &scene.coats(held).points,
                &scene.coats(held).colours,
                sums,
                &film.kept,
                &film.rays,
                &held.pictures,
                &held.texels,
                &room.lamps,
                &room.decals,
                &room.sky,
                &film.still,
            ]
        };
        let groups = film.sums.iter().map(|sums| {
            let mut resources = vec![(0, scene.world.as_binding())];
            resources.extend((1..).zip(buffers(sums).map(wgpu::Buffer::as_entire_binding)));
            bound(tracer, path, &resources)
        });
        let groups = groups.collect();
        Ok((scene, groups))
    }

    fn developed(&self, ask: &Frame, film: &Film, pixels: &[Pixel]) -> Result<Painted, PaintError> {
        let rays = read(&self.tracer, &film.rays)?;
        let rays = rays.as_chunks::<4>().0.iter();
        let mut out = Painted {
            number: ask.number,
            size: ask.size,
            rays: rays.map(|n| u64::from(u32::from_ne_bytes(*n))).sum(),
            samples: pixels.iter().map(|own| u64::from(own.samples)).sum(),
            over: over(ask, pixels)?,
            ..Painted::default()
        };
        let (mut spread, mut bright, mut cells) = (0.0, 0.0, 0.0);
        for own in pixels {
            let seen = own.tally();
            spread += seen.spread;
            bright += seen.grey;
            cells += 1.0;
            own.developed(&mut out);
        }
        out.grain =
            (ask.samples > 1 && bright > 0.0).then(|| (spread / cells).sqrt() / (bright / cells));
        Ok(out)
    }
}

#[cfg(test)]
mod tests;

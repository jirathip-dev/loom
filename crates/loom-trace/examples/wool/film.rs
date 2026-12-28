use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::Instant;

use loom_trace::{Tracer, wgpu};
use wgpu::BufferUsages;

use crate::number::real;
use crate::tree::{floats, held, ints, place, run};
use crate::vector::{V, add, cross, dot, mul, sub, unit};
use crate::wool::{Fibres, SEGMENTS};
use crate::{Ask, BALLS, COLOURS, NOSE, NOSES, picture};

const EYE: V = [0.0, 0.05, 2.7];
const WALL: f32 = -2.6;
const FOCUS: f32 = 2.58;
const LENS: f32 = 0.017;
const TALL: f32 = 0.325 / 2.7;

const BOUNCED_LIGHT_CAP: f32 = 60.0;

pub(crate) const TILE: u32 = 8;
pub(crate) const LIGHT_BYTES: u64 = 16;
pub(crate) const MOST_SAMPLES: u32 = 1 << 16;

fn row([x, y, z]: V, w: f32) -> [f32; 4] {
    [x, y, z, w]
}

fn camera(ask: &Ask) -> [[f32; 4]; 4] {
    let ahead = unit(sub(add([0.0, 0.012, 0.0], ask.aim), EYE));
    let right = unit(cross(ahead, [0.0, 1.0, 0.0]));
    let up = cross(right, ahead);
    [
        row(EYE, WALL),
        row(right, 0.075),
        row(up, TALL / ask.zoom),
        row(ahead, LENS),
    ]
}

pub(crate) fn can_see(ask: &Ask) -> bool {
    let [_, right, up, ahead] = camera(ask);
    let tall = up[3];
    let wide = tall * real(ask.size[0]) / real(ask.size[1]);
    let [right, up, ahead] = [right, up, ahead].map(place);
    let corner = add(ahead, add(mul(right, wide), mul(up, tall)));
    let rays = [right, up, ahead, unit(mul(corner, FOCUS))];
    tall.is_normal() && rays.iter().all(|ray| (dot(*ray, *ray) - 1.0).abs() < 1e-5)
}

fn view(ask: &Ask, wool: &[Fibres; 2], sample: u32) -> Result<Vec<u8>, Box<dyn Error>> {
    let [width, height] = ask.size;
    let points = u32::try_from(wool[0].points.len())?;
    let colours = u32::try_from(wool[0].colours.len())?;
    let skin = COLOURS.map(|colour| row(mul(colour, 1.15), 0.0));
    let rest = [
        BALLS[0],
        BALLS[1],
        skin[0],
        skin[1],
        row(NOSES[0], 0.0),
        row(NOSES[1], 0.0),
        row(NOSE, 0.0),
        [0.40, 0.42, 1.0, 0.10],
        row(unit([-0.35, 0.40, 0.85]), 5.0),
        [0.0, 0.0, -0.16, 0.42],
        row(unit([-0.30, 0.62, 0.72]), 0.16),
        [26.0, 23.5, 20.5, 0.0],
    ];
    let lamps = [
        [-2.1, 0.92, -0.86, 0.26],
        row(mul([1.0, 0.58, 0.30], 210.0), FOCUS),
        [0.36, 0.42, 0.50, BOUNCED_LIGHT_CAP],
    ];
    let seed = ask.seed.wrapping_mul(0x9E37_79B9);
    let numbers = [width, height, sample, seed, SEGMENTS, points, colours, 0];
    Ok([
        floats(&camera(ask)),
        floats(&lamps),
        ints(&numbers),
        floats(&rest),
    ]
    .concat())
}

struct Stage {
    pipeline: wgpu::ComputePipeline,
    bound: wgpu::BindGroup,
    view: wgpu::Buffer,
    film: wgpu::Buffer,
    rays: wgpu::Buffer,
}

impl Stage {
    fn new(
        tracer: &Tracer,
        scene: &wgpu::Tlas,
        wool: &[Fibres; 2],
        seen: &[u8],
        cells: u64,
    ) -> Self {
        let blank = |each| {
            tracer.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: cells * each,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let both = |bytes: fn(&Fibres) -> Vec<u8>| {
            held(
                tracer,
                &wool.each_ref().map(bytes).concat(),
                BufferUsages::STORAGE,
            )
        };
        let points = both(|wool| floats(&wool.points));
        let colours = both(|wool| ints(&wool.colours));
        let view = held(tracer, seen, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
        let [film, rays, kept] = [LIGHT_BYTES, 4, LIGHT_BYTES].map(blank);
        let shader = wgpu::include_wgsl!("film.wgsl");
        let pipeline = tracer
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &tracer.device.create_shader_module(shader),
                entry_point: None,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
        let buffers = [&view, &points, &colours, &film, &rays, &kept];
        let resources = [scene.as_binding()].into_iter();
        let resources = resources.chain(buffers.map(wgpu::Buffer::as_entire_binding));
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let bound = tracer.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Self {
            pipeline,
            bound,
            view,
            film,
            rays,
        }
    }

    fn sample(&self, tracer: &Tracer, [width, height]: [u32; 2]) -> Result<(), wgpu::PollError> {
        run(tracer, |work| {
            let mut pass = work.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bound, &[]);
            pass.dispatch_workgroups(width.div_ceil(TILE), height.div_ceil(TILE), 1);
        })
    }
}

fn memory(report: &wgpu::AllocatorReport) -> String {
    let [live, reserved] =
        [report.total_allocated_bytes, report.total_reserved_bytes].map(|bytes| bytes / 1_000_000);
    format!("{live} MB in use on the GPU, of {reserved} MB reserved")
}

fn copied(tracer: &Tracer, buffer: &wgpu::Buffer) -> Result<Vec<u8>, Box<dyn Error>> {
    let read = tracer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let (tell, told) = mpsc::channel();
    run(tracer, |work| {
        work.copy_buffer_to_buffer(buffer, 0, &read, 0, buffer.size());
        work.map_buffer_on_submit(&read, wgpu::MapMode::Read, .., move |ready| {
            drop(tell.send(ready));
        });
    })?;
    told.try_recv()??;
    Ok(read.get_mapped_range(..)?.to_vec())
}

struct Developed {
    rows: Vec<Vec<V>>,
    grain: Option<f64>,
}

fn developed(film: &[u8], width: u32, samples: u32) -> Result<Developed, Box<dyn Error>> {
    let n = f64::from(samples);
    let (mut spread, mut bright, mut count) = (0.0, 0.0, 0.0);
    let mut light = Vec::new();
    for pixel in film.as_chunks::<16>().0 {
        let mut sums = pixel
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let [r, g, b, squares] = std::array::from_fn(|_| sums.next().unwrap_or_default());
        let grey = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
        let grey = grey / n;
        spread += (f64::from(squares) / n - grey * grey).max(0.0) / (n - 1.0);
        bright += grey;
        count += 1.0;
        light.push([r, g, b].map(|sum| sum / real(samples)));
    }
    Ok(Developed {
        rows: light
            .chunks(usize::try_from(width)?)
            .map(<[V]>::to_vec)
            .collect(),
        grain: (samples > 1 && bright > 0.0).then(|| (spread / count).sqrt() / (bright / count)),
    })
}

pub(crate) fn shoot(
    tracer: &Tracer,
    scene: &wgpu::Tlas,
    wool: &[Fibres; 2],
    ask: &Ask,
    folder: &Path,
) -> Result<(), Box<dyn Error>> {
    let [width, height] = ask.size;
    let cells = u64::from(width) * u64::from(height);
    let stage = Stage::new(tracer, scene, wool, &view(ask, wool, 0)?, cells);
    run(tracer, |_| {})?;
    if let Some(report) = tracer.device.generate_allocator_report() {
        writeln!(io::stdout(), "{}", memory(&report))?;
    }
    let mut spent = 0.0;
    for sample in 0..ask.samples {
        let start = Instant::now();
        tracer
            .queue
            .write_buffer(&stage.view, 0, &view(ask, wool, sample)?);
        stage.sample(tracer, ask.size)?;
        spent += start.elapsed().as_secs_f64();
        let samples = sample + 1;
        if samples != ask.samples && !ask.marks.contains(&samples) {
            continue;
        }
        let film = developed(&copied(tracer, &stage.film)?, width, samples)?;
        let name = folder.join(format!("wool-{samples}"));
        picture::png(&name.with_extension("png"), ask.size, &film.rows)?;
        picture::pfm(&name.with_extension("pfm"), ask.size, &film.rows)?;
        let rays = copied(tracer, &stage.rays)?;
        let rays = rays.as_chunks::<4>().0.iter();
        let rays: f64 = rays.map(|n| f64::from(u32::from_le_bytes(*n))).sum();
        let each = rays / (f64::from(width) * f64::from(height) * f64::from(samples));
        let grain = film.grain.map_or_else(
            || "unknown".to_owned(),
            |grain| format!("{:.2} %", 100.0 * grain),
        );
        writeln!(
            io::stdout(),
            "{samples} samples: {spent:.1} s, {:.0} million rays/s, {each:.1} rays a sample, grain {grain}",
            rays / spent / 1e6,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

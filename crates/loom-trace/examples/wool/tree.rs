use std::error::Error;
use std::f32::consts::TAU;
use std::sync::mpsc;

use loom_trace::wgpu::util::{BufferInitDescriptor, DeviceExt};
use loom_trace::{Tracer, wgpu};
use wgpu::{AccelerationStructureFlags as Flags, BufferUsages};

use crate::vector::{V, add, cross, dot, mul, sub, unit};
use crate::wool::{Fibres, POINTS, SEGMENTS};

const STILL: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

const TUBE_AS_WIDE_AS_ITS_FIBRE: f32 = 1.209;

pub(crate) fn floats<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    let numbers = rows.iter().flatten();
    numbers.flat_map(|n| n.to_le_bytes()).collect()
}

pub(crate) fn ints(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

pub(crate) fn held(tracer: &Tracer, contents: &[u8], usage: BufferUsages) -> wgpu::Buffer {
    tracer.device.create_buffer_init(&BufferInitDescriptor {
        label: None,
        contents,
        usage,
    })
}

pub(crate) fn run(
    tracer: &Tracer,
    work: impl FnOnce(&mut wgpu::CommandEncoder),
) -> Result<(), wgpu::PollError> {
    let mut encoder = tracer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    work(&mut encoder);
    tracer.queue.submit([encoder.finish()]);
    tracer.device.poll(wgpu::PollType::wait_indefinitely())?;
    Ok(())
}

pub(crate) fn place([x, y, z, _]: [f32; 4]) -> V {
    [x, y, z]
}

fn corners(fibres: &Fibres) -> Vec<V> {
    let mut corners = Vec::with_capacity(fibres.points.len() * 3);
    for fibre in fibres.points.chunks(POINTS) {
        let before = fibre.first().into_iter().chain(fibre);
        let after = fibre.iter().skip(1).chain(fibre.last());
        let mut across = [0.31, 0.77, 0.55];
        for (point, (before, after)) in fibre.iter().zip(before.zip(after)) {
            let along = unit(sub(place(*after), place(*before)));
            across = unit(sub(across, mul(along, dot(across, along))));
            let side = cross(along, across);
            for turn in [0.0, 1.0, 2.0] {
                let (sin, cos) = (turn * TAU / 3.0).sin_cos();
                let out = add(mul(across, cos), mul(side, sin));
                corners.push(add(
                    place(*point),
                    mul(out, point[3] * TUBE_AS_WIDE_AS_ITS_FIBRE),
                ));
            }
        }
    }
    corners
}

fn faces(fibres: u32) -> impl Iterator<Item = u32> {
    let rings = (0..fibres).flat_map(|fibre| {
        let first = fibre * (SEGMENTS + 1);
        first..first + SEGMENTS
    });
    rings.flat_map(|ring| {
        [(0, 1), (1, 2), (2, 0)]
            .into_iter()
            .flat_map(move |(a, b)| {
                let (a, b) = (ring * 3 + a, ring * 3 + b);
                [a, b, a + 3, b, b + 3, a + 3]
            })
    })
}

pub(crate) fn shape(tracer: &Tracer, fibres: &Fibres) -> Result<wgpu::Blas, Box<dyn Error>> {
    let corners = corners(fibres);
    let faces: Vec<u32> = faces(u32::try_from(fibres.colours.len())?).collect();
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: u32::try_from(corners.len())?,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(u32::try_from(faces.len())?),
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let blas = tracer.device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("wool"),
            flags: Flags::PREFER_FAST_TRACE | Flags::ALLOW_COMPACTION,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size.clone()],
        },
    );
    let corners = held(tracer, &floats(&corners), BufferUsages::BLAS_INPUT);
    let faces = held(tracer, &ints(&faces), BufferUsages::BLAS_INPUT);
    let geometry = wgpu::BlasTriangleGeometry {
        size: &size,
        vertex_buffer: &corners,
        first_vertex: 0,
        vertex_stride: 12,
        index_buffer: Some(&faces),
        first_index: Some(0),
        transform_buffer: None,
        transform_buffer_offset: None,
    };
    let entry = wgpu::BlasBuildEntry {
        blas: &blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![geometry]),
    };
    run(tracer, |work| {
        work.build_acceleration_structures([&entry], []);
    })?;
    let (tell, told) = mpsc::channel();
    blas.prepare_compaction_async(move |ready| drop(tell.send(ready)));
    tracer.device.poll(wgpu::PollType::wait_indefinitely())?;
    told.try_recv()??;
    Ok(blas)
}

pub(crate) fn smaller(tracer: &Tracer, blas: &wgpu::Blas) -> Result<wgpu::Blas, wgpu::PollError> {
    let small = tracer.queue.compact_blas(blas);
    tracer.queue.submit([]);
    tracer.device.poll(wgpu::PollType::wait_indefinitely())?;
    Ok(small)
}

pub(crate) fn scene(tracer: &Tracer, wool: &[Fibres; 2]) -> Result<wgpu::Tlas, Box<dyn Error>> {
    let first = smaller(tracer, &shape(tracer, &wool[0])?)?;
    let second = smaller(tracer, &shape(tracer, &wool[1])?)?;
    placed(tracer, &[first, second])
}

pub(crate) fn placed(
    tracer: &Tracer,
    shapes: &[wgpu::Blas; 2],
) -> Result<wgpu::Tlas, Box<dyn Error>> {
    let mut scene = tracer.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("scene"),
        max_instances: 2,
        flags: Flags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    for (which, shape) in (0..).zip(shapes) {
        let slot = usize::try_from(which)?;
        if let Some(slot) = scene.get_mut_single(slot) {
            *slot = Some(wgpu::TlasInstance::new(shape, STILL, which, 0xff));
        }
    }
    run(tracer, |work| {
        work.build_acceleration_structures([], [&scene]);
    })?;
    Ok(scene)
}

mod frames;
mod grain;
mod repeat;
mod scenes;
mod shots;
mod thin;
mod through;
mod yard;

use loom_trace::{TraceError, Tracer, wgpu};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{AccelerationStructureFlags, AccelerationStructureUpdateMode, BufferUsages};

const OPAQUE: wgpu::AccelerationStructureGeometryFlags =
    wgpu::AccelerationStructureGeometryFlags::OPAQUE;
const STILL: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
const NO_LABEL: wgpu::CommandEncoderDescriptor<'static> =
    wgpu::CommandEncoderDescriptor { label: None };

fn tracer() -> Option<Tracer> {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    match Tracer::open() {
        Ok(tracer) => Some(tracer),
        Err(why @ TraceError::NoRays(_)) => {
            eprintln!("ray test skipped: {why}");
            None
        }
        Err(why) => {
            assert!(!must, "LOOM_GPU=required, but: {why}");
            eprintln!("ray test skipped: {why}; set LOOM_GPU=required to fail instead");
            None
        }
    }
}

fn filled(device: &wgpu::Device, numbers: &[f32], usage: BufferUsages) -> wgpu::Buffer {
    let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_ne_bytes()).collect();
    device.create_buffer_init(&BufferInitDescriptor {
        label: None,
        contents: &bytes,
        usage,
    })
}

fn bottom(device: &wgpu::Device, sizes: wgpu::BlasGeometrySizeDescriptors) -> wgpu::Blas {
    let wanted = wgpu::CreateBlasDescriptor {
        label: None,
        flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: AccelerationStructureUpdateMode::Build,
    };
    device.create_blas(&wanted, sizes)
}

fn built(tracer: &Tracer, blas: &wgpu::Blas, geometry: wgpu::BlasGeometries<'_>) {
    let mut work = tracer.device.create_command_encoder(&NO_LABEL);
    let build = wgpu::BlasBuildEntry { blas, geometry };
    work.build_acceleration_structures([&build], []);
    tracer.queue.submit([work.finish()]);
    let done = wgpu::PollType::wait_indefinitely();
    tracer.device.poll(done).unwrap();
}

fn triangle(tracer: &Tracer) -> wgpu::Blas {
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 3,
        index_format: None,
        index_count: None,
        flags: OPAQUE,
    };
    let corners = [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0];
    let corners = filled(&tracer.device, &corners, BufferUsages::BLAS_INPUT);
    let descriptors = vec![size.clone()];
    let sizes = wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors };
    let flat = bottom(&tracer.device, sizes);
    let geometry = wgpu::BlasTriangleGeometry {
        size: &size,
        vertex_buffer: &corners,
        first_vertex: 0,
        vertex_stride: 12,
        index_buffer: None,
        first_index: None,
        transform_buffer: None,
        transform_buffer_offset: None,
    };
    let geometry = wgpu::BlasGeometries::TriangleGeometries(vec![geometry]);
    built(tracer, &flat, geometry);
    flat
}

fn boxed(tracer: &Tracer) -> wgpu::Blas {
    let size = wgpu::BlasAABBGeometrySizeDescriptor {
        primitive_count: 1,
        flags: OPAQUE,
    };
    let cage = [2.5, -0.5, -0.5, 3.5, 0.5, 0.5];
    let cage = filled(&tracer.device, &cage, BufferUsages::BLAS_INPUT);
    let descriptors = vec![size.clone()];
    let sizes = wgpu::BlasGeometrySizeDescriptors::AABBs { descriptors };
    let round = bottom(&tracer.device, sizes);
    let geometry = wgpu::BlasAabbGeometry {
        size: &size,
        stride: 24,
        aabb_buffer: &cage,
        primitive_offset: 0,
    };
    let geometry = wgpu::BlasGeometries::AabbGeometries(vec![geometry]);
    built(tracer, &round, geometry);
    round
}

fn world(tracer: &Tracer) -> wgpu::Tlas {
    let mut top = tracer.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: None,
        max_instances: 2,
        flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: AccelerationStructureUpdateMode::Build,
    });
    top[0] = Some(wgpu::TlasInstance::new(&triangle(tracer), STILL, 7, 0xff));
    top[1] = Some(wgpu::TlasInstance::new(&boxed(tracer), STILL, 9, 0xff));
    let mut work = tracer.device.create_command_encoder(&NO_LABEL);
    work.build_acceleration_structures([], [&top]);
    tracer.queue.submit([work.finish()]);
    top
}

fn answers(device: &wgpu::Device, read: &wgpu::Buffer) -> Vec<[f32; 4]> {
    read.map_async(wgpu::MapMode::Read, .., Result::unwrap);
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = read.get_mapped_range(..).unwrap().to_vec();
    let words = bytes.as_chunks::<4>().0;
    let numbers: Vec<f32> = words.iter().map(|n| f32::from_ne_bytes(*n)).collect();
    numbers.as_chunks::<4>().0.to_vec()
}

fn traced(tracer: &Tracer, rays: &[[[f32; 3]; 2]]) -> Vec<[f32; 4]> {
    let device = &tracer.device;
    let top = world(tracer);
    let numbers: Vec<f32> = rays
        .iter()
        .flatten()
        .flat_map(|[x, y, z]| [*x, *y, *z, 0.0])
        .collect();
    let asked = filled(device, &numbers, BufferUsages::STORAGE);
    let size = u64::try_from(rays.len()).unwrap() * 16;
    let buffer = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let hits = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let read = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &device.create_shader_module(wgpu::include_wgsl!("rays.wgsl")),
        entry_point: None,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            entry(0, top.as_binding()),
            entry(1, asked.as_entire_binding()),
            entry(2, hits.as_entire_binding()),
        ],
    });
    let mut work = device.create_command_encoder(&NO_LABEL);
    {
        let mut pass = work.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(u32::try_from(rays.len()).unwrap(), 1, 1);
    }
    work.copy_buffer_to_buffer(&hits, 0, &read, 0, size);
    tracer.queue.submit([work.finish()]);
    answers(device, &read)
}

#[test]
fn a_ray_meets_a_triangle_and_a_curve_of_our_own_in_a_box() {
    let Some(tracer) = tracer() else { return };
    println!("{:?}", tracer.adapter.get_info());
    let ahead = [0.0, 0.0, -1.0];
    let rays = [
        [[0.0, 0.0, 5.0], ahead],
        [[3.0, 0.0, 5.0], ahead],
        [[3.3, 0.0, 5.0], ahead],
        [[3.45, 0.45, 5.0], ahead],
        [[-5.0, 0.0, 5.0], ahead],
        [[0.0, 0.0, 5.0], [0.0, 0.0, 1.0]],
    ];
    let wanted = [
        [1.0, 5.0, 7.0],
        [2.0, 4.5, 9.0],
        [2.0, 4.6, 9.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let hits = traced(&tracer, &rays);
    println!("{hits:?}");
    for (at, (hit, wanted)) in hits.iter().zip(wanted).enumerate() {
        let near = hit.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-4);
        assert!(near, "ray {at}: {hit:?}, not {wanted:?}");
    }
    assert!(
        hits[3][3] >= 1.0,
        "a miss inside the box still asked our test"
    );
    assert_eq!(hits, traced(&tracer, &rays), "the same rays, the same hits");
}

use crate::stage;
use loom_render::recipe::{STYLE, wgsl};
use loom_render::wgpu::{self, util::DeviceExt};

const TOLERANCE: f32 = 1e-5;

const WRAP: u32 = 0;
const HEMISPHERE: u32 = 1;
const RIM: u32 = 2;
const FUZZ: u32 = 3;

const VECTORS: [(u32, f32, f32, f32); 21] = [
    (WRAP, 1.0, 0.5, 1.0),
    (WRAP, 0.0, 0.5, 0.333_333_33),
    (WRAP, -0.3, 0.5, 0.133_333_33),
    (WRAP, -0.8, 0.5, 0.0),
    (WRAP, 0.4, 0.0, 0.4),
    (WRAP, -0.2, 0.0, 0.0),
    (WRAP, 0.25, 1.0, 0.625),
    (HEMISPHERE, -1.0, 0.0, 0.0),
    (HEMISPHERE, -0.5, 0.0, 0.25),
    (HEMISPHERE, 0.0, 0.0, 0.5),
    (HEMISPHERE, 0.3, 0.0, 0.65),
    (HEMISPHERE, 1.0, 0.0, 1.0),
    (RIM, 1.0, 0.0, 0.0),
    (RIM, 0.8, 0.0, 0.017_888_544),
    (RIM, 0.5, 0.0, 0.176_776_7),
    (RIM, 0.1, 0.0, 0.768_433_5),
    (RIM, 0.0, 0.0, 1.0),
    (RIM, -0.4, 0.0, 1.0),
    (FUZZ, 0.0, 0.0, 0.93),
    (FUZZ, 0.5, 0.0, 0.99),
    (FUZZ, 1.0, 0.0, 1.05),
];

const KERNEL: &str = "
@group(0) @binding(0) var<storage, read> cases: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> got: array<f32>;

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cases[id.x];
    switch u32(c.x) {
        case 0u: { got[id.x] = wrap_diffuse(c.y, c.z); }
        case 1u: { got[id.x] = hemisphere(c.y); }
        case 2u: { got[id.x] = rim(c.y); }
        default: { got[id.x] = fuzzed(c.y); }
    }
}
";

fn run(device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<f32> {
    let words: Vec<f32> = VECTORS
        .iter()
        .flat_map(|(term, a, b, _)| [f32::from(u16::try_from(*term).unwrap()), *a, *b, 0.0])
        .collect();
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cases"),
        contents: bytemuck::cast_slice(&words),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = u64::try_from(VECTORS.len() * 4).unwrap();
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("got"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let module = device.create_shader_module(wgsl("vectors", &[STYLE, KERNEL]));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("vectors"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(u32::try_from(VECTORS.len()).unwrap(), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
    queue.submit([encoder.finish()]);
    read(device, &readback)
}

fn read(device: &wgpu::Device, readback: &wgpu::Buffer) -> Vec<f32> {
    let (sent, mapped) = std::sync::mpsc::channel();
    readback.map_async(wgpu::MapMode::Read, .., move |result| {
        sent.send(result).ok();
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    mapped.recv().unwrap().unwrap();
    let view = readback.get_mapped_range(..).unwrap();
    bytemuck::cast_slice::<u8, f32>(&view).to_vec()
}

#[test]
fn the_four_terms_meet_looms_vectors() {
    let Some(device) = stage::device((8, 8)) else {
        return;
    };
    let got = run(device.wgpu(), device.queue());
    assert_eq!(got.len(), VECTORS.len());
    for ((term, a, b, want), got) in VECTORS.iter().zip(got) {
        assert!(
            (got - want).abs() <= TOLERANCE,
            "term {term} at ({a}, {b}): {got}, expected {want}"
        );
    }
}

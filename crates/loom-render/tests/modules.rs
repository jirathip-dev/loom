use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::recipe::{Recipe, pipeline};
use loom_render::{
    Attach, Device, Eye, Frame, Gpu, GpuError, Instance, Light, Mat4, Material, Module, Scene,
    Stylised, Target, Tone, Vec3, Vertex, wgpu,
};

const SIZE: (u32, u32) = (320, 180);

fn two_draws(gpu: &mut Gpu) -> Scene {
    let corner = |x: f32, y: f32| Vertex {
        at: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [x, y],
        colour: [255; 4],
    };
    let triangle = gpu.mesh(
        &[corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)],
        &[0, 1, 2],
    );
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let cloth = gpu.material(&Material {
        colour: [0.6, 0.15, 0.1],
        sheen: [0.8; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised: Stylised::default(),
    });
    let eye = Eye {
        view: look_at_mat4(Vec3::new(0.0, 1.0, 6.0), Vec3::ZERO, Vec3::Y),
        proj: directx::perspective(1.0, 16.0 / 9.0, 0.1, 100.0),
    };
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye, light, [0.4, 0.6, 0.9], [0.1; 3]);
    let at = |x| Instance::new(Mat4::from_translation(Vec3::new(x, 0.0, 0.0)), [1.0; 4]);
    scene.draw(triangle, cloth, &[at(-1.0), at(1.0)]);
    scene.draw(triangle, cloth, &[at(0.0)]);
    scene
}

type Line = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    u32,
);

fn ran(device: &Device) -> Vec<Line> {
    device
        .recorded()
        .iter()
        .map(|p| (p.pass, p.colour, p.depth, p.draws))
        .collect()
}

const BLOOM: Line = ("bloom", Some("bloom"), None, 1);

const DEFAULT_LIST: [Line; 20] = [
    ("shadow", None, Some("shadow"), 2),
    ("shadow", None, Some("shadow"), 2),
    ("shadow", None, Some("shadow"), 2),
    ("prepass", Some("normal"), Some("depth"), 2),
    ("ao", Some("occlusion"), None, 1),
    ("lit", Some("hdr"), Some("depth"), 2),
    ("sky", Some("hdr"), Some("depth"), 1),
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    BLOOM,
    ("bloom", Some("hdr"), None, 1),
    ("exposure", Some("exposure"), None, 1),
    ("grade", Some("lut"), None, 1),
    ("tone", Some("output"), None, 1),
];

#[test]
fn the_default_list_records_its_passes_in_order() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let stats = gpu.render(&scene).unwrap();
    assert_eq!((stats.draws, stats.triangles), (2, 3));
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

struct Haze {
    hdr: Target,
    pipeline: wgpu::RenderPipeline,
}

impl Haze {
    fn new(device: &mut Device, hdr: Target) -> Self {
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "haze",
                shader: wgpu::ShaderModuleDescriptor {
                    label: Some("haze"),
                    source: wgpu::ShaderSource::Wgsl(
                        "@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                            let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                            return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
                        }
                        @fragment fn fs_main() -> @location(0) vec4<f32> {
                            return vec4<f32>(0.0);
                        }"
                        .into(),
                    ),
                },
                layouts: &[],
                mesh: false,
                cull: None,
                target: Some(device.format(hdr)),
                blend: None,
                depth: None,
            },
        );
        Self { hdr, pipeline }
    }
}

impl Module for Haze {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass("haze", Some(Attach::keep(self.hdr)), None);
        pass.set_pipeline(&self.pipeline);
        pass.fullscreen();
    }
}

#[test]
fn a_callers_module_runs_where_the_caller_records_it() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let mut haze = Haze::new(&mut gpu.device, gpu.modules.lit.hdr);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    let list = &mut gpu.modules;
    list.shadow.record(&mut frame);
    list.prepass.record(&mut frame);
    list.ao.record(&mut frame);
    list.lit.record(&mut frame);
    list.sky.record(&mut frame);
    haze.record(&mut frame);
    list.tone.record(&mut frame);
    frame.submit().unwrap();
    let passes: Vec<_> = gpu.device.recorded().iter().map(|p| p.pass).collect();
    assert_eq!(
        passes,
        [
            "shadow", "shadow", "shadow", "prepass", "ao", "lit", "sky", "haze", "tone"
        ]
    );
}

#[test]
fn a_list_may_leave_out_bloom_exposure_and_grade() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let output = gpu.device.output();
    let mut plain = Tone::new(&mut gpu.device, gpu.modules.lit.hdr, output, None, None);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    let list = &mut gpu.modules;
    list.shadow.record(&mut frame);
    list.prepass.record(&mut frame);
    list.ao.record(&mut frame);
    list.lit.record(&mut frame);
    list.sky.record(&mut frame);
    plain.record(&mut frame);
    frame.submit().unwrap();
    let mut passes: Vec<Line> = DEFAULT_LIST.to_vec();
    passes.retain(|line| !matches!(line.0, "bloom" | "exposure" | "grade"));
    assert_eq!(ran(&gpu.device), passes);
}

#[test]
fn a_resize_then_a_second_frame_records_the_same_passes() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    gpu.render(&scene).unwrap();
    gpu.resize((640, 360));
    gpu.render(&scene).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn a_dropped_frame_leaves_the_last_submitted_log() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    gpu.render(&scene).unwrap();
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    gpu.modules.tone.record(&mut frame);
    drop(frame);
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn a_recording_device_has_no_pixels() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    gpu.render(&scene).unwrap();
    assert!(matches!(gpu.pixels(), Err(GpuError::Readback(_))));
}

struct Miswired {
    depth: Target,
    pipeline: wgpu::RenderPipeline,
}

impl Module for Miswired {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass("miswired", Some(Attach::keep(self.depth)), None);
        pass.set_pipeline(&self.pipeline);
        pass.fullscreen();
    }
}

#[test]
#[should_panic(expected = "Attachment format Depth32Float is not a color format")]
fn a_miswired_module_fails_with_no_gpu() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let haze = Haze::new(&mut gpu.device, gpu.modules.lit.hdr);
    let mut miswired = Miswired {
        depth: gpu.modules.prepass.depth,
        pipeline: haze.pipeline,
    };
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    miswired.record(&mut frame);
    frame.submit().unwrap();
}

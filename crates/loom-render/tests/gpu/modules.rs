use crate::stage::{self, gpu};
use loom_render::recipe::{FullscreenPass, Recipe, Shared, pipeline, wgsl};
use loom_render::{
    Attach, Device, Frame, Gpu, GpuError, Light, Module, Scene, Target, Tone, Vec3, wgpu,
};

pub const SIZE: (u32, u32) = (320, 180);

pub fn two_draws(gpu: &mut Gpu) -> Scene {
    let corner = |x: f32, y: f32| stage::vertex(Vec3::new(x, y, 0.0), Vec3::Z, [x, y]);
    let triangle = gpu.mesh(
        &[corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)],
        &[0, 1, 2],
    );
    let cloth = stage::felt(gpu, [0.6, 0.15, 0.1], 0.8, 0.4);
    let eye = stage::eye(Vec3::new(0.0, 1.0, 6.0), Vec3::ZERO, SIZE);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye, light, [0.4, 0.6, 0.9], [0.1; 3]);
    let at = |x| stage::once(Vec3::X * x)[0];
    scene.draw(triangle, cloth, &[at(-1.0), at(1.0)]);
    scene.draw(triangle, cloth, &[at(0.0)]);
    scene
}

pub type Line = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    u32,
);

pub fn ran(device: &Device) -> Vec<Line> {
    device
        .recorded()
        .iter()
        .map(|p| (p.pass, p.colour, p.depth, p.draws))
        .collect()
}

const BLOOM: Line = ("bloom", Some("bloom"), None, 1);

pub const DEFAULT_LIST: [Line; 21] = [
    ("shadow", None, Some("shadow"), 2),
    ("shadow", None, Some("shadow"), 0),
    ("shadow", None, Some("shadow"), 0),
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
    ("bloom", Some("glowing"), None, 1),
    ("exposure", Some("exposure grid"), None, 1),
    ("exposure", Some("exposure"), None, 1),
    ("tone", Some("toned"), None, 1),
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

struct Haze(Target, FullscreenPass);

impl Haze {
    fn new(device: &Device, hdr: Target) -> Self {
        let clear = "@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }";
        let recipe = Recipe::screen("haze", clear, device.format(hdr));
        Self(
            hdr,
            FullscreenPass::new(device, &[], Shared::Effects, recipe),
        )
    }
}

impl Module for Haze {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let (to, pass) = (Attach::keep(self.0), &mut self.1);
        pass.record(frame, to, &[]);
        pass.record_into(frame, &[to], &[]);
        pass.record_with(frame, to, &[], [0.0; 4], 1.0);
    }
}

#[test]
fn a_callers_module_runs_where_the_caller_records_it() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let mut haze = Haze::new(&gpu.device, gpu.modules.lit.hdr);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    stage::to_the_sky(&mut gpu.modules, &mut frame);
    haze.record(&mut frame);
    gpu.modules.tone.record(&mut frame);
    frame.submit().unwrap();
    let passes: Vec<_> = gpu.device.recorded().iter().map(|p| p.pass).collect();
    assert_eq!(
        passes,
        [
            "shadow", "shadow", "shadow", "prepass", "ao", "lit", "sky", "haze", "haze", "haze",
            "tone", "tone"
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
    stage::to_the_sky(&mut gpu.modules, &mut frame);
    plain.record(&mut frame);
    frame.submit().unwrap();
    let mut passes: Vec<Line> = DEFAULT_LIST.to_vec();
    passes.retain(|line| !matches!(line.0, "bloom" | "exposure"));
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

#[test]
#[should_panic(expected = "Attachment format Depth32Float is not a color format")]
fn a_miswired_module_fails_with_no_gpu() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = two_draws(&mut gpu);
    let mut haze = Haze::new(&gpu.device, gpu.modules.lit.hdr);
    haze.0 = gpu.modules.prepass.depth;
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    haze.record(&mut frame);
    frame.submit().unwrap();
}

const MAGENTA: [u8; 3] = [255, 0, 255];

struct Overlay {
    pipeline: wgpu::RenderPipeline,
}

const QUAD: &str = "@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    return vec4<f32>(corners[i] * 0.5 - 0.25, 0.0, 1.0);
}
@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 0.0, 1.0, 1.0); }";

impl Overlay {
    fn new(device: &Device) -> Self {
        let shader = wgsl("overlay", &[QUAD]);
        let recipe = Recipe::fullscreen("overlay", shader, device.format(device.output()));
        let pipeline = pipeline(device.wgpu(), recipe);
        Self { pipeline }
    }
}

impl Module for Overlay {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let target = frame.output();
        let mut pass = target
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        pass.set_pipeline(&self.pipeline);
        pass.draw(0..6, 0..1);
    }
}

fn green_ball(gpu: &mut Gpu) -> Scene {
    let light = Light {
        towards: Vec3::new(0.3, 1.0, 0.5).normalize(),
        colour: [3.0; 3],
    };
    let eye = stage::eye(Vec3::Z * 4.0, Vec3::ZERO, SIZE);
    let mut scene = Scene::new(eye, light, [0.2, 0.3, 0.5], [0.3; 3]);
    let [_, mesh] = stage::meshes(gpu);
    let material = stage::felt(gpu, [0.2, 0.8, 0.2], 0.0, 0.0);
    scene.draw(mesh, material, &stage::once(Vec3::ZERO));
    scene
}

fn shot(gpu: &mut Gpu, scene: &Scene, overlay: Option<&mut Overlay>) -> Vec<u8> {
    let mut frame = gpu.device.frame(scene).unwrap().unwrap();
    gpu.modules.record(&mut frame);
    if let Some(overlay) = overlay {
        overlay.record(&mut frame);
    }
    frame.submit().unwrap();
    gpu.pixels().unwrap()
}

fn at(image: &[u8], x: usize, y: usize) -> [u8; 3] {
    stage::texel(image, SIZE, (x, y))
}

#[test]
fn a_module_draws_its_own_pass_over_the_tone_mapped_scene() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let scene = green_ball(&mut gpu);
    let mut overlay = Overlay::new(&gpu.device);
    let plain = shot(&mut gpu, &scene, None);
    let topped = shot(&mut gpu, &scene, Some(&mut overlay));
    assert_ne!(at(&plain, 160, 90), MAGENTA, "the ball is under the quad");
    assert_ne!(at(&plain, 160, 90), at(&plain, 10, 10), "the ball is drawn");
    for (x, y) in [(160, 90), (125, 70), (195, 110)] {
        assert_eq!(at(&topped, x, y), MAGENTA, "({x}, {y}) under the quad");
    }
    for (x, y) in [(10, 10), (160, 40), (100, 90), (220, 90)] {
        let what = format!("({x}, {y}) off the quad");
        stage::assert_alike(&at(&topped, x, y), &at(&plain, x, y), &what);
    }
}

#[test]
fn a_module_pass_on_the_output_leaves_the_recorded_passes_alone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = green_ball(&mut gpu);
    let mut overlay = Overlay::new(&gpu.device);
    gpu.render(&scene).unwrap();
    let before = gpu.device.recorded().to_vec();
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    gpu.modules.record(&mut frame);
    overlay.record(&mut frame);
    frame.submit().unwrap();
    assert_eq!(gpu.device.recorded(), before);
}

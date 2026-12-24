mod effects;
mod stage;
mod stream;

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

const MAGENTA: [u8; 3] = [255, 0, 255];

struct Overlay {
    pipeline: wgpu::RenderPipeline,
}

impl Overlay {
    fn new(device: &Device) -> Self {
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "overlay",
                shader: wgpu::ShaderModuleDescriptor {
                    label: Some("overlay"),
                    source: wgpu::ShaderSource::Wgsl(
                        "@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                            let corners = array(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
                            return vec4<f32>(corners[i] * 0.5 - 0.25, 0.0, 1.0);
                        }
                        @fragment fn fs_main() -> @location(0) vec4<f32> {
                            return vec4<f32>(1.0, 0.0, 1.0, 1.0);
                        }"
                        .into(),
                    ),
                },
                layouts: &[],
                mesh: false,
                cull: None,
                target: Some(device.format(device.output())),
                blend: None,
                depth: None,
            },
        );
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
    let (vertices, indices) = stage::ball(1.0);
    let mesh = gpu.mesh(&vertices, &indices);
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let material = gpu.material(&Material {
        colour: [0.2, 0.8, 0.2],
        sheen: [0.0; 3],
        roughness: 0.6,
        fuzz: 0.0,
        fibre,
        stylised: loom_render::Stylised::default(),
    });
    scene.draw(mesh, material, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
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
    let i = (y * 320 + x) * 4;
    [image[i], image[i + 1], image[i + 2]]
}

#[test]
fn a_module_draws_its_own_pass_over_the_tone_mapped_scene() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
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
        assert_eq!(
            at(&topped, x, y),
            at(&plain, x, y),
            "({x}, {y}) off the quad"
        );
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

#[test]
fn pbr_water_point_lights_and_atmosphere_record_cleanly_without_a_gpu() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let (vertices, indices) = stage::plane();
    let plane = gpu.mesh(&vertices, &indices);
    let tex = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let pbr = gpu.surface(&loom_render::PbrSurface {
        colour: [0.5, 0.4, 0.3],
        roughness: 0.4,
        metallic: 0.6,
        emissive: [0.2, 0.1, 0.0],
        texture: tex,
        world_tiles: 1.5,
        bump: 0.8,
        hemisphere: Some(loom_render::Hemisphere {
            warm: [1.0; 3],
            cool: [0.5; 3],
        }),
    });
    let water = gpu.water(&loom_render::Water::default());
    let eye = stage::eye(Vec3::new(0.0, 5.0, 10.0), Vec3::ZERO, SIZE);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3).normalize(),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye, light, [0.2, 0.4, 0.7], [0.2; 3])
        .with_atmosphere(loom_render::Atmosphere::clear_day())
        .with_time(12.5);
    scene.point_light(loom_render::PointLight {
        position: Vec3::new(0.0, 2.0, 0.0),
        colour: [4.0, 3.0, 2.0],
        radius: 6.0,
    });
    scene.draw(plane, pbr, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
    scene.draw(
        plane,
        water,
        &[Instance::new(
            Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0)),
            [1.0; 4],
        )],
    );
    let stats = gpu.render(&scene).unwrap();
    assert_eq!(stats.draws, 2);
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

fn sample_scene_uniform(gpu: &mut Gpu, scene: &Scene) -> ([f32; 3], f32, f32, f32) {
    let frame = gpu.device.frame(scene).unwrap().unwrap();
    let u = *frame.scene();
    drop(frame);
    let scales = u.cascades.map(|m| m.x_axis.truncate().length());
    (scales, u.light[3], u.towards[3], u.ambient[3])
}

#[test]
fn shadow_cascades_ignore_altitude_and_scale_with_range() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3).normalize(),
        colour: [3.0; 3],
    };
    let low_eye = stage::eye(Vec3::new(0.0, 1.0, 6.0), Vec3::new(0.0, 1.0, 0.0), SIZE);
    let raised_eye = stage::eye(Vec3::new(0.0, 101.0, 6.0), Vec3::new(0.0, 101.0, 0.0), SIZE);
    let (low_scales, _, _, default_bias) =
        sample_scene_uniform(&mut gpu, &Scene::new(low_eye, light, [0.2; 3], [0.2; 3]));
    let (raised_scales, _, _, raised_bias) =
        sample_scene_uniform(&mut gpu, &Scene::new(raised_eye, light, [0.2; 3], [0.2; 3]));
    assert!((default_bias - 1.0).abs() < 1e-6);
    assert!((raised_bias - 1.0).abs() < 1e-6);
    for (a, b) in low_scales.iter().zip(&raised_scales) {
        assert!(
            (a - b).abs() < 1e-5,
            "raised terrain cascades should match ground precision: {low_scales:?} vs {raised_scales:?}"
        );
    }

    let wide_eye = Eye {
        view: look_at_mat4(Vec3::new(0.0, 1.0, 6.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
        proj: directx::perspective(1.0, 16.0 / 9.0, 0.1, 400.0),
    };
    let (default_scales, _, _, base_bias) =
        sample_scene_uniform(&mut gpu, &Scene::new(wide_eye, light, [0.2; 3], [0.2; 3]));
    let (far_scales, _, _, far_bias) = sample_scene_uniform(
        &mut gpu,
        &Scene::new(wide_eye, light, [0.2; 3], [0.2; 3]).with_shadow_range(320.0),
    );
    let (_, _, _, max_bias) = sample_scene_uniform(
        &mut gpu,
        &Scene::new(wide_eye, light, [0.2; 3], [0.2; 3]).with_shadow_range(2_000.0),
    );
    let (_, _, _, min_bias) = sample_scene_uniform(
        &mut gpu,
        &Scene::new(wide_eye, light, [0.2; 3], [0.2; 3]).with_shadow_range(12.0),
    );
    assert!((min_bias - 0.1).abs() < 1e-5);
    assert!((far_bias - 320.0 / 120.0).abs() < 1e-5);
    assert!((max_bias - 2_000.0 / 120.0).abs() < 1e-4);
    assert!(min_bias < base_bias && base_bias < far_bias && far_bias < max_bias);
    for (near_s, wide_s) in default_scales.iter().zip(&far_scales) {
        assert!(
            *wide_s < *near_s * 0.5,
            "wider shadow range should expand cascade ortho radius: {default_scales:?} vs {far_scales:?}"
        );
    }

    let bad_range = Scene::new(low_eye, light, [0.2; 3], [0.2; 3]).with_shadow_range(f32::NAN);
    let (bad_scales, _, _, bad_bias) = sample_scene_uniform(&mut gpu, &bad_range);
    assert_eq!(bad_scales, low_scales);
    assert!((bad_bias - 1.0).abs() < 1e-6);
}

#[test]
fn point_lights_reject_non_finite_positions_and_time_wraps() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3).normalize(),
        colour: [3.0; 3],
    };
    let eye = stage::eye(Vec3::new(0.0, 1.0, 6.0), Vec3::new(0.0, 1.0, 0.0), SIZE);
    let mut bad_lights = Scene::new(eye, light, [0.2; 3], [0.2; 3]).with_time(4096.0 * 10.0 + 12.5);
    bad_lights.point_light(loom_render::PointLight {
        position: Vec3::new(f32::NAN, 1.0, 0.0),
        colour: [10.0; 3],
        radius: 5.0,
    });
    bad_lights.point_light(loom_render::PointLight {
        position: Vec3::new(0.0, f32::INFINITY, 0.0),
        colour: [10.0; 3],
        radius: 5.0,
    });
    let (_, count, wrapped_time, _) = sample_scene_uniform(&mut gpu, &bad_lights);
    assert_eq!(
        count, 0.0,
        "non-finite point light positions must be dropped"
    );
    assert!(
        (wrapped_time - 12.5).abs() < 1e-4,
        "large animation time should wrap cleanly: {wrapped_time}"
    );

    let neg_time = Scene::new(eye, light, [0.2; 3], [0.2; 3]).with_time(-1.0);
    let (_, _, t, _) = sample_scene_uniform(&mut gpu, &neg_time);
    assert!(
        (0.0..4096.0).contains(&t),
        "negative time should wrap into [0, 4096): {t}"
    );
}

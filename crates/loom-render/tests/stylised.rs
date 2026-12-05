mod stage;

use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::recipe::{Recipe, depth, entry, group, layout, pipeline, texture};
use loom_render::{
    Ao, Attach, Device, Eye, Hemisphere, Instance, Light, Lit, Mat4, Material, Module, Prepass,
    Rim, Scene, Shadow, Sky, Stylised, Target, TextureId, Tone, Triplanar, Vec3, wgpu,
};
use wgpu::{BindingResource, BindingType, CompareFunction, Face, ShaderStages};
use wgpu::{TextureFormat, TextureSampleType, TextureViewDimension};

const SIZE: (u32, u32) = (640, 360);
const CENTRE: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const FROM: Vec3 = Vec3::new(0.0, 1.0, 6.0);

struct TodaysLit {
    hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    light_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
}

impl TodaysLit {
    fn new(device: &mut Device, depth_target: Target, map: Target, occlusion: Target) -> Self {
        let hdr = device.target(loom_render::TargetSpec {
            label: "hdr",
            format: TextureFormat::Rgba16Float,
            extent: loom_render::Extent::Screen,
        });
        let gpu = device.wgpu();
        let light_layout = layout(
            gpu,
            "light",
            &[
                texture(0, TextureSampleType::Depth, TextureViewDimension::D2Array),
                entry(
                    1,
                    ShaderStages::FRAGMENT,
                    BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                ),
                texture(
                    2,
                    TextureSampleType::Float { filterable: false },
                    TextureViewDimension::D2,
                ),
            ],
        );
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let pipeline = pipeline(
            gpu,
            Recipe {
                label: "today's lit",
                shader: wgpu::include_wgsl!("today/lit.wgsl"),
                layouts: &[
                    device.scene_layout(),
                    device.material_layout(),
                    &light_layout,
                ],
                mesh: true,
                cull: Some(Face::Back),
                target: Some(device.format(hdr)),
                depth: Some(depth(false, CompareFunction::LessEqual)),
                blend: None,
            },
        );
        Self {
            hdr,
            depth: depth_target,
            map,
            occlusion,
            light_layout,
            sampler,
            pipeline,
        }
    }
}

impl Module for TodaysLit {
    fn record(&mut self, frame: &mut loom_render::Frame<'_>) {
        let light = group(
            frame.wgpu(),
            &self.light_layout,
            &[
                BindingResource::TextureView(frame.view(self.map)),
                BindingResource::Sampler(&self.sampler),
                BindingResource::TextureView(frame.view(self.occlusion)),
            ],
        );
        let mut pass = frame.pass(
            "lit",
            Some(Attach::clear(self.hdr)),
            Some(Attach::keep(self.depth)),
        );
        pass.bind_scene(0);
        pass.set_bind_group(2, &light, &[]);
        pass.set_pipeline(&self.pipeline);
        pass.draw_scene(Some(1));
    }
}

fn shoot(device: &mut Device, scene: &Scene, today: bool) -> Vec<u8> {
    let mut shadow = Shadow::new(device);
    let mut prepass = Prepass::new(device);
    let mut ao = Ao::new(device, prepass.depth, prepass.normal);
    let (mut lit, hdr): (Box<dyn Module>, Target) = if today {
        let lit = TodaysLit::new(device, prepass.depth, shadow.map, ao.occlusion);
        let hdr = lit.hdr;
        (Box::new(lit), hdr)
    } else {
        let lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion);
        let hdr = lit.hdr;
        (Box::new(lit), hdr)
    };
    let mut sky = Sky::new(device, hdr, prepass.depth);
    let output = device.output();
    let mut tone = Tone::new(device, hdr, output, None, None);
    let mut frame = device.frame(scene).unwrap().unwrap();
    shadow.record(&mut frame);
    prepass.record(&mut frame);
    ao.record(&mut frame);
    lit.record(&mut frame);
    sky.record(&mut frame);
    tone.record(&mut frame);
    frame.submit().unwrap();
    device.pixels().unwrap()
}

fn view() -> Eye {
    stage::eye(FROM, CENTRE, SIZE)
}

fn scene(device: &mut Device, fibre: TextureId, stylised: Stylised) -> Scene {
    let (vertices, indices) = stage::ball(1.0);
    let ball = device.mesh(&vertices, &indices);
    let (vertices, indices) = stage::plane();
    let ground = device.mesh(&vertices, &indices);
    let felt = device.material(&Material {
        colour: [0.6, 0.4, 0.3],
        sheen: [0.3; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised,
    });
    let floor = device.material(&Material {
        colour: [0.4, 0.4, 0.35],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.5,
        fibre,
        stylised: Stylised::default(),
    });
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(view(), light, [0.4, 0.6, 0.9], [0.3; 3]);
    scene.draw(
        ball,
        felt,
        &[Instance::new(Mat4::from_translation(CENTRE), [1.0; 4])],
    );
    scene.draw(ground, floor, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
    scene
}

fn flat(device: &mut Device) -> TextureId {
    device.texture(&[128, 128, 255, 255], (1, 1))
}

fn with(stylised: Stylised) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut device = stage::device(SIZE)?;
    let fibre = flat(&mut device);
    let plain = scene(&mut device, fibre, Stylised::default());
    let before = shoot(&mut device, &plain, false);
    let styled = scene(&mut device, fibre, stylised);
    Some((before, shoot(&mut device, &styled, false)))
}

fn on_ball(normal: Vec3) -> Vec3 {
    CENTRE + normal.normalize()
}

fn at(image: &[u8], normal: Vec3) -> u32 {
    stage::sum(stage::pixel(image, SIZE, &view(), on_ball(normal)))
}

const SHADE: Vec3 = Vec3::new(0.7, -0.1, 0.7);
const SUNNY: Vec3 = Vec3::new(-0.6, 0.3, 0.75);
const FACING: Vec3 = Vec3::new(0.0, 0.0, 1.0);
const LOW: Vec3 = Vec3::new(0.3, -0.6, 0.75);

#[test]
fn every_term_off_draws_todays_picture() {
    let Some(mut device) = stage::device(SIZE) else {
        return;
    };
    let map = fibre_map(Seed(21), 64);
    let fibre = device.texture(&map.rgba, map.size);
    let scene = scene(&mut device, fibre, Stylised::default());
    let today = shoot(&mut device, &scene, true);
    let now = shoot(&mut device, &scene, false);
    assert_eq!(today.len(), now.len());
    let differ = today.iter().zip(&now).filter(|(a, b)| a != b).count();
    assert!(
        differ * 2000 < today.len(),
        "{differ} of {} bytes differ from today's lit pass",
        today.len()
    );
}

#[test]
fn wrap_alone_lights_the_shade_side() {
    let Some((off, on)) = with(Stylised {
        wrap: Some(0.5),
        ..Stylised::default()
    }) else {
        return;
    };
    assert!(
        at(&on, SHADE) > at(&off, SHADE) + 20,
        "{} {}",
        at(&on, SHADE),
        at(&off, SHADE)
    );
}

#[test]
fn the_hemisphere_alone_darkens_what_looks_down_and_not_what_looks_up() {
    let Some((off, on)) = with(Stylised {
        hemisphere: Some(Hemisphere {
            warm: [1.0; 3],
            cool: [0.0; 3],
        }),
        ..Stylised::default()
    }) else {
        return;
    };
    assert!(
        at(&on, LOW) + 10 < at(&off, LOW),
        "{} {}",
        at(&on, LOW),
        at(&off, LOW)
    );
    let up = Vec3::new(0.0, 1.0, 0.2);
    assert!(
        at(&on, up).abs_diff(at(&off, up)) <= 6,
        "{} {}",
        at(&on, up),
        at(&off, up)
    );
}

#[test]
fn the_rim_alone_brightens_the_edge_and_not_the_middle() {
    let Some((off, on)) = with(Stylised {
        rim: Some(Rim {
            colour: [1.0; 3],
            strength: 1.0,
        }),
        ..Stylised::default()
    }) else {
        return;
    };
    let edge = Vec3::new(0.9, 0.0, 0.44);
    assert!(
        at(&on, edge) > at(&off, edge) + 20,
        "{} {}",
        at(&on, edge),
        at(&off, edge)
    );
    assert!(at(&on, FACING).abs_diff(at(&off, FACING)) <= 3);
}

#[test]
fn triplanar_alone_shades_with_the_fuzzed_fibre() {
    let Some((off, on)) = with(Stylised {
        triplanar: Some(Triplanar { tiles: 9.0 }),
        ..Stylised::default()
    }) else {
        return;
    };
    for normal in [SUNNY, SHADE] {
        let (before, after) = (at(&off, normal), at(&on, normal));
        assert!(
            after > before && after < before * 11 / 10,
            "{after} {before}"
        );
    }
}

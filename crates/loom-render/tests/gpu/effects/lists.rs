use super::{towards_the_sky, unlit};
use crate::modules::SIZE;
use crate::stage;
use loom_render::recipe::{EFFECTS, Recipe, pipeline, wgsl};
use loom_render::{
    Ao, Attach, Cutaway, Device, Frame, Instance, Light, Lit, Mat4, Material, Module, Prepass,
    Scene, Shadow, Stylised, Target, Tone, Vec2, Vec3, Visibility, wgpu,
};

const VEIL: &str = "
struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var sight: texture_2d<f32>;
@group(1) @binding(2) var sight_sampler: sampler;
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs_main() -> @location(0) vec4<f32> {
    let white = veiled(vec3<f32>(1.0), vec3<f32>(0.0));
    return vec4<f32>(white.r, effects.right.x, effects.up.y, 1.0);
}";

struct Veil {
    output: Target,
    pipeline: wgpu::RenderPipeline,
}

impl Veil {
    fn new(device: &Device) -> Self {
        let output = device.output();
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "veil",
                shader: wgsl("veil", &[EFFECTS, VEIL]),
                layouts: &[device.scene_layout(), device.effects_layout()],
                mesh: false,
                cull: None,
                target: Some(device.format(output)),
                blend: None,
                depth: None,
            },
        );
        Self { output, pipeline }
    }
}

impl Module for Veil {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass("veil", Some(Attach::clear(self.output)), None);
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.bind_effects(1);
        pass.fullscreen();
    }
}

#[test]
fn a_callers_module_reads_this_frames_effects_and_never_the_last_ones() {
    let Some(mut device) = stage::device(SIZE) else {
        return;
    };
    let mut veil = Veil::new(&device);
    let bare = unlit(0.0, &[]);
    let mut masked = unlit(0.0, &[]);
    let unseen = vec![Visibility::UNSEEN];
    masked.visibility(Visibility::new(unseen, (1, 1), Vec2::ZERO, Vec2::ONE).unwrap());
    for (what, scene, want) in [
        ("no effect yet", &bare, [255, 255, 255]),
        ("an unseen mask", &masked, [0, 255, 255]),
        ("the mask is gone", &bare, [255, 255, 255]),
    ] {
        assert_eq!(centre(&mut device, scene, &mut [&mut veil]), want, "{what}");
    }
}

fn centre(device: &mut Device, scene: &Scene, list: &mut [&mut dyn Module]) -> [u8; 3] {
    let mut frame = device.frame(scene).unwrap().unwrap();
    for module in list {
        module.record(&mut frame);
    }
    frame.submit().unwrap();
    let image = device.pixels().unwrap();
    stage::pixel(&image, SIZE, &towards_the_sky(), Vec3::ZERO)
}

fn lit_by(device: &mut Device, scene: &Scene, cuts: bool) -> [u8; 3] {
    let mut shadow = Shadow::new(device);
    let mut prepass = Prepass::new(device);
    if cuts {
        prepass = prepass.with_effects();
    }
    let mut ao = Ao::new(device, prepass.depth, prepass.normal);
    let mut lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion);
    let output = device.output();
    let mut tone = Tone::new(device, lit.hdr, output, None, None);
    let mut modules: [&mut dyn Module; 5] =
        [&mut shadow, &mut prepass, &mut ao, &mut lit, &mut tone];
    centre(device, scene, &mut modules)
}

#[test]
fn a_lit_pass_without_effects_never_shows_a_far_surface_through_a_near_one() {
    let Some(mut device) = stage::device(SIZE) else {
        return;
    };
    let (vertices, indices) = stage::ball(1.0);
    let ball = device.mesh(&vertices, &indices);
    let fibre = device.texture(&[128, 128, 255, 255], (1, 1));
    let [red, green] = [[0.9, 0.0, 0.0], [0.0, 0.9, 0.0]].map(|colour| {
        device.material(&Material {
            colour,
            sheen: [0.0; 3],
            roughness: 0.9,
            fuzz: 0.0,
            fibre,
            stylised: Stylised::default(),
        })
    });
    let balls = |cut: Option<f32>| {
        let light = Light {
            towards: Vec3::Z,
            colour: [3.0; 3],
        };
        let mut scene = Scene::new(towards_the_sky(), light, [0.0; 3], [0.2; 3]);
        for (material, z) in [(red, 0.0), (green, -4.0)] {
            let place = Mat4::from_translation(Vec3::Z * z);
            scene.draw(ball, material, &[Instance::new(place, [1.0; 4])]);
        }
        if let Some(z) = cut {
            scene.cutaway(Cutaway {
                points: vec![Vec3::new(0.0, 0.01, z)],
                ..Cutaway::default()
            });
        }
        scene
    };
    let whole = lit_by(&mut device, &balls(None), false);
    assert!(whole[0] > whole[1] + 60, "red is in front: {whole:?}");
    for cut in [None, Some(-2.0), Some(-20.0)] {
        assert_eq!(lit_by(&mut device, &balls(cut), false), whole, "{cut:?}");
    }
    assert_eq!(lit_by(&mut device, &balls(None), true), whole);
    let behind = lit_by(&mut device, &balls(Some(-2.0)), true);
    assert!(behind[1] > behind[0] + 60, "only red is cut: {behind:?}");
    let through = lit_by(&mut device, &balls(Some(-20.0)), true);
    assert_eq!(through, [0; 3], "both are cut");
}

use super::stage;
use crate::clean::{Cleanup, FEW, Reads, Turn};
use loom_render::recipe::Binding::{Depth, Texels, Uniform};
use loom_render::recipe::{EFFECTS, HDR, Recipe, SCREEN, group, layout, pipeline, uniform, wgsl};
use loom_render::wgpu::{BindGroupLayout, Buffer, RenderPipeline};
use loom_render::{Attach, Device, Instance, Mat4, Module, Motion, Prepass, Scene, Vec3};

const SIZE: (u32, u32) = (160, 90);
const OPEN: f32 = 0.25;

const MADE: &str = "
struct Settings { turn: u32, part: u32, more: vec2<u32> }
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var<uniform> settings: Settings;
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = casts_at(vec2<i32>(at.xy), settings.turn, settings.part);
    if pixel.x >= i32(textureDimensions(depth).x) {
        return vec4<f32>(900.0);
    }
    let d = textureLoad(depth, pixel, 0);
    if distance(place_of((vec2<f32>(pixel) + 0.5) / vec2<f32>(textureDimensions(depth)), d), frame.eye.xyz) < 7.0 {
        return vec4<f32>(2.0, 0.0, 0.0, 0.0);
    }
    let n = (u32(pixel.x) * 73856093u) ^ (u32(pixel.y) * 19349663u) ^ (settings.turn * 83492791u);
    let m = ((n >> 13u) ^ n) * 1274126177u;
    return vec4<f32>(0.0, 8.0 * f32((m >> 16u) & 1u), 0.0, 0.0);
}";

const SHOWS: &str = "
@group(0) @binding(0) var cleaned: texture_2d<f32>;
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(cleaned, vec2<i32>(at.xy), 0);
}";

struct Made {
    device: Device,
    prepass: Prepass,
    motion: Motion,
    cleanup: Cleanup,
    binds: [BindGroupLayout; 2],
    settings: Buffer,
    fills: RenderPipeline,
    shows: RenderPipeline,
    turn: Turn,
    dark: bool,
}

impl Made {
    fn new(part: u32) -> Option<Self> {
        let mut device = stage::told(Device::offscreen_linear(SIZE))?;
        let prepass = Prepass::new(&mut device).with_effects();
        let motion = Motion::new(&mut device, prepass.depth);
        let cleanup = Cleanup::new(&mut device, "made cleaned", [HDR, HDR], OPEN);
        let gpu = device.wgpu();
        let binds = [
            layout(gpu, "made", &[Depth, Uniform]),
            layout(gpu, "shows", &[Texels]),
        ];
        let layouts = [&binds[0], device.scene_layout(), device.effects_layout()];
        let parts = [EFFECTS, SCREEN, FEW, MADE];
        let made = Recipe {
            layouts: &layouts,
            ..Recipe::fullscreen("made", wgsl("made", &parts), HDR)
        };
        let shows = Recipe {
            layouts: &[&binds[1]],
            ..Recipe::fullscreen("shows", wgsl("shows", &[SHOWS]), HDR)
        };
        let (made, shows) = (pipeline(gpu, made), pipeline(gpu, shows));
        Some(Self {
            settings: uniform::<[f32; 4]>(gpu, "made"),
            prepass,
            motion,
            cleanup,
            fills: made,
            shows,
            binds,
            device,
            turn: Turn { turn: 0, part },
            dark: false,
        })
    }

    fn draw(&mut self, scene: &Scene) -> Vec<[f32; 3]> {
        self.turn.turn += 1;
        let Turn { turn, part } = self.turn;
        let reads = Reads {
            depth: self.prepass.depth,
            normal: self.prepass.normal,
            moved: self.motion.moved,
        };
        let output = self.device.output();
        let mut frame = self.device.frame(scene).unwrap().unwrap();
        self.prepass.record(&mut frame);
        self.motion.record(&mut frame);
        let settings = crate::shapes::bytes([turn, part, 0, 0]);
        frame.queue().write_buffer(&self.settings, 0, &settings);
        let all = [frame.read(reads.depth), self.settings.as_entire_binding()];
        let bound = group(frame.wgpu(), &self.binds[0], &all);
        let mut pass = frame.pass("made", Some(Attach::clear(self.cleanup.rough)), None);
        if !self.dark {
            pass.set_pipeline(&self.fills);
            pass.set_bind_group(0, &bound, &[]);
            pass.bind_scene(1);
            pass.bind_effects(2);
            pass.fullscreen();
        }
        drop(pass);
        self.cleanup.record(&mut frame, reads, self.turn);
        let bound = group(
            frame.wgpu(),
            &self.binds[1],
            &[frame.read(self.cleanup.clean)],
        );
        let mut pass = frame.pass("shows", Some(Attach::clear(output)), None);
        pass.set_pipeline(&self.shows);
        pass.set_bind_group(0, &bound, &[]);
        pass.fullscreen();
        drop(pass);
        frame.submit().unwrap();
        self.device.linear().unwrap()
    }
}

fn scene(made: &mut Made) -> Scene {
    let eye = stage::eye(Vec3::new(0.0, 2.0, 5.0), Vec3::new(0.0, 1.6, 0.0), SIZE);
    let (ground, block) = (
        stage::ground(&mut made.device, 40.0),
        stage::block(&mut made.device),
    );
    let grey = stage::plain(&mut made.device, [0.5; 3]);
    let mut scene = stage::sunny(eye, Vec3::Y);
    scene.draw(ground, grey, &[stage::at(Vec3::NEG_Y * 2.0)]);
    let pole = |x: f32| {
        let thin = Mat4::from_scale(Vec3::new(0.02, 3.0, 0.02));
        let lean = Mat4::from_rotation_z(0.3);
        Instance::new(
            Mat4::from_translation(Vec3::new(x, 1.6, 0.0)) * lean * thin,
            [1.0; 4],
        )
    };
    let all = [stage::at(Vec3::Y), pole(-1.5), pole(-2.0), pole(1.6)];
    scene.draw(block, grey, &all);
    scene
}

#[test]
fn few_samples_come_to_their_mean_and_no_light_leaks_past_an_edge_or_from_the_sky() {
    for (part, left) in [(1, 0.6), (2, 1.1)] {
        let Some(mut made) = Made::new(part) else {
            return;
        };
        let scene = scene(&mut made);
        let mut first = Vec::new();
        for frame in 0..24 {
            let image = made.draw(&scene);
            if frame == 0 {
                first = image.clone();
            }
            assert!(image.iter().flatten().all(|own| (0.0..=8.1).contains(own)));
            for [red, green, blue] in &image {
                let sky = [red, green, blue].iter().all(|own| **own == OPEN);
                let near = (*red - 2.0).abs() < 0.1 && *green < 0.4;
                let far = *red < 0.1;
                assert!(
                    sky || near || far,
                    "{part}, {frame}: {red} {green} {blue} is of two things"
                );
            }
        }
        let last = made.draw(&scene);
        let spread = |image: &[[f32; 3]]| {
            let far = image.iter().zip(&last);
            let far = far.filter(|(_, last)| last[0] < 0.01 && last[1] != OPEN);
            let far: Vec<f32> = far.map(|(own, _)| own[1]).collect();
            let many = f32::from(u16::try_from(far.len()).unwrap());
            let mean = far.iter().sum::<f32>() / many;
            let apart = far.iter().map(|own| (own - mean).powi(2)).sum::<f32>();
            (many, mean, (apart / many).sqrt())
        };
        let ((many, _, rough), (_, mean, even)) = (spread(&first), spread(&last));
        assert!(
            many > 2000.0 && (mean - 4.0).abs() < 0.2,
            "{many} about {mean}"
        );
        assert!(
            even < left && even * 1.5 < rough,
            "{part}: {rough} then {even}"
        );
    }
}

#[test]
fn a_light_that_goes_out_is_gone_in_that_frame() {
    let Some(mut made) = Made::new(1) else {
        return;
    };
    let scene = scene(&mut made);
    for _ in 0..20 {
        made.draw(&scene);
    }
    made.dark = true;
    let image = made.draw(&scene);
    let lit = image.iter().filter(|own| **own != [OPEN; 3]);
    let most = lit.flatten().copied().fold(0.0, f32::max);
    assert!(most < 0.01, "{most} is left");
}

#[test]
fn a_picture_of_any_size_is_cleaned_and_a_cut_forgets() {
    let Some(mut made) = Made::new(2) else {
        return;
    };
    let scene = scene(&mut made);
    for size in [(1, 1), (3, 200), (200, 2), SIZE] {
        made.device.resize(size);
        for _ in 0..3 {
            let image = made.draw(&scene);
            assert!(image.iter().flatten().all(|own| (0.0..=8.1).contains(own)));
        }
    }
    made.device.cut();
    assert!(
        made.draw(&scene)
            .iter()
            .flatten()
            .all(|own| own.is_finite())
    );
}

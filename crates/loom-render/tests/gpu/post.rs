use crate::stage::{self, assert_alike, felt, once, shot, sum, vertex};
use loom_render::recipe::Binding::{Depth, Filtered, Sampler};
use loom_render::recipe::{FullscreenPass, Recipe, Shared, TENT, wgsl};
use loom_render::{
    Attach, Frame, Gpu, Light, MeshId, Module, Scene, Target, TargetSpec, Tone, Vec3, wgpu,
};

const SIZE: (u32, u32) = (320, 180);

fn gpu(auto: bool) -> Option<Gpu> {
    let mut gpu = stage::gpu(SIZE)?;
    if auto {
        let own = Gpu::recording(SIZE).unwrap().modules.exposure;
        gpu.modules.exposure.min = own.min;
        gpu.modules.exposure.max = own.max;
    }
    Some(gpu)
}

fn square(gpu: &mut Gpu, half: f32, normal: Vec3, along: [Vec3; 2]) -> MeshId {
    let [u, v] = along.map(|axis| axis * half);
    let corner = |at: Vec3| vertex(at, normal, [0.0; 2]);
    gpu.mesh(
        &[corner(-u - v), corner(u - v), corner(u + v), corner(-u + v)],
        &[0, 1, 2, 0, 2, 3],
    )
}

fn scene(from: Vec3, to: Vec3, light: Light, sky: [f32; 3], ambient: f32) -> Scene {
    Scene::new(stage::eye(from, to, SIZE), light, sky, [ambient; 3])
}

fn draw(gpu: &mut Gpu, scene: &Scene, bloom: bool, plain: Option<&mut Tone>) -> Vec<u8> {
    let mut frame = gpu.device.frame(scene).unwrap().unwrap();
    let list = &mut gpu.modules;
    stage::to_the_sky(list, &mut frame);
    if bloom {
        list.bloom.record(&mut frame);
    }
    list.exposure.record(&mut frame);
    if let Some(tone) = plain {
        tone.record(&mut frame);
    } else {
        list.grade.record(&mut frame);
        list.tone.record(&mut frame);
    }
    frame.submit_ahead().unwrap();
    gpu.pixels().unwrap()
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 3] {
    stage::texel(image, SIZE, (x, y))
}

fn lamp(gpu: &mut Gpu, light: f32) -> Scene {
    let towards_eye = Light {
        towards: Vec3::Z,
        colour: [light; 3],
    };
    let mut scene = scene(Vec3::Z * 6.0, Vec3::ZERO, towards_eye, [0.0; 3], 0.1);
    let lamp = square(gpu, 0.25, Vec3::Z, [Vec3::X, Vec3::Y]);
    let white = felt(gpu, [0.9; 3], 0.0, 0.5);
    scene.draw(lamp, white, &once(Vec3::ZERO));
    scene
}

#[test]
fn bloom_raises_the_pixels_around_a_bright_light_only() {
    let Some(mut gpu) = gpu(false) else { return };
    let bright = lamp(&mut gpu, 100.0);
    let (with, without) = (
        draw(&mut gpu, &bright, true, None),
        draw(&mut gpu, &bright, false, None),
    );
    for (x, y) in [(160, 106), (175, 90), (160, 74)] {
        let (glow, dark) = (sum(pixel(&with, x, y)), sum(pixel(&without, x, y)));
        assert!(
            glow > dark + 30,
            "({x}, {y}): {glow} with bloom, {dark} without"
        );
    }
    let dim = lamp(&mut gpu, 1.0);
    let (with, without) = (
        draw(&mut gpu, &dim, true, None),
        draw(&mut gpu, &dim, false, None),
    );
    assert_alike(&with, &without, "a light under the threshold blooms");
}

const AGAINST_NINE: &str = "
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let uv = o.uv * 0.3 + 0.35;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let away = vec2<i32>(i % 3, i / 3) - 1;
        let share = f32((2 - abs(away.x)) * (2 - abs(away.y))) / 16.0;
        let at = uv + vec2<f32>(away) / vec2<f32>(textureDimensions(source));
        sum += textureSampleLevel(source, linear, at, 0.0).rgb * share;
    }
    let apart = abs(tented(source, linear, uv) - sum);
    let wrong = any(apart > 0.02 * sum + 0.002);
    return vec4<f32>(select(0.0, 1.0, wrong), sum.g, 0.0, 1.0);
}";

fn counted(gpu: &mut Gpu, passes: impl FnOnce(&mut Frame<'_>, [Target; 2])) -> [usize; 2] {
    let scene = lamp(gpu, 1.0);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    let list = &mut gpu.modules;
    list.shadow.record(&mut frame);
    list.prepass.record(&mut frame);
    list.ao.record(&mut frame);
    list.lit.record(&mut frame);
    list.sky.record(&mut frame);
    passes(&mut frame, [list.lit.hdr, list.prepass.depth]);
    frame.submit().unwrap();
    let image = gpu.pixels().unwrap();
    let count = |is: fn(&[u8]) -> bool| image.chunks(4).filter(|texel| is(texel)).count();
    let slopes = |texel: &[u8]| (20..235).contains(&texel[1]);
    [count(slopes), count(|texel| texel[0] > 0)]
}

#[test]
fn the_tent_of_four_reads_weighs_as_nine_do() {
    let Some(mut gpu) = gpu(false) else { return };
    let output = gpu.device.output();
    let shader = wgsl("tent", &[TENT, AGAINST_NINE]);
    let recipe = Recipe::fullscreen("tent", shader, gpu.device.format(output));
    let reads = [Filtered, Sampler];
    let mut tent = FullscreenPass::new(&gpu.device, &reads, Shared::Nothing, recipe);
    let [slopes, unlike] = counted(&mut gpu, |frame, [hdr, _]| {
        tent.record(frame, Attach::clear(output), &[hdr]);
    });
    assert!(slopes > 100, "{slopes} pixels between dark and light");
    assert_eq!(unlike, 0, "pixels unlike the nine");
}

const PATCHY: &str = "
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let part = fract(sin(dot(floor(at.xy), vec2<f32>(12.9898, 78.233))) * 43758.5453);
    return vec4<f32>(part, 5.8 + 0.4 * fract(part * 7.0), 0.0, 1.0);
}";

const AGAINST_SIXTEEN: &str = "
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let own = far_on(ray_of(at.xy / vec2<f32>(textureDimensions(depth))), textureLoad(depth, vec2<i32>(at.xy), 0));
    let middle = at.xy * 0.5;
    var sum = vec2<f32>(0.0);
    for (var i = 0; i < 16; i++) {
        let near = vec2<i32>(floor(middle - 1.5)) + vec2<i32>(i % 4, i / 4);
        let away = max(2.0 - abs(vec2<f32>(near) + 0.5 - middle), vec2<f32>(0.0));
        let texel = textureLoad(rough, within(near, textureDimensions(rough)), 0).rg;
        let share = min(away.x, 1.0) * min(away.y, 1.0) * (alike(own, texel.g) + 1e-3);
        sum += vec2<f32>(texel.r, 1.0) * share;
    }
    let apart = abs(blurred(at).r - sum.x / sum.y);
    return vec4<f32>(select(0.0, 1.0, apart > 0.004), sum.x / sum.y, 0.0, 1.0);
}";

#[test]
fn the_occlusion_is_blurred_as_by_sixteen_reads() {
    let Some(mut gpu) = gpu(false) else { return };
    let device = &mut gpu.device;
    let output = device.output();
    let format = wgpu::TextureFormat::Rg16Float;
    let rough = device.target(TargetSpec::halved("patchy", format, 1));
    let recipe = Recipe::screen("patchy", PATCHY, format);
    let mut patchy = FullscreenPass::new(device, &[], Shared::Effects, recipe);
    let blur = include_str!("../../src/shaders/ao_blur.wgsl");
    let blur = blur.replace(
        "@fragment\nfn fs_main(@builtin(position) at",
        "fn blurred(at",
    );
    let blur = blur.replace("-> @location(0) vec4", "-> vec4") + AGAINST_SIXTEEN;
    let recipe = Recipe::screen("sixteen", &blur, device.format(output));
    let reads = [Filtered, Depth, Sampler];
    let mut sixteen = FullscreenPass::new(device, &reads, Shared::Effects, recipe);
    let [slopes, unlike] = counted(&mut gpu, |frame, [_, depth]| {
        patchy.record(frame, Attach::clear(rough), &[]);
        sixteen.record(frame, Attach::clear(output), &[rough, depth]);
    });
    assert!(slopes > 100, "{slopes} pixels between dark and light");
    assert_eq!(unlike, 0, "pixels unlike the sixteen");
}

fn ground(gpu: &mut Gpu, ambient: f32) -> Scene {
    let dark = Light {
        towards: Vec3::Y,
        colour: [0.0; 3],
    };
    let mut scene = scene(
        Vec3::new(0.0, 3.0, 0.01),
        Vec3::ZERO,
        dark,
        [0.0; 3],
        ambient,
    );
    let floor = square(gpu, 10.0, Vec3::Y, [Vec3::Z, Vec3::X]);
    let grey = felt(gpu, [0.4; 3], 0.0, 0.5);
    scene.draw(floor, grey, &once(Vec3::ZERO));
    scene
}

fn mean(image: &[u8]) -> f32 {
    let total: u32 = image
        .chunks(4)
        .map(|texel| sum([texel[0], texel[1], texel[2]]))
        .sum();
    let count = u32::try_from(image.len() / 4 * 3).unwrap();
    f32::from(u16::try_from(total / count).unwrap())
}

fn first_frame(ambient: f32, auto: bool) -> Option<f32> {
    let mut gpu = gpu(auto)?;
    let scene = ground(&mut gpu, ambient);
    Some(mean(&shot(&mut gpu, &scene)))
}

#[test]
fn exposure_brings_a_dark_and_a_bright_scene_to_a_similar_mean() {
    let (Some(dark), Some(bright)) = (first_frame(0.05, false), first_frame(4.0, false)) else {
        return;
    };
    assert!(bright > dark + 100.0, "fixed: dark {dark}, bright {bright}");
    let (Some(dark), Some(bright)) = (first_frame(0.05, true), first_frame(4.0, true)) else {
        return;
    };
    assert!(
        (bright - dark).abs() <= 6.0,
        "auto: dark {dark}, bright {bright}"
    );
}

#[test]
fn exposure_adapts_over_frames_after_the_scene_darkens() {
    let Some(settled) = first_frame(0.05, true) else {
        return;
    };
    let Some(mut gpu) = gpu(true) else { return };
    let bright = ground(&mut gpu, 4.0);
    let dark = ground(&mut gpu, 0.05);
    gpu.render_ahead(&bright).unwrap();
    let first = mean(&shot(&mut gpu, &dark));
    assert!(
        first + 40.0 < settled,
        "first dark frame {first}, settled {settled}"
    );
    for _ in 0..150 {
        gpu.render_ahead(&dark).unwrap();
    }
    let last = mean(&gpu.pixels().unwrap());
    assert!(
        (last - settled).abs() <= 2.0,
        "after 150 frames {last}, settled {settled}"
    );
}

fn landscape(gpu: &mut Gpu) -> Scene {
    let sun = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = scene(Vec3::new(0.0, 1.0, 6.0), Vec3::Y, sun, [0.4, 0.6, 0.9], 0.1);
    let floor = square(gpu, 10.0, Vec3::Y, [Vec3::Z, Vec3::X]);
    let warm = felt(gpu, [0.6, 0.3, 0.1], 0.0, 0.5);
    scene.draw(floor, warm, &once(Vec3::ZERO));
    scene
}

#[test]
fn an_identity_lut_leaves_the_frame_and_a_swap_lut_swaps_its_channels() {
    let Some(mut gpu) = gpu(true) else { return };
    let scene = landscape(&mut gpu);
    let (hdr, output, ev) = (
        gpu.modules.lit.hdr,
        gpu.device.output(),
        gpu.modules.exposure.ev,
    );
    let mut plain = Tone::new(&mut gpu.device, hdr, output, Some(ev), None);
    let ungraded = draw(&mut gpu, &scene, false, Some(&mut plain));
    let identity = draw(&mut gpu, &scene, false, None);
    let most = ungraded
        .iter()
        .zip(&identity)
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(most <= Some(1), "the identity LUT moved a byte by {most:?}");
    gpu.modules.grade.mood(|[r, g, b]| [b, g, r]);
    let swapped = draw(&mut gpu, &scene, false, None);
    for (x, y) in [(10, 10), (300, 20), (160, 170), (40, 160)] {
        let ([r, g, b], got) = (pixel(&ungraded, x, y), pixel(&swapped, x, y));
        assert!(
            r.abs_diff(b) > 20,
            "({x}, {y}) {:?} is too grey to tell",
            [r, g, b]
        );
        for (want, got) in [b, g, r].iter().zip(got) {
            assert!(
                want.abs_diff(got) <= 2,
                "({x}, {y}): {got:?} for {:?}",
                [r, g, b]
            );
        }
    }
    gpu.modules.grade.strength = 0.0;
    let weak = draw(&mut gpu, &scene, false, None);
    assert_eq!(weak, identity, "a mood of no strength changes nothing");
}

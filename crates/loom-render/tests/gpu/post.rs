use crate::stage::{self, assert_alike, felt, once, shot, sum, vertex};
use loom_render::{Gpu, Light, MeshId, Module, Scene, Tone, Vec3};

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

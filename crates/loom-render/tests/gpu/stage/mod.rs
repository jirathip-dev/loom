pub mod plush;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{
    Cutaway, DefaultModules, Device, Eye, Frame, Gpu, GpuError, Instance, Light, Look, Mat4,
    Material, MaterialId, MeshId, Module as _, PbrSurface, PointLight, Scene, SmoothEdges,
    Stylised, Translucent, Vec2, Vec3, Vertex, Visibility,
};
use std::f32::consts::PI;

pub const SIZE: (u32, u32) = (320, 180);
pub const WIDE: usize = 320;

pub fn required(what: &str, e: &GpuError) {
    assert_ne!(
        std::env::var("LOOM_GPU").as_deref(),
        Ok("required"),
        "LOOM_GPU=required, but: {e}"
    );
    eprintln!("{what} skipped: {e}; set LOOM_GPU=required to fail instead");
}

pub fn gpu(size: (u32, u32)) -> Option<Gpu> {
    let mut gpu = Gpu::offscreen(size)
        .inspect_err(|e| required("GPU test", e))
        .ok()?;
    fix_exposure(&mut gpu, 1.0);
    Some(gpu)
}

pub fn fix_exposure(gpu: &mut Gpu, gain: f32) {
    let exposure = &mut gpu.modules.exposure;
    (exposure.min, exposure.max) = (gain, gain);
}

pub fn device(size: (u32, u32)) -> Option<Device> {
    Device::offscreen(size)
        .inspect_err(|e| required("GPU test", e))
        .ok()
}

pub fn vertex(at: Vec3, normal: Vec3, uv: [f32; 2]) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv,
        colour: [255; 4],
    }
}

pub fn ball(radius: f32) -> (Vec<Vertex>, Vec<u32>) {
    let (stacks, slices) = (48u16, 96u16);
    let mut vertices = Vec::new();
    for i in 0..=stacks {
        for j in 0..=slices {
            let (u, v) = (
                f32::from(j) / f32::from(slices),
                f32::from(i) / f32::from(stacks),
            );
            let (theta, phi) = (v * PI, u * 2.0 * PI);
            let n = Vec3::new(
                theta.sin() * phi.cos(),
                theta.cos(),
                theta.sin() * phi.sin(),
            );
            vertices.push(vertex(n * radius, n, [u * 4.0, v * 2.0]));
        }
    }
    let row = u32::from(slices) + 1;
    let mut indices = Vec::new();
    for i in 0..u32::from(stacks) {
        for j in 0..u32::from(slices) {
            let a = i * row + j;
            let (b, d) = (a + row, a + 1);
            indices.extend([a, d, b + 1, a, b + 1, b]);
        }
    }
    (vertices, indices)
}

pub fn plane() -> (Vec<Vertex>, Vec<u32>) {
    let corners = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)];
    let vertices = corners
        .iter()
        .map(|&(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y, [x, z]))
        .collect();
    (vertices, vec![0, 3, 2, 0, 2, 1])
}

pub fn eye(from: Vec3, to: Vec3, size: (u32, u32)) -> Eye {
    Eye {
        view: look_at_mat4(from, to, Vec3::Y),
        proj: directx::perspective(PI / 4.0, float(size.0) / float(size.1), 0.1, 100.0),
    }
}

pub fn light(towards: Vec3, colour: [f32; 3]) -> Light {
    Light { towards, colour }
}

pub fn lamp(position: Vec3, colour: [f32; 3], radius: f32) -> PointLight {
    PointLight {
        position,
        colour,
        radius,
    }
}

pub fn place(size: (u32, u32), eye: &Eye, world: Vec3) -> (usize, usize) {
    let clip = eye.proj * eye.view * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let x = index(f32::midpoint(ndc.x, 1.0) * float(size.0), size.0);
    (x, index(f32::midpoint(1.0, -ndc.y) * float(size.1), size.1))
}

pub fn texel(image: &[u8], size: (u32, u32), (x, y): (usize, usize)) -> [u8; 3] {
    let at = (y * usize::try_from(size.0).unwrap() + x) * 4;
    [image[at], image[at + 1], image[at + 2]]
}

/// The pixel in column `x` and row `y` of an image of `SIZE`.
pub fn at(image: &[u8], x: usize, y: usize) -> [u8; 3] {
    texel(image, SIZE, (x, y))
}

pub fn pixel(image: &[u8], size: (u32, u32), eye: &Eye, world: Vec3) -> [u8; 3] {
    texel(image, size, place(size, eye, world))
}

fn float(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap())
}

fn index(at: f32, size: u32) -> usize {
    (1..size).take_while(|i| float(*i) <= at).count()
}

pub fn sum(rgb: [u8; 3]) -> u32 {
    rgb.iter().map(|c| u32::from(*c)).sum()
}

/// Linear light, 0 to 1, as an sRGB image holds it, 0 to 255.
pub fn encoded(light: f32) -> f32 {
    let share = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    };
    share * 255.0
}

pub fn felt(device: &mut Device, colour: [f32; 3], sheen: f32, fuzz: f32) -> MaterialId {
    let fibre = device.texture(&[128, 128, 255, 255], (1, 1));
    device.material(&Material {
        colour,
        sheen: [sheen; 3],
        roughness: 0.9,
        fuzz,
        fibre,
        stylised: Stylised::default(),
    })
}

/// A plain surface with no pattern, that glows by itself.
pub fn surface(
    device: &mut Device,
    colour: [f32; 3],
    glow: [f32; 3],
    finish: [f32; 2],
) -> MaterialId {
    let texture = device.texture(&[128, 128, 255, 255], (1, 1));
    let [roughness, metallic] = finish;
    device.surface(&PbrSurface {
        colour,
        roughness,
        metallic,
        emissive: glow,
        texture,
        world_tiles: 0.0,
        bump: 0.0,
        hemisphere: None,
    })
}

pub fn glass(device: &mut Device, colour: [f32; 4], glow: [f32; 3], edge: f32) -> MaterialId {
    device.translucent(&Translucent { colour, glow, edge })
}

pub fn smooth() -> Look {
    look(|look| look.edges = Some(SmoothEdges::default()))
}

pub fn meshes(device: &mut Device) -> [MeshId; 2] {
    [plane(), ball(1.0)].map(|(vertices, indices)| device.mesh(&vertices, &indices))
}

pub fn once(at: Vec3) -> [Instance; 1] {
    [Instance::new(Mat4::from_translation(at), [1.0; 4])]
}

pub fn swaying(place: Mat4, wobble: f32, sway: f32) -> Instance {
    Instance {
        wobble,
        sway,
        ..Instance::new(place, [1.0; 4])
    }
}

/// One instance scaled, then turned by `turn` from facing up towards +z.
pub fn pane(at: Vec3, turn: f32, size: Vec3) -> Instance {
    let place = Mat4::from_translation(at) * Mat4::from_rotation_x(turn);
    Instance::new(place * Mat4::from_scale(size), [1.0; 4])
}

pub fn look(set: impl FnOnce(&mut Look)) -> Look {
    let mut look = Look::default();
    set(&mut look);
    look
}

pub fn cut(at: Vec3) -> Cutaway {
    Cutaway {
        points: vec![at],
        ..Cutaway::default()
    }
}

/// A square mask, `across` metres wide from its corner at `from` on both axes.
pub fn mask(texels: Vec<u8>, size: (u32, u32), from: f32, across: f32) -> Visibility {
    Visibility::new(texels, size, Vec2::splat(from), Vec2::splat(across)).unwrap()
}

/// The last of `frames` frames of one scene.
pub fn after(gpu: &mut Gpu, scene: &Scene, frames: u32) -> Vec<u8> {
    for _ in 0..frames {
        gpu.render_ahead(scene).unwrap();
    }
    gpu.pixels().unwrap()
}

pub fn shot(gpu: &mut Gpu, scene: &Scene) -> Vec<u8> {
    after(gpu, scene, 1)
}

pub fn to_the_sky(list: &mut DefaultModules, frame: &mut Frame<'_>) {
    list.shadow.record(frame);
    list.prepass.record(frame);
    list.ao.record(frame);
    list.lit.record(frame);
    list.sky.record(frame);
}

/// Holds when `bright` is more than `by` above `dark`; a failure prints both.
#[track_caller]
pub fn assert_brighter(bright: u32, dark: u32, by: u32, what: &str) {
    assert!(bright > dark + by, "{what}: {bright} against {dark}");
}

const ROUNDED_BYTES: usize = 64;

/// How many bytes differ, and by how much at most.
pub fn apart(a: &[u8], b: &[u8]) -> (usize, u8) {
    let differ = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    differ
        .filter(|by| *by > 0)
        .fold((0, 0), |(count, most), by| (count + 1, most.max(by)))
}

/// How many pixels are not the same.
pub fn unlike(a: &[u8], b: &[u8]) -> usize {
    let pairs = a.chunks(4).zip(b.chunks(4));
    pairs.filter(|(a, b)| a != b).count()
}

/// Every byte's difference, added up.
pub fn total_apart(a: &[u8], b: &[u8]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum()
}

/// A busy GPU may round the same frame's light one level apart on a few bytes, so two renders are compared with this and never with `==`.
pub fn alike(a: &[u8], b: &[u8]) -> bool {
    let (count, most) = apart(a, b);
    a.len() == b.len() && count <= ROUNDED_BYTES && most <= 1
}

pub fn assert_alike(a: &[u8], b: &[u8], what: &str) {
    let (count, most) = apart(a, b);
    let sizes = (a.len(), b.len());
    assert!(
        alike(a, b),
        "{what}: {count} bytes differ, by up to {most}, sizes {sizes:?}"
    );
}

#[test]
fn only_a_few_bytes_one_level_apart_are_alike() {
    let image = vec![100; 4096];
    let changed = |bytes: usize, to: u8| {
        let mut other = image.clone();
        other[..bytes].fill(to);
        alike(&image, &other)
    };
    assert!(changed(0, 0) && changed(ROUNDED_BYTES, 101) && changed(ROUNDED_BYTES, 99));
    assert!(!changed(ROUNDED_BYTES + 1, 101), "too many bytes");
    assert!(!changed(1, 102), "too far apart");
    assert!(!alike(&image, &image[1..]), "another size");
}

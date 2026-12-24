#![allow(dead_code, reason = "each test file uses its own share of the stage")]

pub mod plush;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{Device, Eye, Gpu, GpuError, Vec3, Vertex};
use std::f32::consts::PI;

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
    gpu.modules.exposure.min = 1.0;
    gpu.modules.exposure.max = 1.0;
    Some(gpu)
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

pub fn pixel(image: &[u8], size: (u32, u32), eye: &Eye, world: Vec3) -> [u8; 3] {
    let clip = eye.proj * eye.view * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let x = index(f32::midpoint(ndc.x, 1.0) * float(size.0), size.0);
    let y = index(f32::midpoint(1.0, -ndc.y) * float(size.1), size.1);
    let at = (y * usize::try_from(size.0).unwrap() + x) * 4;
    [image[at], image[at + 1], image[at + 2]]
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

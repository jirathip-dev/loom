#![allow(dead_code, reason = "each test file uses its own share of the shape")]

use glam::Vec3;
use loom_procgen::Bake;

pub const BAKE: Bake = Bake {
    low: Vec3::new(-0.7, 0.15, -0.45),
    high: Vec3::new(0.7, 1.6, 0.45),
    cell: 0.05,
    crevice: 0.06,
};

pub const WGSL: &str = "
fn ball(p: vec3<f32>, at: vec3<f32>, r: f32) -> f32 {
    return length(p - at) - r;
}

fn rod(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
    return length(p - a - ab * t) - r;
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

fn sdf(p: vec3<f32>) -> f32 {
    let body = ball(p, vec3<f32>(0.0, 0.6, 0.0), 0.405);
    let head = ball(p, vec3<f32>(0.0, 1.24, 0.0), 0.32);
    let arms = rod(p, vec3<f32>(-0.54, 0.74, 0.0), vec3<f32>(0.54, 0.74, 0.0), 0.095);
    return smin(smin(body, head, 0.11), arms, 0.08);
}
";

fn ball(at: Vec3, centre: Vec3, radius: f32) -> f32 {
    (at - centre).length() - radius
}

fn rod(at: Vec3, from: Vec3, to: Vec3, radius: f32) -> f32 {
    let along = to - from;
    let share = ((at - from).dot(along) / along.dot(along)).clamp(0.0, 1.0);
    (at - from - along * share).length() - radius
}

fn smin(near: f32, far: f32, blend: f32) -> f32 {
    let mix = (0.5 + 0.5 * (far - near) / blend).clamp(0.0, 1.0);
    far + (near - far) * mix - blend * mix * (1.0 - mix)
}

/// Two balls and a rod joined with smooth min: the one generic test shape.
pub fn shape(at: Vec3) -> f32 {
    let body = ball(at, Vec3::new(0.0, 0.6, 0.0), 0.405);
    let head = ball(at, Vec3::new(0.0, 1.24, 0.0), 0.32);
    let arms = rod(
        at,
        Vec3::new(-0.54, 0.74, 0.0),
        Vec3::new(0.54, 0.74, 0.0),
        0.095,
    );
    smin(smin(body, head, 0.11), arms, 0.08)
}

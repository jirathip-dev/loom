#![allow(dead_code, reason = "each test file uses its own share of the shape")]

use glam::Vec3;
use loom_procgen::{Bake, sdf_capsule, sdf_smooth_min, sdf_sphere};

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

/// Two balls and a rod joined with smooth min: the one generic test shape.
pub fn shape(at: Vec3) -> f32 {
    let body = sdf_sphere(at, Vec3::new(0.0, 0.6, 0.0), 0.405);
    let head = sdf_sphere(at, Vec3::new(0.0, 1.24, 0.0), 0.32);
    let arms = sdf_capsule(
        at,
        Vec3::new(-0.54, 0.74, 0.0),
        Vec3::new(0.54, 0.74, 0.0),
        0.095,
    );
    sdf_smooth_min(sdf_smooth_min(body, head, 0.11), arms, 0.08)
}

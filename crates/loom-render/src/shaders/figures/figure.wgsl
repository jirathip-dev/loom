struct Figure {
    place: mat4x4<f32>,
    tint: vec4<f32>,
    life: vec4<f32>,
    shape: vec4<f32>,
    level: vec4<f32>,
    counts: vec4<u32>,
    size: f32,
    skinned: u32,
    worn: vec2<u32>,
    tuft: vec4<f32>,
    kinds: vec4<f32>,
    pale: vec4<f32>,
    tip: vec4<f32>,
    push: vec4<f32>,
    waves: array<vec4<f32>, 3>,
    flags: vec4<u32>,
}

const CORNER: u32 = 9u;

@group(0) @binding(0) var<uniform> figure: Figure;
@group(0) @binding(1) var<storage, read> rest: array<u32>;

fn floats(x: u32, y: u32, z: u32) -> vec3<f32> {
    return bitcast<vec3<f32>>(vec3<u32>(x, y, z));
}

fn unit(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    return select(fallback, v * inverseSqrt(max(len2, 1e-30)), len2 > 1e-20);
}

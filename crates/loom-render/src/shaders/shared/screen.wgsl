struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    towards: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
    sky: vec4<f32>,
    inverse: mat4x4<f32>,
    cascades: array<mat4x4<f32>, 3>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var sight: texture_2d<f32>;
@group(1) @binding(2) var sight_sampler: sampler;

const PI: f32 = 3.14159265;
const GOLDEN: f32 = 2.39996323;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn place_of(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let at = frame.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return at.xyz / at.w;
}

fn on_screen(world: vec3<f32>) -> vec3<f32> {
    let clip = frame.view_proj * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w);
    let inside = clip.w > 0.0 && all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0));
    return vec3<f32>(uv, select(0.0, 1.0, inside));
}

fn alike(a: f32, b: f32) -> f32 {
    return exp(-abs(a - b) / (0.01 * a + 0.02));
}

struct Ray {
    base: vec4<f32>,
    step: vec4<f32>,
}

fn ray_of(uv: vec2<f32>) -> Ray {
    let base = frame.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return Ray(base, frame.inverse[2]);
}

fn far_on(ray: Ray, d: f32) -> f32 {
    let at = ray.base + ray.step * d;
    return distance(at.xyz / at.w, frame.eye.xyz);
}

struct Shares {
    @location(0) hdr: vec4<f32>,
    @location(1) sky: vec4<f32>,
    @location(2) front: vec4<f32>,
}

fn shares(hdr: vec4<f32>, sky: vec4<f32>, front: vec4<f32>) -> Shares {
    let open = 1.0 - hdr.a;
    let bare = vec4<f32>(max(hdr.rgb - front.rgb, vec3<f32>(0.0)) * open, open);
    return Shares(hdr, select(bare, sky, sky.a > 0.0), front);
}

fn blended(a: Shares, b: Shares, t: f32) -> Shares {
    return Shares(mix(a.hdr, b.hdr, t), mix(a.sky, b.sky, t), mix(a.front, b.front, t));
}

fn within(at: vec2<i32>, size: vec2<u32>) -> vec2<i32> {
    return clamp(at, vec2<i32>(0), vec2<i32>(size) - 1);
}

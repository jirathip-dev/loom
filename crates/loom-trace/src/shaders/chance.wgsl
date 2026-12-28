var<private> place: vec3<u32>;
var<private> draw: u32;
var<private> asked: u32;

fn chance() -> vec4<f32> {
    var v = vec4<u32>(place, draw ^ view.size.w) * 1664525u + 1013904223u;
    draw += 1u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v ^= v >> vec4<u32>(16u);
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return vec4<f32>(v >> vec4<u32>(8u)) / 16777216.0;
}

fn round_of(u: f32) -> vec2<f32> {
    return vec2<f32>(cos(2.0 * PI * u), sin(2.0 * PI * u));
}

fn hemisphere_of(n: vec3<f32>, u: vec2<f32>) -> vec3<f32> {
    return frame_of(n) * vec3<f32>(sqrt(u.x) * round_of(u.y), sqrt(1.0 - u.x));
}

fn cone_of(n: vec3<f32>, least: f32, u: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - u.x * (1.0 - least);
    return frame_of(n) * vec3<f32>(sqrt(max(1.0 - z * z, 0.0)) * round_of(u.y), z);
}

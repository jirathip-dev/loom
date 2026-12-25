@group(0) @binding(0) var small: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> shown: vec4<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn read(at: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(small, linear, at / size, 0.0).rgb;
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(small));
    let place = at.xy * shown.xy * size;
    let first = floor(place - 0.5) + 0.5;
    let f = place - first;
    // Catmull-Rom, its two middle taps read as one, without the corners.
    let before = f * (-0.5 + f * (1.0 - 0.5 * f));
    let near = 1.0 + f * f * (1.5 * f - 2.5);
    let far = f * (0.5 + f * (2.0 - 1.5 * f));
    let after = f * f * (0.5 * f - 0.5);
    let middle = near + far;
    let between = first + far / middle;
    let cross = array<vec3<f32>, 5>(
        vec3<f32>(between, middle.x * middle.y),
        vec3<f32>(first.x - 1.0, between.y, before.x * middle.y),
        vec3<f32>(first.x + 2.0, between.y, after.x * middle.y),
        vec3<f32>(between.x, first.y - 1.0, middle.x * before.y),
        vec3<f32>(between.x, first.y + 2.0, middle.x * after.y),
    );
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 5; i++) {
        sum += vec4<f32>(read(cross[i].xy, size), 1.0) * cross[i].z;
    }
    let a = read(first, size);
    let b = read(first + vec2<f32>(1.0, 0.0), size);
    let c = read(first + vec2<f32>(0.0, 1.0), size);
    let d = read(first + vec2<f32>(1.0, 1.0), size);
    let low = min(min(a, b), min(c, d));
    let high = max(max(a, b), max(c, d));
    return vec4<f32>(clamp(sum.rgb / sum.w, low, high), 1.0);
}

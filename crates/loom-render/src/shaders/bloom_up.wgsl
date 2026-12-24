@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> bloom: vec4<f32>;

struct Out {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Out {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return Out(vec4<f32>(x, y, 0.0, 1.0), vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5));
}

fn tap(uv: vec2<f32>, texel: vec2<f32>, x: f32, y: f32) -> vec3<f32> {
    return textureSample(source, linear, uv + vec2<f32>(x, y) * texel).rgb;
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let t = 1.0 / vec2<f32>(textureDimensions(source));
    let corners = tap(o.uv, t, -1.0, -1.0) + tap(o.uv, t, 1.0, -1.0) + tap(o.uv, t, -1.0, 1.0) + tap(o.uv, t, 1.0, 1.0);
    let edges = tap(o.uv, t, 0.0, -1.0) + tap(o.uv, t, -1.0, 0.0) + tap(o.uv, t, 1.0, 0.0) + tap(o.uv, t, 0.0, 1.0);
    let centre = tap(o.uv, t, 0.0, 0.0);
    return vec4<f32>((corners + edges * 2.0 + centre * 4.0) / 16.0 * bloom.y, 0.0);
}

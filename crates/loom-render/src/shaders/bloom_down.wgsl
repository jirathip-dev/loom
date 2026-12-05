@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;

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
    let inner = tap(o.uv, t, -1.0, -1.0) + tap(o.uv, t, 1.0, -1.0) + tap(o.uv, t, -1.0, 1.0) + tap(o.uv, t, 1.0, 1.0);
    let corners = tap(o.uv, t, -2.0, -2.0) + tap(o.uv, t, 2.0, -2.0) + tap(o.uv, t, -2.0, 2.0) + tap(o.uv, t, 2.0, 2.0);
    let edges = tap(o.uv, t, 0.0, -2.0) + tap(o.uv, t, -2.0, 0.0) + tap(o.uv, t, 2.0, 0.0) + tap(o.uv, t, 0.0, 2.0);
    let centre = tap(o.uv, t, 0.0, 0.0);
    return vec4<f32>(inner * 0.125 + corners * 0.03125 + edges * 0.0625 + centre * 0.125, 1.0);
}

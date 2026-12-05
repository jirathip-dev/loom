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

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let colour = textureSample(source, linear, o.uv).rgb;
    let luma = dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722));
    let kept = max(luma - bloom.x, 0.0) / max(luma, 1e-4);
    return vec4<f32>(colour * kept, 1.0);
}

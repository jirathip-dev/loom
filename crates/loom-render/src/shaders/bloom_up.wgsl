@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<uniform> bloom: vec4<f32>;

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(tented(source, linear, o.uv) * bloom.y, 0.0);
}

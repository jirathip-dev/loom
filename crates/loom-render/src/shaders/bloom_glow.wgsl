@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var sky: texture_2d<f32>;
@group(0) @binding(2) var source: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<uniform> bloom: vec4<f32>;

struct Lit {
    @location(0) hdr: vec4<f32>,
    @location(1) sky: vec4<f32>,
}

@fragment
fn fs_main(o: Out) -> Lit {
    let pixel = vec2<i32>(o.at.xy);
    let glow = tented(source, linear, o.uv) * bloom.y;
    let image = textureLoad(hdr, pixel, 0);
    let open = textureLoad(sky, min(pixel, vec2<i32>(textureDimensions(sky)) - 1), 0);
    return Lit(
        vec4<f32>(image.rgb + glow, image.a),
        vec4<f32>(open.rgb + glow * open.a, open.a),
    );
}

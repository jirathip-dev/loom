@group(0) @binding(0) var hdr: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(clamp(1.0 - textureLoad(hdr, vec2<i32>(at.xy), 0).a, 0.0, 1.0));
}

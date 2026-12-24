@group(2) @binding(0) var light: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(light, vec2<i32>(at.xy), 0);
}

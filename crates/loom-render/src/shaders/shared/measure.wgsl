@group(0) @binding(0) var hdr: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) cell: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(cell.xy / GRID * vec2<f32>(textureDimensions(hdr)));
    let texel = textureLoad(hdr, at, 0);
    let luma = dot(texel.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let share = texel.a * in_view(at);
    return vec4<f32>(share * log2(max(luma, 1e-4)), share, 0.0, 0.0);
}

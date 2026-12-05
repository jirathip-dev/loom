@group(0) @binding(0) var table: texture_2d<f32>;
@group(0) @binding(1) var<uniform> strength: vec4<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<u32>(at.xy);
    let n = textureDimensions(table).y;
    let identity = vec3<f32>(f32(p.x % n), f32(p.y), f32(p.x / n)) / f32(n - 1u);
    let mapped = textureLoad(table, p, 0).rgb;
    return vec4<f32>((mapped - identity) * strength.x, 0.0);
}

@group(0) @binding(0) var measured: texture_2d<f32>;
@group(0) @binding(1) var<uniform> settings: vec4<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(measured));
    var sum = vec2<f32>(0.0);
    for (var y = 0; y < size.y; y++) {
        for (var x = 0; x < size.x; x++) {
            sum += textureLoad(measured, vec2<i32>(x, y), 0).xy;
        }
    }
    if sum.y <= 0.5 && settings.w > 0.0 {
        discard;
    }
    let mean = select(settings.x, sum.x / max(sum.y, 1e-4), sum.y > 0.5);
    return vec4<f32>(clamp(settings.x - mean, settings.y, settings.z), 0.0, 0.0, 0.0);
}

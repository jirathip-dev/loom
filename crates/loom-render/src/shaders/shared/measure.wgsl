const GRID: u32 = 32u;

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> settings: vec4<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(hdr));
    var sum = 0.0;
    var weight = 0.0;
    for (var y = 0u; y < GRID; y++) {
        for (var x = 0u; x < GRID; x++) {
            let at = (vec2<f32>(f32(x), f32(y)) + 0.5) / f32(GRID) * size;
            let texel = textureLoad(hdr, vec2<i32>(at), 0);
            let luma = dot(texel.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
            let share = texel.a * in_view(vec2<i32>(at));
            sum += share * log2(max(luma, 1e-4));
            weight += share;
        }
    }
    if weight <= 0.5 && settings.w > 0.0 {
        discard;
    }
    let measured = select(settings.x, sum / max(weight, 1e-4), weight > 0.5);
    return vec4<f32>(clamp(settings.x - measured, settings.y, settings.z), 0.0, 0.0, 0.0);
}

@group(2) @binding(0) var gathered: texture_2d<f32>;
@group(2) @binding(1) var hdr: texture_2d<f32>;
@group(2) @binding(2) var depth: texture_depth_2d;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = textureDimensions(depth);
    let uv = at.xy / vec2<f32>(size);
    let d = textureLoad(depth, vec2<i32>(at.xy), 0);
    if d >= 1.0 {
        return vec4<f32>(0.0);
    }
    let own = distance(place_of(uv, d), frame.eye.xyz);
    let last = vec2<i32>(textureDimensions(gathered)) - 1;
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var x = -2; x <= 2; x++) {
        for (var y = -2; y <= 2; y++) {
            let near = clamp(vec2<i32>(at.xy * 0.25) + vec2<i32>(x, y), vec2<i32>(0), last);
            let texel = textureLoad(gathered, near, 0);
            let share = select(0.0, alike(own, texel.a), texel.a >= 0.0);
            sum += texel.rgb * share;
            weight += share;
        }
    }
    let lit = textureLoad(hdr, vec2<i32>(at.xy), 0).rgb;
    let tint = lit / (max(lit.r, max(lit.g, lit.b)) + 0.03);
    return vec4<f32>(sum / max(weight, 1e-4) * tint * effects.near_light.z, 0.0);
}

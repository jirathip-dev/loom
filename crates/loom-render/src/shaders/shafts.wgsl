const STEPS: u32 = 24u;

@group(2) @binding(0) var depth: texture_depth_2d;
@group(2) @binding(1) var shadow_map: texture_depth_2d_array;

fn sunny(world: vec3<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(shadow_map));
    for (var c = 0; c < 3; c++) {
        let at = frame.cascades[c] * vec4<f32>(world, 1.0);
        let uv = vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
        if all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) && at.z > 0.0 && at.z < 1.0 {
            return select(0.0, 1.0, at.z <= textureLoad(shadow_map, vec2<i32>(uv * size), c, 0));
        }
    }
    return 1.0;
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    let pixel = min(vec2<i32>(at.xy) * 2, vec2<i32>(size) - 1);
    let end = place_of((vec2<f32>(pixel) + 0.5) / size, textureLoad(depth, pixel, 0)) - frame.eye.xyz;
    let far = min(length(end), effects.air.y);
    let along = normalize(end);
    let sun2 = dot(frame.towards.xyz, frame.towards.xyz);
    let align = dot(along, frame.towards.xyz) * inverseSqrt(max(sun2, 1e-8));
    let forward = 0.5 + 1.5 * pow(max(align, 0.0), 6.0);
    let density = effects.air.x;
    let stride = far / f32(STEPS);
    let shift = noise(floor(at.xy));
    var lit = 0.0;
    for (var i = 0u; i < STEPS; i++) {
        let gone = (f32(i) + shift) * stride;
        lit += sunny(frame.eye.xyz + along * gone) * exp(-density * gone);
    }
    return vec4<f32>(frame.light.rgb * (lit * stride * density * forward / (4.0 * PI)), far);
}

const STEPS: u32 = 16u;

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var normals: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    let d = textureLoad(depth, vec2<i32>(at.xy), 0);
    let sun2 = dot(frame.towards.xyz, frame.towards.xyz);
    if d >= 1.0 || sun2 <= 1e-8 {
        return vec4<f32>(1.0);
    }
    let sun = frame.towards.xyz * inverseSqrt(sun2);
    let n = textureLoad(normals, vec2<i32>(at.xy), 0).xyz;
    let start = place_of(at.xy / size, d);
    let far = distance(start, frame.eye.xyz);
    let lifted = start + n * (0.004 + far * 0.0015);
    let reach = effects.near_light.y;
    let shift = noise(floor(at.xy));
    var shade = 1.0;
    for (var i = 0u; i < STEPS; i++) {
        let along = (f32(i) + shift) / f32(STEPS);
        let point = lifted + sun * reach * along;
        let seen = on_screen(point);
        if seen.z == 0.0 {
            break;
        }
        let there = place_of(seen.xy, textureLoad(depth, vec2<i32>(seen.xy * size), 0));
        let behind = distance(point, frame.eye.xyz) - distance(there, frame.eye.xyz);
        if behind > far * 0.001 && behind < reach * 0.25 {
            shade = smoothstep(0.5, 1.0, along);
            break;
        }
    }
    return vec4<f32>(shade);
}

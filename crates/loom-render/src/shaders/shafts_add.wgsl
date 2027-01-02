@group(0) @binding(0) var gathered: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var open: texture_2d<f32>;

struct Out {
    @location(0) hdr: vec4<f32>,
    @location(1) front: vec4<f32>,
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Out {
    let uv = at.xy / vec2<f32>(textureDimensions(depth));
    let d = textureLoad(depth, vec2<i32>(at.xy), 0);
    let world = place_of(uv, d);
    let own = min(distance(world, frame.eye.xyz), effects.air.y);
    let last = vec2<i32>(textureDimensions(gathered)) - 1;
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var x = -2; x <= 2; x++) {
        for (var y = -2; y <= 2; y++) {
            let near = clamp(vec2<i32>(at.xy * 0.5) + vec2<i32>(x, y), vec2<i32>(0), last);
            let texel = textureLoad(gathered, near, 0);
            let share = alike(own, texel.a) + 1e-3;
            sum += texel.rgb * share;
            weight += share;
        }
    }
    let seen = select(smoothstep(0.0, 0.5, sight_at(world)), 1.0, d >= 1.0);
    let light = vec4<f32>(sum / weight * seen, 0.0);
    let bare = d >= 1.0 || textureLoad(open, within(vec2<i32>(at.xy), textureDimensions(open)), 0).r > 0.5;
    return Out(light, select(vec4<f32>(0.0), light, bare));
}

@group(2) @binding(0) var<uniform> effects: Effects;
@group(2) @binding(1) var sight: texture_2d<f32>;
@group(2) @binding(2) var sight_sampler: sampler;
@group(3) @binding(0) var scene_depth: texture_depth_2d;
@group(3) @binding(1) var shadow_map: texture_depth_2d_array;
@group(3) @binding(2) var shadow_sampler: sampler_comparison;
@group(3) @binding(3) var open: texture_2d<f32>;

fn towards_sun() -> vec3<f32> {
    let len2 = dot(frame.towards.xyz, frame.towards.xyz);
    return select(vec3<f32>(0.0, 1.0, 0.0), frame.towards.xyz * inverseSqrt(len2), len2 > 1e-8);
}

fn sun_reaches(world: vec3<f32>) -> f32 {
    for (var c = 0; c < 3; c++) {
        let at = frame.cascades[c] * vec4<f32>(world + towards_sun() * 0.05, 1.0);
        let uv = vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
        if all(uv > vec2<f32>(0.01)) && all(uv < vec2<f32>(0.99)) && at.z > 0.0 && at.z < 1.0 {
            return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, c, at.z);
        }
    }
    return 1.0;
}

fn hazed(colour: vec3<f32>, alpha: f32, world: vec3<f32>) -> vec3<f32> {
    let far = max(distance(world, frame.eye.xyz) - frame.fog.y, 0.0);
    let height = 0.45 + 0.55 * exp(-max(world.y, 0.0) * frame.horizon.w);
    let fog = clamp(1.0 - exp(-far * frame.fog.x * height), 0.0, 0.72);
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    return mix(colour, horizon * alpha, fog);
}

struct Sheer {
    @location(0) hdr: vec4<f32>,
    @location(1) light: vec4<f32>,
}

fn sheer(colour: vec4<f32>, at: vec4<f32>) -> Sheer {
    let pixel = vec2<i32>(at.xy);
    let painted = textureLoad(open, min(pixel, vec2<i32>(textureDimensions(open)) - 1), 0).r > 0.5;
    let bare = painted || textureLoad(scene_depth, pixel, 0) >= 1.0;
    return Sheer(colour, select(vec4<f32>(0.0), colour, bare));
}

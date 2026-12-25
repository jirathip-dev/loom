@group(2) @binding(3) var paint: texture_2d<f32>;
@group(2) @binding(4) var lamp_map: texture_depth_2d_array;
@group(2) @binding(5) var contact: texture_2d<f32>;
@group(2) @binding(6) var depth: texture_depth_2d;
@group(2) @binding(7) var last_seen: texture_2d<f32>;
@group(3) @binding(0) var<uniform> effects: Effects;
@group(3) @binding(1) var sight: texture_2d<f32>;
@group(3) @binding(2) var sight_sampler: sampler;

fn painted(base: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    if effects.counts.w == 0u {
        return base;
    }
    let over = textureLoad(paint, vec2<i32>(at), 0);
    return base * (1.0 - over.a) + over.rgb;
}

fn lamp_shade(lamp: u32, world: vec3<f32>, n: vec3<f32>) -> f32 {
    if lamp >= min(effects.counts.y, 4u) {
        return 1.0;
    }
    let source = frame.point_pos[lamp].xyz;
    let texel = 1.0 / f32(textureDimensions(lamp_map).x);
    let lifted = world + n * (0.01 + distance(world, source) * 3.0 * texel);
    let away = lifted - source;
    let side = abs(away);
    var face = select(5u, 4u, away.z > 0.0);
    if side.x >= side.y && side.x >= side.z {
        face = select(1u, 0u, away.x > 0.0);
    } else if side.y >= side.z {
        face = select(3u, 2u, away.y > 0.0);
    }
    let layer = lamp * 6u + face;
    let clip = effects.lamps[layer] * vec4<f32>(lifted, 1.0);
    if clip.w <= 0.0 || clip.z <= 0.0 || clip.z >= clip.w {
        return 1.0;
    }
    let uv = vec2<f32>(0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w);
    return softened(lamp_map, uv, layer, clip.z / clip.w);
}

fn contact_shade(at: vec2<f32>) -> f32 {
    if effects.near_light.y <= 0.0 {
        return 1.0;
    }
    return textureLoad(contact, vec2<i32>(at), 0).r;
}

fn around(along: vec3<f32>, rough: f32) -> vec3<f32> {
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    let above = mix(horizon, frame.sky.rgb, sqrt(clamp(along.y, 0.0, 1.0)));
    let sun = frame.light.rgb * max(safe_sun_dir().y, 0.0) / PI;
    let below = effects.ground.rgb * (frame.sky.rgb + sun);
    let width = mix(0.05, 1.0, rough);
    return mix(below, above, smoothstep(-width, width, along.y));
}

fn surroundings(n: vec3<f32>, v: vec3<f32>, base: vec3<f32>, f0: vec3<f32>, metallic: f32) -> vec3<f32> {
    if effects.ground.w + effects.near_light.x <= 0.0 {
        return vec3<f32>(0.0);
    }
    let rough = clamp(surface.colour_roughness.w, 0.0, 1.0);
    let n_v = clamp(dot(n, v), 0.0, 1.0);
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * n_v)) * r.x + r.y;
    let mirrored = f0 * (r.z - 1.04 * a) + max(r.w + 1.04 * a, 0.0);
    let diffuse = around(n, 1.0) * base * (1.0 - metallic) * effects.ground.w;
    return diffuse + around(reflect(-v, n), rough) * mirrored * effects.near_light.x;
}

const STRIDES: u32 = 16u;
const THICK: f32 = 0.6;
const LEVEL: f32 = 0.01;
const LEVEL_FAR: f32 = 0.001;
const ROUNDED: f32 = 4e-7;

fn far_at(at: vec2<f32>, d: f32) -> f32 {
    let i = frame.inverse;
    return 1.0 / (i[0].w * at.x + i[1].w * at.y + i[2].w * d + i[3].w);
}

// How far `at` lies behind what the eye sees there: 0 where that is the sky or no higher than the water, as a ray going up meets neither.
fn behind(at: vec3<f32>, start: vec3<f32>, rise: vec4<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(depth));
    let texel = floor((vec2<f32>(0.5, -0.5) * at.xy + 0.5) * size);
    let d = textureLoad(depth, vec2<i32>(texel), 0);
    let centre = ((texel + 0.5) / size - 0.5) * vec2<f32>(2.0, -2.0);
    let seen = far_at(centre, d);
    let above = dot(rise.xyz, vec3<f32>(centre, d) - start) * seen;
    if d >= 1.0 || above < LEVEL + rise.w * seen {
        return 0.0;
    }
    return far_at(at.xy, at.z) - far_at(at.xy, d);
}

// What the last frame showed along a ray from the water, and how sure that is: 0 where it showed nothing of it.
fn in_water(at: vec2<f32>, world: vec3<f32>, n: vec3<f32>, along: vec3<f32>) -> vec4<f32> {
    let reach = effects.mirror.y;
    if effects.mirror.x <= 0.0 || along.y <= 0.0 {
        return vec4<f32>(0.0);
    }
    let from_clip = frame.view_proj * vec4<f32>(world, 1.0);
    let way = frame.view_proj * vec4<f32>(along, 0.0);
    let far = select(reach, min(reach, 0.9 * from_clip.w / -way.w), way.w < 0.0);
    let to_clip = from_clip + way * far;
    let start = from_clip.xyz / from_clip.w;
    // The way up from the water in clip space, from `world` and not the origin, so that a high place loses no precision.
    let level = vec4<f32>(n, -dot(n, world));
    // A depth is rounded more the farther the eye is from the origin.
    let rounded = ROUNDED * length(frame.eye.xyz) * abs(frame.inverse[2].w);
    let rise = vec4<f32>((level * frame.inverse).xyz, LEVEL_FAR + rounded);
    let whole = to_clip.xyz / to_clip.w - start;
    let edge = (sign(whole.xy) - start.xy) / whole.xy;
    let inside = min(1.0, min(select(1.0, edge.x, whole.x != 0.0), select(1.0, edge.y, whole.y != 0.0)));
    let line = whole * inside;
    var before = 0.0;
    var hit = 0.0;
    var deep = from_clip.w;
    for (var i = 0u; i < STRIDES; i++) {
        let t = (f32(i) + noise(floor(at))) / f32(STRIDES);
        let point = start + line * t;
        let was = deep;
        deep = far_at(point.xy, point.z);
        let under = behind(point, start, rise);
        if under > 0.0 && under < THICK + abs(deep - was) {
            hit = t;
            break;
        }
        before = t;
    }
    if hit == 0.0 {
        return vec4<f32>(0.0);
    }
    for (var i = 0; i < 5; i++) {
        let middle = 0.5 * (before + hit);
        if behind(start + line * middle, start, rise) > 0.0 {
            hit = middle;
        } else {
            before = middle;
        }
    }
    let there = start + line * hit;
    let past = effects.past * vec4<f32>(there, 1.0);
    if past.w <= 0.0 {
        return vec4<f32>(0.0);
    }
    let uv = vec2<f32>(0.5, -0.5) * past.xy / past.w + 0.5;
    let rim = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    let place = frame.inverse * vec4<f32>(there, 1.0);
    let share = distance(place.xyz / place.w, world) / reach;
    let sure = smoothstep(0.0, 0.08, rim) * (1.0 - smoothstep(0.7, 1.0, share)) * (1.0 - smoothstep(0.5 * THICK, THICK, behind(there, start, rise)));
    let colour = textureSampleLevel(last_seen, sight_sampler, uv, 0.0);
    if !finite(colour) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(colour.rgb, sure * colour.a);
}

fn mirrored_share(fresnel: f32) -> f32 {
    return effects.mirror.x + (1.0 - effects.mirror.x) * fresnel;
}

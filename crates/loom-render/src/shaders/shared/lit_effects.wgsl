@group(2) @binding(3) var paint: texture_2d<f32>;
@group(2) @binding(4) var lamp_map: texture_depth_2d_array;
@group(2) @binding(5) var contact: texture_2d<f32>;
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
    var lit = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let near = uv + vec2<f32>(f32(x), f32(y)) * texel;
            lit += textureSampleCompareLevel(lamp_map, shadow_sampler, near, layer, clip.z / clip.w);
        }
    }
    return lit / 9.0;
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

struct Effects {
    counts: vec4<u32>,
    right: vec4<f32>,
    up: vec4<f32>,
    cut: vec4<f32>,
    points: array<vec4<f32>, 16>,
    sight_area: vec4<f32>,
    sight_look: vec4<f32>,
    lamps: array<mat4x4<f32>, 24>,
    ground: vec4<f32>,
    near_light: vec4<f32>,
    air: vec4<f32>,
    focus: vec4<f32>,
    past: mat4x4<f32>,
    settle: vec4<f32>,
    mirror: vec4<f32>,
    weather: vec4<f32>,
    carried: vec4<f32>,
    above: mat4x4<f32>,
}

const EXPONENT: vec4<u32> = vec4<u32>(0x7f800000u);

fn finite(c: vec4<f32>) -> bool {
    return all((bitcast<vec4<u32>>(c) & EXPONENT) != EXPONENT);
}

fn noise(at: vec2<f32>) -> f32 {
    let turned = at + 5.588238 * effects.settle.y;
    return fract(52.9829189 * fract(dot(turned, vec2<f32>(0.06711056, 0.00583715))));
}

fn cut(world: vec3<f32>, at: vec2<f32>) -> bool {
    let eye = frame.eye.xyz;
    let radius = effects.cut.x;
    let soft = effects.cut.y;
    var gone = 0.0;
    for (var i = 0u; i < min(effects.counts.x, 16u); i++) {
        let point = effects.points[i].xyz;
        let reach = distance(point, eye);
        let along = (point - eye) / max(reach, 1e-4);
        let ahead = dot(world - eye, along);
        let aside = length(world - eye - along * ahead);
        let end = reach - effects.cut.z;
        let above = select(1.0, smoothstep(0.0, soft, world.y - point.y), eye.y >= point.y);
        let open = (1.0 - smoothstep(radius, radius + soft, aside)) * (1.0 - smoothstep(end - soft, end, ahead));
        gone = max(gone, open * above);
    }
    return noise(floor(at)) < gone * effects.cut.w;
}

fn sight_at(world: vec3<f32>) -> f32 {
    if effects.counts.z == 0u {
        return 1.0;
    }
    let at = (world.xz - effects.sight_area.xy) * effects.sight_area.zw;
    let step = effects.sight_look.w * 0.5 * effects.sight_area.zw;
    var sum = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let near = at + vec2<f32>(f32(x), f32(y)) * step;
            sum += textureSampleLevel(sight, sight_sampler, near, 0.0).r;
        }
    }
    return sum / 9.0;
}

fn in_sight(world: vec3<f32>) -> f32 {
    return smoothstep(0.51, 1.0, sight_at(world));
}

fn veiled(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let seen = sight_at(world);
    let grey = dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722)) * effects.sight_look.rgb;
    return mix(grey, colour, smoothstep(0.51, 1.0, seen)) * smoothstep(0.0, 0.5, seen);
}

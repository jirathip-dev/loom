const TAPS: u32 = 24u;

struct Gathered {
    @location(0) hdr: vec4<f32>,
    @location(1) sky: vec4<f32>,
    @location(2) front: vec4<f32>,
    @location(3) weight: vec4<f32>,
}

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var sky: texture_2d<f32>;
@group(0) @binding(2) var front: texture_2d<f32>;
@group(0) @binding(3) var depth: texture_depth_2d;

fn blur_of(far: f32) -> f32 {
    let off = abs(far - effects.focus.x) - effects.focus.y;
    return clamp(off / effects.focus.y, 0.0, 1.0);
}

fn seen(at: vec2<i32>) -> Shares {
    let open = textureLoad(sky, within(at, textureDimensions(sky)), 0);
    let before_sky = textureLoad(front, within(at, textureDimensions(front)), 0);
    return shares(textureLoad(hdr, at, 0), open, before_sky);
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Gathered {
    let size = vec2<f32>(textureDimensions(hdr));
    let pixel = within(vec2<i32>(at.xy * 2.0), textureDimensions(hdr));
    let most = effects.focus.z * size.y;
    let ray = ray_of((vec2<f32>(pixel) + 0.5) / size);
    let own = far_on(ray, textureLoad(depth, pixel, 0));
    let blur = blur_of(own) * most;
    var mean = Shares(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var weight = 0.0;
    let shift = noise(floor(at.xy)) * 2.0 * PI;
    for (var i = 0u; i < TAPS; i++) {
        let away = sqrt((f32(i) + 0.5) / f32(TAPS)) * most;
        let turn = f32(i) * GOLDEN + shift;
        let step = vec2<i32>(round(vec2<f32>(cos(turn), sin(turn)) * away));
        let near = within(pixel + step, textureDimensions(hdr));
        let far = far_on(ray, textureLoad(depth, near, 0));
        let theirs = blur_of(far) * most;
        let reach = select(theirs, min(theirs, blur), far > own);
        let share = clamp(reach - away + 0.5, 0.0, 1.0);
        if share <= 0.0 {
            continue;
        }
        weight += share;
        mean = blended(mean, seen(near), share / weight);
    }
    let before = vec4<f32>(mean.hdr.rgb - mean.sky.rgb, mean.hdr.a);
    return Gathered(before, mean.sky, mean.front, vec4<f32>(weight, own, 0.0, 1.0));
}

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var front: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var sky_history: texture_2d<f32>;
@group(0) @binding(4) var front_history: texture_2d<f32>;
@group(0) @binding(5) var depth: texture_depth_2d;
@group(0) @binding(6) var linear: sampler;

const LARGEST: f32 = 65504.0;
const EXPONENT: vec4<u32> = vec4<u32>(0x7f800000u);

fn finite(c: vec4<f32>) -> bool {
    return all((bitcast<vec4<u32>>(c) & EXPONENT) != EXPONENT);
}

fn sound(s: Shares) -> bool {
    return finite(s.hdr) && finite(s.sky) && finite(s.front);
}

fn dimmed(c: vec4<f32>) -> f32 {
    return 1.0 / (1.0 + max(c.r, max(c.g, c.b)));
}

fn seen(at: vec2<i32>) -> Shares {
    let before_sky = textureLoad(front, within(at, textureDimensions(front)), 0);
    return shares(textureLoad(hdr, at, 0), vec4<f32>(0.0), before_sky);
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Shares {
    let pixel = vec2<i32>(at.xy);
    let size = textureDimensions(hdr);
    var now = seen(pixel);
    var low = vec4<f32>(LARGEST);
    var high = -low;
    var nearest = 1.0;
    var mean = Shares(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var weight = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let near = within(pixel + vec2<i32>(x, y), size);
            nearest = min(nearest, textureLoad(depth, near, 0));
            let texel = seen(near);
            if !sound(texel) {
                continue;
            }
            let share = dimmed(texel.hdr);
            weight += share;
            mean = blended(mean, texel, share / weight);
            low = min(low, texel.hdr);
            high = max(high, texel.hdr);
        }
    }
    if !sound(now) {
        now = mean;
    }
    let across = at.xy / vec2<f32>(size);
    let past = effects.past * vec4<f32>(across.x * 2.0 - 1.0, 1.0 - across.y * 2.0, nearest, 1.0);
    let uv = vec2<f32>(0.5 + 0.5 * past.x / past.w, 0.5 - 0.5 * past.y / past.w);
    let inside = past.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0));
    if effects.settle.z == 0.0 || !inside || weight == 0.0 {
        return now;
    }
    let last = Shares(
        textureSampleLevel(history, linear, uv, 0.0),
        textureSampleLevel(sky_history, linear, uv, 0.0),
        textureSampleLevel(front_history, linear, uv, 0.0),
    );
    if !sound(last) {
        return now;
    }
    let gap = last.hdr - mean.hdr;
    let room = select(mean.hdr - low, high - mean.hdr, gap > vec4<f32>(0.0)) + 1e-3 * mean.hdr + 1e-5;
    let held = min(room / max(abs(gap), vec4<f32>(1e-6)), vec4<f32>(1.0));
    let before = blended(mean, last, min(min(held.r, held.g), min(held.b, held.a)));
    let old = effects.settle.x * dimmed(before.hdr);
    let fresh = (1.0 - effects.settle.x) * dimmed(now.hdr);
    return blended(now, before, old / (old + fresh));
}

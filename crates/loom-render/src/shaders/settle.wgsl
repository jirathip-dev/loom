@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var front: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var sky_history: texture_2d<f32>;
@group(0) @binding(4) var front_history: texture_2d<f32>;
@group(0) @binding(5) var depth: texture_depth_2d;
@group(0) @binding(6) var moved: texture_2d<f32>;
@group(0) @binding(7) var linear: sampler;

const LARGEST: f32 = 65504.0;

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

struct Taps {
    x: vec3<f32>,
    y: vec3<f32>,
    centre: f32,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

// Catmull-Rom without its corners, in five reads: a plain read blurs the history again each frame the eye moves.
fn taps(uv: vec2<f32>, size: vec2<f32>) -> Taps {
    let at = uv * size;
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let before = f * (f * (1.0 - 0.5 * f) - 0.5);
    let after = f * f * (0.5 * f - 0.5);
    let inner = 1.0 - before - after;
    let a = (middle - 1.0) / size;
    let b = (middle + f * (0.5 + f * (2.0 - 1.5 * f)) / inner) / size;
    let c = (middle + 2.0) / size;
    let outer = before + after;
    let whole = inner.x * inner.y + outer.x * inner.y + inner.x * outer.y;
    let row = inner.y / whole;
    let column = inner.x / whole;
    return Taps(
        vec3<f32>(a.x, b.x, c.x),
        vec3<f32>(a.y, b.y, c.y),
        inner.x * row,
        before.x * row,
        after.x * row,
        before.y * column,
        after.y * column,
    );
}

fn crisp(image: texture_2d<f32>, t: Taps) -> vec4<f32> {
    return textureSampleLevel(image, linear, vec2<f32>(t.x.y, t.y.y), 0.0) * t.centre
        + textureSampleLevel(image, linear, vec2<f32>(t.x.x, t.y.y), 0.0) * t.left
        + textureSampleLevel(image, linear, vec2<f32>(t.x.z, t.y.y), 0.0) * t.right
        + textureSampleLevel(image, linear, vec2<f32>(t.x.y, t.y.x), 0.0) * t.top
        + textureSampleLevel(image, linear, vec2<f32>(t.x.y, t.y.z), 0.0) * t.bottom;
}

fn surface(s: Shares) -> vec4<f32> {
    return vec4<f32>(s.hdr.rgb - s.sky.rgb - s.front.rgb, s.hdr.a);
}

// How far `plain` may go towards `sharp` before one part of the light falls below 0, give or take what a half float rounds off.
fn reach(plain: vec4<f32>, sharp: vec4<f32>, rounding: vec4<f32>) -> f32 {
    let far = (max(plain, vec4<f32>(0.0)) + rounding) / max(plain - sharp, rounding);
    return min(min(far.r, far.g), min(far.b, far.a));
}

fn lifted(s: Shares) -> Shares {
    let none = vec4<f32>(0.0);
    return Shares(max(s.hdr, none), max(s.sky, none), max(s.front, none));
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Shares {
    let pixel = vec2<i32>(at.xy);
    let size = textureDimensions(hdr);
    var now = seen(pixel);
    var low = vec4<f32>(LARGEST);
    var high = -low;
    var nearest = 1.0;
    var foremost = pixel;
    var mean = Shares(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var weight = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let near = within(pixel + vec2<i32>(x, y), size);
            let far = textureLoad(depth, near, 0);
            if far < nearest {
                nearest = far;
                foremost = near;
            }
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
    let stood = vec2<f32>(0.5 + 0.5 * past.x / past.w, 0.5 - 0.5 * past.y / past.w);
    let uv = stood + textureLoad(moved, within(foremost, textureDimensions(moved)), 0).xy;
    let inside = past.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0));
    if effects.settle.z == 0.0 || !inside || weight == 0.0 {
        return now;
    }
    let plain = Shares(
        textureSampleLevel(history, linear, uv, 0.0),
        textureSampleLevel(sky_history, linear, uv, 0.0),
        textureSampleLevel(front_history, linear, uv, 0.0),
    );
    // Two calls that say the same: of the frame's own `size` the compiler makes the sums it always made, to the last bit.
    var at_history = taps(uv, vec2<f32>(size));
    if any(textureDimensions(history) != size) {
        at_history = taps(uv, vec2<f32>(textureDimensions(history)));
    }
    let sharp = Shares(
        crisp(history, at_history),
        crisp(sky_history, at_history),
        crisp(front_history, at_history),
    );
    if !sound(plain) || !sound(sharp) {
        return now;
    }
    // One factor for all three, as `Tone` takes the sky and the light before it from the hdr to find the surfaces' part.
    let rounding = 2e-3 * plain.hdr + 1e-6;
    let parts = min(reach(plain.sky, sharp.sky, rounding), reach(plain.front, sharp.front, rounding));
    let part = min(parts, reach(surface(plain), surface(sharp), rounding));
    // Lifted only here, after the look for a pixel that is not finite, as max() hides one.
    let last = lifted(blended(plain, sharp, min(part, 1.0)));
    let gap = last.hdr - mean.hdr;
    let room = select(mean.hdr - low, high - mean.hdr, gap > vec4<f32>(0.0)) + 1e-3 * mean.hdr + 1e-5;
    let held = min(room / max(abs(gap), vec4<f32>(1e-6)), vec4<f32>(1.0));
    let before = blended(mean, last, min(min(held.r, held.g), min(held.b, held.a)));
    let old = effects.settle.x * dimmed(before.hdr);
    let fresh = (1.0 - effects.settle.x) * dimmed(now.hdr);
    return blended(now, before, old / (old + fresh));
}

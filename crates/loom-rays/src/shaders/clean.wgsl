struct Settings {
    turn: u32,
    part: u32,
    // The most frames that one pixel remembers, or 0 where the last frame left nothing.
    most: f32,
    // What a pixel of the sky holds, and one that nothing is known of.
    open: f32,
}

@group(0) @binding(0) var rough: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var moved: texture_2d<f32>;
@group(0) @binding(3) var last: texture_2d<f32>;
@group(0) @binding(4) var last_memory: texture_2d<f32>;
@group(0) @binding(5) var normals: texture_2d<f32>;
@group(0) @binding(6) var<uniform> settings: Settings;

// What is kept of a pixel: its light, and how far off it was seen and for how many frames.
struct Cleaned {
    @location(0) light: vec4<f32>,
    @location(1) memory: vec4<f32>,
}

// How far the past may lie from this frame's own mean, in standard errors of that mean.
const ERRORS: f32 = 2.0;
const ROUNDING: f32 = 0.004;
// How many frames a pixel is left with when its past was wrong.
const DOUBTED: f32 = 2.0;
const APART: f32 = 0.05;
// Less than this share of like pixels tells nothing of this one.
const UNLIKE: f32 = 0.01;

struct Past {
    light: vec4<f32>,
    frames: f32,
}

// The last frame's light where the eye saw the same place of the same thing, and nothing where it saw another.
fn remembered(at: vec2<f32>, d: f32) -> Past {
    let size = vec2<f32>(textureDimensions(depth));
    let uv = at / size;
    let seen = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let past = effects.past * seen;
    let far = past.w / (frame.inverse * seen).w;
    let by = textureLoad(moved, within(vec2<i32>(at), textureDimensions(moved)), 0).xy;
    let was = vec2<f32>(0.5 + 0.5 * past.x / past.w, 0.5 - 0.5 * past.y / past.w) + by;
    if !(past.w > 0.0) || any(was < vec2<f32>(0.0)) || any(was > vec2<f32>(1.0)) {
        return Past(vec4<f32>(0.0), 0.0);
    }
    let wide = textureDimensions(last);
    let spot = was * vec2<f32>(wide) - 0.5;
    let corner = vec2<i32>(floor(spot));
    let part = spot - floor(spot);
    var light = vec4<f32>(0.0);
    var frames = 0.0;
    var all = 0.0;
    for (var i = 0; i < 4; i++) {
        let step = vec2<i32>(i & 1, i >> 1u);
        let near = within(corner + step, wide);
        let memory = textureLoad(last_memory, near, 0);
        let sides = mix(1.0 - part, part, vec2<f32>(step));
        let share = sides.x * sides.y;
        if memory.y >= 1.0 && abs(memory.x - far) < APART * abs(far) + 0.01 {
            light += textureLoad(last, near, 0) * share;
            frames += memory.y * share;
            all += share;
        }
    }
    if all < 0.1 {
        return Past(vec4<f32>(0.0), 0.0);
    }
    return Past(light / all, frames / all);
}

// A few rays a pixel, evened out over those of the sixteen pixels about it that lie in the plane of its surface, and then over the frames before. The past is held to what chance allows about this frame's own mean, so nothing that moved leaves a trail.
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Cleaned {
    let size = textureDimensions(depth);
    let pixel = vec2<i32>(at.xy);
    let d = textureLoad(depth, pixel, 0);
    if d >= 1.0 {
        return Cleaned(vec4<f32>(settings.open), vec4<f32>(0.0));
    }
    let side = 1.0 / vec2<f32>(size);
    let uv = at.xy * side;
    let ray = ray_of(uv);
    let here = ray.base + ray.step * d;
    let place = here.xyz / here.w;
    // How far the ray's base goes from one pixel to the next, over and down.
    let over = frame.inverse[0] * (2.0 * side.x);
    let down = frame.inverse[1] * (-2.0 * side.y);
    let up = textureLoad(normals, pixel, 0).xyz;
    let own = distance(place, frame.eye.xyz);
    var sum = vec4<f32>(0.0);
    var squares = vec4<f32>(0.0);
    var weight = 0.0;
    var weights = 0.0;
    for (var i = 0; i < 16; i++) {
        let by = within(pixel + vec2<i32>(i & 3, i >> 2u) - 1, size);
        let there = textureLoad(depth, by, 0);
        if there >= 1.0 || !casts(by, settings.turn, settings.part) {
            continue;
        }
        let off = vec2<f32>(by - pixel);
        let near = ray.base + over * off.x + down * off.y + ray.step * there;
        let aside = dot(near.xyz / near.w - place, up);
        let share = alike(own, own + aside) + 1e-4;
        let light = textureLoad(rough, cast_to(by, settings.part), 0);
        sum += light * share;
        squares += light * light * share;
        weight += share;
        weights += share * share;
    }
    // A picture may be so small that none of these casts a ray in this frame.
    let mean = select(vec4<f32>(settings.open), sum / max(weight, 1e-4), weight > 0.0);
    let spread = max(squares / max(weight, 1e-4) - mean * mean, vec4<f32>(0.0));
    let error = sqrt(spread * weights) / max(weight, 1e-4);
    let far = 1.0 / here.w;
    var past = Past(vec4<f32>(0.0), 0.0);
    if settings.most > 0.0 {
        past = remembered(at.xy, d);
    }
    if past.frames < 1.0 {
        return Cleaned(mean, vec4<f32>(far, 1.0, 0.0, 0.0));
    }
    if weight < UNLIKE {
        return Cleaned(past.light, vec4<f32>(far, past.frames, 0.0, 0.0));
    }
    let room = ERRORS * error + ROUNDING;
    let held = clamp(past.light, mean - room, mean + room);
    let strayed = any(abs(held - past.light) > room);
    let frames = min(select(past.frames, min(past.frames, DOUBTED), strayed) + 1.0, settings.most);
    return Cleaned(mix(held, mean, 1.0 / frames), vec4<f32>(far, frames, 0.0, 0.0));
}

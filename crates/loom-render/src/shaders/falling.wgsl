struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    towards: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
    sky: vec4<f32>,
    inverse: mat4x4<f32>,
    cascades: array<mat4x4<f32>, 3>,
    horizon: vec4<f32>,
    fog: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var cover: texture_depth_2d;
@group(1) @binding(1) var open: texture_2d<f32>;
@group(2) @binding(0) var<uniform> effects: Effects;
@group(2) @binding(1) var sight: texture_2d<f32>;
@group(2) @binding(2) var sight_sampler: sampler;

const TIME_WRAP_SECS: f32 = 4096.0;
const TAU: f32 = 6.2831855;
const PI: f32 = 3.14159265;
const BOX: vec3<f32> = vec3<f32>(34.0, 18.0, 34.0);
const AHEAD: f32 = 15.0;
const FLAKE: u32 = 65536u;
const DROP_SPEED: f32 = 13.0;
const FLAKE_SPEED: f32 = 1.5;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) colour: vec4<f32>,
    @location(2) @interpolate(flat) flake: f32,
}

fn scattered(own: u32, salt: u32) -> vec3<f32> {
    var v = vec3<u32>(own, own ^ 0x9e3779b9u, salt + own * 3u) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v = v ^ (v >> vec3<u32>(16u));
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}

fn sheltered(world: vec3<f32>) -> bool {
    let at = effects.above * vec4<f32>(world, 1.0);
    if max(max(abs(at.x), abs(at.y)), at.z) >= 1.0 {
        return false;
    }
    let size = vec2<f32>(textureDimensions(cover));
    let texel = vec2<i32>(vec2<f32>(0.5 + 0.5 * at.x, 0.5 - 0.5 * at.y) * size);
    return textureLoad(cover, texel, 0) < at.z;
}

// Each falls down a stack of boxes that stands still in the world and starts again at the top of each, so a changing wind bends its way and never makes it jump.
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Out {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vertex];
    let flake = index >= FLAKE;
    let start = scattered(index, 0u);
    let own = scattered(index, 7u);
    let speed = select(DROP_SPEED, FLAKE_SPEED, flake) * mix(0.8, 1.2, own.x);
    let rounds = round(speed * TIME_WRAP_SECS / BOX.y);
    let fallen = fract(start.y + frame.towards.w / TIME_WRAP_SECS * rounds);
    let looks = cross(effects.right.xyz, effects.up.xyz);
    let middle = frame.eye.xyz - looks * AHEAD;
    let carried = effects.carried.xz;
    var at = vec3<f32>(start.x * BOX.x, -fallen * BOX.y, start.z * BOX.z);
    let drift = carried * (fallen * BOX.y / speed);
    at += vec3<f32>(drift.x, 0.0, drift.y);
    if flake {
        let turn = TAU * (own.yz * 3.0 + fallen * floor(own.zy * 4.0 + 3.0));
        at += vec3<f32>(sin(turn.x), 0.0, sin(turn.y)) * 0.3;
    }
    let inside = fract((at - middle) / BOX + 0.5) - 0.5;
    let world = middle + inside * BOX;
    let far = distance(world, frame.eye.xyz);
    let rim = smoothstep(0.5, 0.42, max(abs(inside.x), max(abs(inside.y), abs(inside.z))));
    let shown = rim * smoothstep(select(0.6, 1.5, flake), select(2.0, 5.0, flake), far) * smoothstep(0.0, 0.5, sight_at(world));
    var out: Out;
    if shown <= 0.0 || sheltered(world) {
        out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let to_eye = (frame.eye.xyz - world) / max(far, 1e-3);
    let falls = normalize(vec3<f32>(carried.x, -speed, carried.y));
    let lit = frame.ambient.rgb + frame.sky.rgb * 0.5 + frame.light.rgb * 0.5 / PI;
    if flake {
        let size = mix(0.018, 0.036, own.y);
        let place = world + (effects.right.xyz * corner.x + effects.up.xyz * corner.y) * size;
        out.clip = frame.view_proj * vec4<f32>(place, 1.0);
        out.colour = vec4<f32>(lit * 1.25, 0.92 * shown);
        out.flake = 1.0;
    } else {
        let width = 0.004 + 0.0006 * far;
        let side = normalize(cross(falls, to_eye) + 1e-5) * width;
        let place = world + side * corner.x + falls * corner.y * mix(0.16, 0.3, own.y);
        out.clip = frame.view_proj * vec4<f32>(place, 1.0);
        out.colour = vec4<f32>(lit * 1.1 + 0.02, 0.22 * shown);
        out.flake = 0.0;
    }
    out.corner = corner;
    return out;
}

struct Fallen {
    @location(0) hdr: vec4<f32>,
    @location(1) light: vec4<f32>,
    @location(2) sky: vec4<f32>,
}

@fragment
fn fs_main(o: Out) -> Fallen {
    let round = max(1.0 - dot(o.corner, o.corner), 0.0);
    let streak = (1.0 - o.corner.x * o.corner.x) * (1.0 - o.corner.y * o.corner.y);
    let alpha = o.colour.a * select(streak, smoothstep(0.0, 0.55, round), o.flake > 0.5);
    let colour = o.colour.rgb * alpha;
    let before_sky = textureLoad(open, vec2<i32>(o.clip.xy), 0).r;
    return Fallen(
        vec4<f32>(colour, alpha),
        vec4<f32>(colour * before_sky, alpha),
        vec4<f32>(vec3<f32>(0.0), alpha),
    );
}

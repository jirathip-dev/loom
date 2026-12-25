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
    point_pos: array<vec4<f32>, 16>,
    point_col: array<vec4<f32>, 16>,
    air: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Out {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    var out: Out;
    out.clip = vec4<f32>(x, y, 1.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

const CLOUD_PERIOD: f32 = 16.0;
const TIME_WRAP_SECS: f32 = 4096.0;

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(127.1, 311.7));
    let d = dot(q, q + 34.5);
    return fract(d * (q.x + q.y));
}

fn wrap_cell(cell: vec2<f32>, period: f32) -> vec2<f32> {
    return cell - floor(cell / period) * period;
}

fn vnoise(p: vec2<f32>, period: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(wrap_cell(i, period));
    let b = hash2(wrap_cell(i + vec2<f32>(1.0, 0.0), period));
    let c = hash2(wrap_cell(i + vec2<f32>(0.0, 1.0), period));
    let d = hash2(wrap_cell(i + vec2<f32>(1.0, 1.0), period));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn cloud_fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var amp = 0.52;
    var freq = p;
    var period = CLOUD_PERIOD;
    for (var i = 0; i < 4; i++) {
        v += amp * vnoise(freq, period);
        freq = freq * 2.0 + vec2<f32>(17.25, 9.5);
        period *= 2.0;
        amp *= 0.5;
    }
    return v;
}

const TAU: f32 = 6.2831855;
const STAR_CELLS: f32 = 34.0;

fn star_dice(cell: vec2<i32>, face: u32) -> vec3<u32> {
    var v = vec3<u32>(bitcast<vec2<u32>>(cell), face) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn stars(dir: vec3<f32>, time: f32) -> vec3<f32> {
    let size = abs(dir);
    let most = max(size.x, max(size.y, size.z));
    var flat = dir.xy;
    var face = select(0u, 1u, dir.z > 0.0);
    if size.x == most {
        flat = dir.yz;
        face = select(2u, 3u, dir.x > 0.0);
    } else if size.y == most {
        flat = dir.xz;
        face = select(4u, 5u, dir.y > 0.0);
    }
    let at = flat / most * STAR_CELLS;
    let cell = floor(at);
    let dice = star_dice(vec2<i32>(cell), face);
    let look = unpack2x16unorm(dice.x);
    let shown = look.x;
    if shown < 0.62 {
        return vec3<f32>(0.0);
    }
    let bright = pow((shown - 0.62) / 0.38, 3.0);
    let radius = mix(0.045, 0.095, bright);
    let place = mix(vec2<f32>(0.12), vec2<f32>(0.88), unpack2x16unorm(dice.y));
    let near = 1.0 - smoothstep(0.35, 1.0, distance(at - cell, place) / radius);
    let turns = floor(mix(700.0, 1900.0, unpack2x16unorm(dice.z).x));
    let twinkle = 0.82 + 0.18 * sin(TAU * fract(time / TIME_WRAP_SECS * turns) + shown * 90.0);
    let warm = mix(vec3<f32>(0.72, 0.84, 1.0), vec3<f32>(1.0, 0.9, 0.74), look.y);
    return warm * near * twinkle * mix(0.35, 1.5, bright);
}

const MOON_RADIUS: f32 = 0.061;

fn spot(at: vec2<f32>, middle: vec2<f32>, radius: f32) -> f32 {
    return 1.0 - smoothstep(0.7, 1.0, distance(at, middle) / radius);
}

fn moon(dir: vec3<f32>, to: vec3<f32>, align: f32, strength: f32) -> vec3<f32> {
    let pale = vec3<f32>(1.0, 0.93, 0.76) * strength;
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(to.y) > 0.999);
    let side = normalize(cross(to, helper));
    let at = vec2<f32>(dot(dir, side), dot(dir, cross(side, to))) / MOON_RADIUS;
    var spots = max(spot(at, vec2<f32>(-0.32, 0.3), 0.3), spot(at, vec2<f32>(0.36, -0.12), 0.22));
    spots = max(spots, max(spot(at, vec2<f32>(-0.14, -0.46), 0.17), spot(at, vec2<f32>(0.3, 0.52), 0.12)));
    let disc = 1.0 - smoothstep(0.96, 1.0, length(at));
    let round = 1.0 - 0.22 * dot(at, at) - 0.2 * spots;
    let halo = pow(align, 700.0) * 0.12 + pow(align, 60.0) * 0.05;
    return pale * (disc * step(0.0, dot(dir, to)) * round * 0.85 + halo);
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let fog_density = frame.fog.x;
    let sun_glow = frame.fog.z;
    let cloud_cover = frame.fog.w;
    let night = frame.air.x;
    let is_moon = frame.air.y;
    if fog_density <= 0.0 && sun_glow <= 0.0 && cloud_cover <= 0.0 && night <= 0.0 {
        return vec4<f32>(frame.sky.rgb, 0.0);
    }

    let far_clip = frame.inverse * vec4<f32>(o.ndc, 1.0, 1.0);
    let far_world = far_clip.xyz / max(abs(far_clip.w), 1e-5);
    let dir = normalize(far_world - frame.eye.xyz);
    let sun_len2 = dot(frame.towards.xyz, frame.towards.xyz);
    let sun = select(vec3<f32>(0.0, 1.0, 0.0), frame.towards.xyz * inverseSqrt(sun_len2), sun_len2 > 1e-8);
    let elev = clamp(dir.y, 0.0, 1.0);

    let zenith = frame.sky.rgb;
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    let rayleigh = pow(1.0 - elev, 2.4);
    var col = mix(zenith, horizon, rayleigh);

    let below = clamp(-dir.y * 5.0, 0.0, 1.0);
    col = mix(col, horizon * 0.72, below);

    let align = max(dot(dir, sun), 0.0);
    let mie = pow(align, 7.0) * 0.35 + pow(align, 48.0) * 0.55;
    let disc = smoothstep(0.9986, 0.9994, align) * 2.6 * (1.0 - is_moon);
    let most = max(frame.light.r, max(frame.light.g, frame.light.b));
    let strength = clamp(most, 0.0, 1.0);
    let sun_tint = frame.light.rgb / max(most, 1.0);
    col += sun_tint * (mie + disc) * sun_glow * (1.0 - night);
    if night > 0.0 {
        let covered = smoothstep(0.9979, 0.9982, align) * strength;
        col += stars(dir, frame.towards.w) * smoothstep(0.02, 0.3, dir.y) * night * night * (1.0 - covered);
        col += moon(dir, sun, align, strength) * night * is_moon;
    }

    if cloud_cover > 0.0 && dir.y > 0.03 {
        let time = frame.towards.w;
        let drift = vec2<f32>(
            time * (32.0 / TIME_WRAP_SECS),
            time * (16.0 / TIME_WRAP_SECS),
        );
        let sky_uv = dir.xz / (dir.y + 0.18) * 1.4 + drift;
        let lo = 1.0 - cloud_cover * 0.72;
        let hi = max(lo + 0.08, 0.92);
        let density = smoothstep(lo, hi, cloud_fbm(sky_uv));
        let fade = smoothstep(0.03, 0.24, dir.y);
        let day_white = mix(vec3<f32>(1.08, 1.04, 0.98), horizon * 1.6, night);
        let cloud_lit = mix(horizon * 0.95, day_white, 0.55 + 0.45 * pow(align, 3.0) * strength);
        col = mix(col, cloud_lit, density * fade * 0.62);
    }

    return vec4<f32>(col, 0.0);
}

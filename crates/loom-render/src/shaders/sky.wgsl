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

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let fog_density = frame.fog.x;
    let sun_glow = frame.fog.z;
    let cloud_cover = frame.fog.w;
    if fog_density <= 0.0 && sun_glow <= 0.0 && cloud_cover <= 0.0 {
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
    let disc = smoothstep(0.9986, 0.9994, align) * 2.6;
    let sun_tint = frame.light.rgb / max(max(frame.light.r, frame.light.g), max(frame.light.b, 1.0));
    col += sun_tint * (mie + disc) * sun_glow;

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
        let cloud_lit = mix(horizon * 0.95, vec3<f32>(1.08, 1.04, 0.98), 0.55 + 0.45 * pow(align, 3.0));
        col = mix(col, cloud_lit, density * fade * 0.62);
    }

    return vec4<f32>(col, 0.0);
}

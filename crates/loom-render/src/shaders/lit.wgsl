const PI: f32 = 3.14159265;
const TWO_PI: f32 = 6.28318530718;
const TIME_WRAP_SECS: f32 = 4096.0;
const MAX_WAVE_CYCLES: f32 = 65536.0;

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
}

struct Surface {
    colour_roughness: vec4<f32>,
    sheen_fuzz: vec4<f32>,
    warm_wrap: vec4<f32>,
    cool_tiles: vec4<f32>,
    rim: vec4<f32>,
    terms: vec4<u32>,
    water_deep: vec4<f32>,
    water_foam: vec4<f32>,
}

const WRAP: u32 = 1u;
const HEMISPHERE: u32 = 2u;
const RIM: u32 = 4u;
const TRIPLANAR: u32 = 8u;
const WATER: u32 = 16u;
const BRIGHTEST: f32 = 0.13;
const SPARKLE: f32 = 0.12;
const FINE_SLOPE: f32 = 0.17;
const PBR_SURFACE: u32 = 32u;
const BEND: f32 = 0.35;
const FADE_FROM: f32 = 0.15;
const FADE_TO: f32 = 0.5;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> surface: Surface;
@group(1) @binding(1) var fibre: texture_2d<f32>;
@group(1) @binding(2) var fibre_sampler: sampler;
@group(2) @binding(0) var shadow_map: texture_depth_2d_array;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;
@group(2) @binding(2) var occlusion: texture_2d<f32>;

struct In {
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) place0: vec4<f32>,
    @location(5) place1: vec4<f32>,
    @location(6) place2: vec4<f32>,
    @location(7) place3: vec4<f32>,
    @location(8) tint: vec4<f32>,
    @location(9) life: vec4<f32>,
}

struct Out {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) own: vec3<f32>,
    @location(5) own_normal: vec3<f32>,
}

fn laid(v: In) -> Out {
    let place = mat4x4<f32>(v.place0, v.place1, v.place2, v.place3);
    let at = posed(v.at, v.normal, v.colour.a, v.life);
    let world = place * vec4<f32>(at, 1.0);
    var out: Out;
    out.clip = frame.view_proj * world;
    out.world = world.xyz;
    out.normal = normalize((place * vec4<f32>(v.normal, 0.0)).xyz);
    out.uv = v.uv;
    out.colour = v.colour * v.tint;
    out.own = v.at;
    out.own_normal = v.normal;
    return out;
}

@vertex
fn vs_main(v: In) -> Out {
    return laid(v);
}

fn mapped_normal(n: vec3<f32>, world: vec3<f32>, uv: vec2<f32>, texel: vec3<f32>) -> vec3<f32> {
    let dp1 = dpdx(world);
    let dp2 = dpdy(world);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-12));
    let local = texel * 2.0 - 1.0;
    return normalize(t * scale * local.x + b * scale * local.y + n * local.z);
}

fn ggx(n_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn smith(n_v: f32, n_l: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = n_l * sqrt(n_v * n_v * (1.0 - a2) + a2);
    let gl = n_v * sqrt(n_l * n_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn charlie(n_h: f32, fuzz: f32) -> f32 {
    let inv = 1.0 / max(fuzz, 0.05);
    let sin2 = max(1.0 - n_h * n_h, 0.0);
    return (2.0 + inv) * pow(sin2, inv * 0.5) / (2.0 * PI);
}

fn ashikhmin(n_v: f32, n_l: f32) -> f32 {
    return 1.0 / max(4.0 * (n_l + n_v - n_l * n_v), 1e-5);
}

fn safe_half(v: vec3<f32>, l: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let sum = v + l;
    let len2 = dot(sum, sum);
    return select(fallback, sum * inverseSqrt(len2), len2 > 1e-8);
}

fn safe_sun_dir() -> vec3<f32> {
    let len2 = dot(frame.towards.xyz, frame.towards.xyz);
    return select(vec3<f32>(0.0, 1.0, 0.0), frame.towards.xyz * inverseSqrt(len2), len2 > 1e-8);
}

fn softened(map: texture_depth_2d_array, uv: vec2<f32>, layer: u32, depth: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(map));
    let place = uv * size - 0.5;
    let first = floor(place);
    let part = place - first;
    let low = 2.0 - part;
    let high = 1.0 + part;
    let a = (first - 0.5 + 1.0 / low) / size;
    let b = (first + 1.5 + part / high) / size;
    let near = textureSampleCompareLevel(map, shadow_sampler, a, layer, depth) * low.x
        + textureSampleCompareLevel(map, shadow_sampler, vec2<f32>(b.x, a.y), layer, depth) * high.x;
    let far = textureSampleCompareLevel(map, shadow_sampler, vec2<f32>(a.x, b.y), layer, depth) * low.x
        + textureSampleCompareLevel(map, shadow_sampler, b, layer, depth) * high.x;
    return (near * low.y + far * high.y) / 9.0;
}

fn sunlit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let bias_scale = select(1.0, max(frame.ambient.w, 0.1), frame.ambient.w > 0.0);
    for (var c = 0; c < 3; c++) {
        let offset = n * (0.02 * bias_scale * f32(1 << u32(c)));
        let at = frame.cascades[c] * vec4<f32>(world + offset, 1.0);
        let uv = vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
        if all(uv > vec2<f32>(0.01)) && all(uv < vec2<f32>(0.99)) && at.z > 0.0 && at.z < 1.0 {
            return softened(shadow_map, uv, u32(c), at.z);
        }
    }
    return 1.0;
}

fn shaded(o: Out, reached: bool) -> f32 {
    if !reached {
        return 1.0;
    }
    return sunlit(o.world, normalize(o.normal)) * contact_shade(o.clip.xy);
}

fn on(term: u32) -> bool {
    return (surface.terms.x & term) != 0u;
}

fn local_lights(
    world: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    base: vec3<f32>,
    f0: vec3<f32>,
    alpha: f32,
    metallic: f32,
) -> vec3<f32> {
    let count = min(u32(max(frame.light.w, 0.0) + 0.5), 16u);
    var sum = vec3<f32>(0.0);
    let n_v = max(dot(n, v), 1e-4);
    for (var i = 0u; i < count; i++) {
        let lp = frame.point_pos[i];
        let to_l = lp.xyz - world;
        let dist2 = dot(to_l, to_l);
        let rad = max(lp.w, 0.1);
        let ratio = clamp(dist2 / (rad * rad), 0.0, 1.0);
        let window = (1.0 - ratio * ratio);
        let atten = (window * window) / (1.0 + dist2 * 0.14);
        if atten <= 1e-4 {
            continue;
        }
        let l = to_l * inverseSqrt(max(dist2, 1e-5));
        let n_l = max(dot(n, l), 0.0);
        if n_l <= 0.0 {
            continue;
        }
        let h = safe_half(v, l, n);
        let n_h = max(dot(n, h), 0.0);
        let v_h = clamp(dot(v, h), 0.0, 1.0);
        let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - v_h, 5.0);
        let spec = ggx(n_h, alpha) * smith(n_v, n_l, alpha) * fresnel;
        let diff = base * (1.0 - metallic) / PI * (vec3<f32>(1.0) - fresnel);
        sum += (diff + spec) * frame.point_col[i].rgb * (n_l * atten) * lamp_shade(i, world, n);
    }
    return sum;
}

fn apply_atmosphere(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let density = frame.fog.x;
    if density <= 0.0 {
        return colour;
    }
    let to_pt = world - frame.eye.xyz;
    let dist = length(to_pt);
    let start = frame.fog.y;
    let eff = max(dist - start, 0.0);
    let falloff = frame.horizon.w;
    let h_factor = exp(-max(world.y, 0.0) * falloff);
    let fog_amount = clamp((1.0 - exp(-eff * density * (0.45 + 0.55 * h_factor))), 0.0, 0.72);
    let view_dir = to_pt / max(dist, 1e-4);
    let sun_dir = safe_sun_dir();
    let align = max(dot(view_dir, sun_dir), 0.0);
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    let most = max(frame.light.r, max(frame.light.g, frame.light.b));
    let sun_tint = frame.light.rgb / max(most, 1.0);
    let sun_mix = clamp(pow(align, 5.0) * 0.25 * frame.fog.z, 0.0, 1.0) * clamp(most, 0.0, 1.0);
    let fog_col = mix(horizon, sun_tint * 0.95, sun_mix);
    return mix(colour, fog_col, fog_amount);
}

fn wave_phase(u: f32, rate: f32) -> f32 {
    let capped = clamp(rate, 0.0, MAX_WAVE_CYCLES * (TWO_PI / TIME_WRAP_SECS));
    let cycles = round(capped * (TIME_WRAP_SECS / TWO_PI));
    return fract(u * cycles) * TWO_PI;
}

// The ripples too small to see but in the light's own reflection, which they break into sparkles.
fn finer(at: vec2<f32>, u: f32, speed: f32, away: f32) -> vec3<f32> {
    let slow = dot(at, vec2<f32>(1.7, -2.3)) + wave_phase(u, speed * 1.1);
    let bent = at + 0.16 * vec2<f32>(sin(slow + 2.1 * at.y), cos(slow - 4.0 * at.x));
    let a = dot(bent, vec2<f32>(9.1, 4.3)) + wave_phase(u, speed * 3.7);
    let b = dot(bent, vec2<f32>(-5.7, 11.9)) - wave_phase(u, speed * 4.3);
    let c = dot(bent, vec2<f32>(15.3, -10.9)) + wave_phase(u, speed * 5.1);
    let slope = vec2<f32>(cos(a + 1.3 * sin(b)) + cos(c), cos(b + 1.1 * sin(c)) - cos(a));
    let held = slope * FINE_SLOPE / (1.0 + away * away * 0.0003);
    return vec3<f32>(held.x, 0.0, held.y);
}

fn water_surface(o: Out) -> vec4<f32> {
    let u = frame.towards.w / TIME_WRAP_SECS;
    let speed = surface.water_foam.w;
    let k = max(surface.water_deep.w, 0.05);
    let p = o.world.xz * k;

    let d1 = vec2<f32>(0.82, 0.57);
    let d2 = vec2<f32>(-0.54, 0.84);
    let d3 = vec2<f32>(0.31, -0.95);
    let d4 = vec2<f32>(-0.91, -0.41);

    let sp1 = dot(p, d1) * 1.15;
    let sp2 = dot(p, d2) * 1.95;
    let sp3 = dot(p, d3) * 3.40;
    let sp4 = dot(p, d4) * 5.70;

    let ph1 = sp1 + wave_phase(u, speed * 1.35);
    let ph2 = sp2 - wave_phase(u, speed * 1.85);
    let ph3 = sp3 + wave_phase(u, speed * 2.45);
    let ph4 = sp4 - wave_phase(u, speed * 3.05);

    let slope = d1 * (cos(ph1) * 0.052)
        + d2 * (cos(ph2) * 0.042)
        + d3 * (cos(ph3) * 0.028)
        + d4 * (cos(ph4) * 0.016);
    let rough = 1.0 + min(frame.sky.w * 0.15, 2.0);

    let base_n = normalize(o.normal);
    let ring = dappled(o.world);
    let bent = slope * rough + ring;
    let n = normalize(vec3<f32>(base_n.x - bent.x, base_n.y, base_n.z - bent.y));
    let v = normalize(frame.eye.xyz - o.world);
    let l = safe_sun_dir();
    let h = safe_half(v, l, n);
    let n_l = max(dot(n, l), 0.0);
    let n_v = clamp(dot(n, v), 1e-4, 1.0);
    let n_h = max(dot(n, h), 0.0);

    let shallow_factor = clamp(o.colour.a, 0.0, 1.0);
    let bed_tint = mix(vec3<f32>(1.0), vec3<f32>(1.16, 1.08, 0.86), shallow_factor * shallow_factor);
    let body = painted(mix(surface.water_deep.rgb, surface.colour_roughness.rgb, pow(shallow_factor, 0.72)) * bed_tint, o.clip.xy);
    let clarity = surface.rim.w;
    let c1 = sp1 * 1.1 + wave_phase(u, speed * 1.485);
    let c2 = sp2 * 1.2 - wave_phase(u, speed * 2.22);
    let c3 = sp3 * 0.9 + wave_phase(u, speed * 2.205);
    let c4 = sp4 * 0.7 - wave_phase(u, speed * 2.135);
    let caustic_net = sin(c2 + sin(c3)) * sin(c1 - cos(c4));
    let caustic = pow(max(0.5 + 0.5 * caustic_net, 0.0), 3.0) * shallow_factor * clarity * 0.34;

    let refl = reflect(-v, n);
    let sky_t = pow(1.0 - clamp(refl.y, 0.0, 1.0), 2.4);
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    let sky_refl = mix(frame.sky.rgb * 0.55, horizon * 0.85, sky_t);

    let fresnel = 0.03 + 0.76 * pow(1.0 - n_v, 4.4);
    let shade = sunlit(o.world, base_n) * contact_shade(o.clip.xy);
    let sharp_h = max(dot(normalize(n + finer(o.world.xz, u, speed, o.clip.w)), h), 0.0);
    let spec = ggx(sharp_h, 0.055) * smith(n_v, n_l, 0.055) * fresnel * n_l;
    let glint = pow(sharp_h, 240.0) * 1.65;
    let bright = (spec + glint) * SPARKLE;
    let shine = bright / (1.0 + bright / BRIGHTEST) * shade;

    let w2 = sp2 * 0.75 - wave_phase(u, speed * 1.3875);
    let w3 = sp3 * 0.85 + wave_phase(u, speed * 2.0825);
    let w4 = sp4 * 0.45 - wave_phase(u, speed * 1.3725);
    let wave_crest = 0.5 + 0.28 * sin(ph1 + sin(w2)) + 0.22 * sin(w3 + w4);
    let shore_band = smoothstep(0.79, 0.985, shallow_factor + wave_crest * 0.075);
    let ripple_foam = smoothstep(0.91, 0.995, wave_crest) * (0.04 + 0.26 * shallow_factor);
    let foam_mix = clamp(shore_band * 0.82 + ripple_foam, 0.0, 0.90);

    let diffuse = (body + vec3<f32>(caustic)) * (frame.ambient.rgb * 0.72 + frame.light.rgb * (0.26 + 0.74 * n_l) * (0.30 + 0.70 * shade) / PI);
    var local_water = vec3<f32>(0.0);
    if frame.light.w > 0.5 {
        local_water = local_lights(o.world, n, v, body, vec3<f32>(0.04), 0.14, 0.0);
    }
    let shown = in_water(o.clip.xy, o.world, base_n, refl);
    let open = mix(diffuse, sky_refl, fresnel * 0.62);
    var col = mix(open, mix(diffuse, shown.rgb, mirrored_share(fresnel)), shown.a);
    col += frame.light.rgb * shine + local_water + ring_light(ring) * 0.5;
    let foam_lit = surface.water_foam.rgb * (frame.ambient.rgb * 0.88 + frame.light.rgb * (0.35 + 0.65 * shade) / PI);
    col = mix(col, foam_lit, foam_mix);
    return vec4<f32>(veiled(apply_atmosphere(col, o.world), o.world), 1.0);
}

struct Fleece {
    normal: vec3<f32>,
    shade: f32,
}

fn fleece(o: Out) -> Fleece {
    let n = normalize(o.normal);
    var w = pow(abs(normalize(o.own_normal)), vec3<f32>(4.0));
    w = w / max(w.x + w.y + w.z, 1e-4);
    let tiles = surface.cool_tiles.w;
    let ux = o.own.zy * tiles;
    let uy = o.own.xz * tiles;
    let uz = o.own.xy * tiles;
    let x = textureSample(fibre, fibre_sampler, ux);
    let y = textureSample(fibre, fibre_sampler, uy);
    let z = textureSample(fibre, fibre_sampler, uz);
    let bent = mapped_normal(n, o.world, ux, x.rgb) * w.x
        + mapped_normal(n, o.world, uy, y.rgb) * w.y
        + mapped_normal(n, o.world, uz, z.rgb) * w.z;
    var out: Fleece;
    out.normal = normalize(mix(n, normalize(bent), BEND));
    out.shade = x.a * w.x + y.a * w.y + z.a * w.z;
    return out;
}

fn world_triplanar(o: Out, tiles: f32, bump: f32) -> Fleece {
    let n = normalize(o.normal);
    var w = pow(abs(n), vec3<f32>(4.0));
    w = w / max(w.x + w.y + w.z, 1e-4);
    let ux = o.world.zy * tiles;
    let uy = o.world.xz * tiles;
    let uz = o.world.xy * tiles;
    let x = textureSample(fibre, fibre_sampler, ux);
    let y = textureSample(fibre, fibre_sampler, uy);
    let z = textureSample(fibre, fibre_sampler, uz);
    let bent = mapped_normal(n, o.world, ux, x.rgb) * w.x
        + mapped_normal(n, o.world, uy, y.rgb) * w.y
        + mapped_normal(n, o.world, uz, z.rgb) * w.z;
    let bent_len2 = dot(bent, bent);
    let bent_n = select(n, bent * inverseSqrt(bent_len2), bent_len2 > 1e-8);
    let mixed = mix(n, bent_n, clamp(bump, 0.0, 1.0));
    let mixed_len2 = dot(mixed, mixed);
    var out: Fleece;
    out.normal = select(n, mixed * inverseSqrt(mixed_len2), mixed_len2 > 1e-8);
    out.shade = x.a * w.x + y.a * w.y + z.a * w.z;
    return out;
}

fn pbr_surface(o: Out) -> vec4<f32> {
    let tiles = surface.water_foam.x;
    let bump = surface.water_foam.y;
    var n = normalize(o.normal);
    var detail_shade = 1.0;
    if tiles > 0.0 {
        let sampled = world_triplanar(o, tiles, bump);
        n = sampled.normal;
        detail_shade = sampled.shade;
    } else {
        let texel = textureSample(fibre, fibre_sampler, o.uv);
        let mapped = mapped_normal(n, o.world, o.uv, texel.rgb);
        let mixed = mix(n, mapped, clamp(bump, 0.0, 1.0));
        let mixed_len2 = dot(mixed, mixed);
        n = select(n, mixed * inverseSqrt(mixed_len2), mixed_len2 > 1e-8);
        detail_shade = texel.a;
    }
    let paint = painted(surface.colour_roughness.rgb * o.colour.rgb * detail_shade, o.clip.xy);
    let ground = weathered(o.world, normalize(o.normal), n, paint, clamp(surface.colour_roughness.w, 0.0, 1.0));
    n = ground.n;
    let v = normalize(frame.eye.xyz - o.world);
    let l = safe_sun_dir();
    let h = safe_half(v, l, n);
    let n_l = max(dot(n, l), 0.0);
    let n_v = max(dot(n, v), 1e-4);
    let n_h = max(dot(n, h), 0.0);
    let v_h = clamp(dot(v, h), 0.0, 1.0);

    let metallic = clamp(surface.water_deep.w, 0.0, 1.0) * (1.0 - ground.white);
    let base = ground.base;
    let f0 = mix(vec3<f32>(0.04), base, metallic);
    let alpha = max(ground.rough * ground.rough, 0.004);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - v_h, 5.0);
    let specular = ggx(n_h, alpha) * smith(n_v, n_l, alpha) * fresnel;
    let diffuse = base * (1.0 - metallic) / PI * (vec3<f32>(1.0) - fresnel);
    let shade = shaded(o, n_l > 0.0);
    let direct = (diffuse + specular) * frame.light.rgb * (n_l * shade);
    var local = vec3<f32>(0.0);
    if frame.light.w > 0.5 {
        local = local_lights(o.world, n, v, base, f0, alpha, metallic);
    }
    let ao = textureLoad(occlusion, vec2<i32>(o.clip.xy), 0).r;
    var ambient = frame.ambient.rgb;
    if on(HEMISPHERE) {
        ambient *= mix(surface.cool_tiles.rgb, surface.warm_wrap.rgb, hemisphere(n.y));
    }
    let env_spec = mix(vec3<f32>(0.0), base * ambient * 0.9, metallic);
    let emissive = surface.water_deep.rgb * o.colour.rgb;
    let colour = direct + local + (ambient * base * (1.0 - metallic * 0.65) + env_spec) * ao
        + surroundings(n, v, base, f0, ground.rough, metallic) * ao + emissive;
    return vec4<f32>(veiled(apply_atmosphere(pooled(colour, o.clip.xy, o.world, v, ground), o.world), o.world), 1.0);
}

fn plain(o: Out) -> vec4<f32> {
    let texel = textureSample(fibre, fibre_sampler, o.uv);
    let mapped = mapped_normal(normalize(o.normal), o.world, o.uv, texel.rgb);
    let paint = painted(surface.colour_roughness.rgb * o.colour.rgb * texel.a, o.clip.xy);
    let ground = weathered(o.world, normalize(o.normal), mapped, paint, clamp(surface.colour_roughness.w, 0.0, 1.0));
    let n = ground.n;
    let v = normalize(frame.eye.xyz - o.world);
    let l = safe_sun_dir();
    let h = safe_half(v, l, n);
    let n_l = max(dot(n, l), 0.0);
    let n_v = max(dot(n, v), 1e-4);
    let n_h = max(dot(n, h), 0.0);
    let v_h = clamp(dot(v, h), 0.0, 1.0);
    let base = ground.base;
    let alpha = max(ground.rough * ground.rough, 0.002);
    let fresnel = 0.04 + 0.96 * pow(1.0 - v_h, 5.0);
    let specular = ggx(n_h, alpha) * smith(n_v, n_l, alpha) * fresnel;
    let diffuse = base / PI * (1.0 - fresnel);
    let sheen = surface.sheen_fuzz.rgb * (1.0 - ground.white) * charlie(n_h, surface.sheen_fuzz.w) * ashikhmin(n_v, n_l);
    let shade = shaded(o, n_l > 0.0);
    let direct = (diffuse + vec3<f32>(specular) + sheen) * frame.light.rgb * n_l * shade;
    let ao = textureLoad(occlusion, vec2<i32>(o.clip.xy), 0).r;
    var colour = direct + frame.ambient.rgb * base * ao
        + surroundings(n, v, base, vec3<f32>(0.04), ground.rough, 0.0) * ao;
    if frame.light.w > 0.5 {
        colour += local_lights(o.world, n, v, base, vec3<f32>(0.04), alpha, 0.0);
    }
    return vec4<f32>(veiled(apply_atmosphere(pooled(colour, o.clip.xy, o.world, v, ground), o.world), o.world), 1.0);
}

fn stylised(o: Out) -> vec4<f32> {
    let texel = textureSample(fibre, fibre_sampler, o.uv);
    var n = mapped_normal(normalize(o.normal), o.world, o.uv, texel.rgb);
    var fibre_shade = texel.a;
    if on(TRIPLANAR) {
        let fleeced = fleece(o);
        n = fleeced.normal;
        fibre_shade = fleeced.shade * fuzzed(fleeced.shade);
    }
    let paint = painted(surface.colour_roughness.rgb * o.colour.rgb * fibre_shade, o.clip.xy);
    let ground = weathered(o.world, normalize(o.normal), n, paint, clamp(surface.colour_roughness.w, 0.0, 1.0));
    n = ground.n;
    let v = normalize(frame.eye.xyz - o.world);
    let l = safe_sun_dir();
    let h = safe_half(v, l, n);
    let n_l = max(dot(n, l), 0.0);
    let n_v = max(dot(n, v), 1e-4);
    let n_h = max(dot(n, h), 0.0);
    let v_h = clamp(dot(v, h), 0.0, 1.0);
    let base = ground.base;
    let alpha = max(ground.rough * ground.rough, 0.002);
    let fresnel = 0.04 + 0.96 * pow(1.0 - v_h, 5.0);
    let specular = ggx(n_h, alpha) * smith(n_v, n_l, alpha) * fresnel;
    let diffuse = base / PI * (1.0 - fresnel);
    let sheen = surface.sheen_fuzz.rgb * (1.0 - ground.white) * charlie(n_h, surface.sheen_fuzz.w) * ashikhmin(n_v, n_l);
    let facing = dot(normalize(o.normal), l);
    let shade = shaded(o, select(n_l > 0.0, facing > FADE_FROM, on(WRAP)));
    var direct = (diffuse + vec3<f32>(specular) + sheen) * frame.light.rgb * n_l * shade;
    if on(WRAP) {
        let raw = dot(n, l);
        let faded = mix(1.0, shade, smoothstep(FADE_FROM, FADE_TO, facing));
        let lobe = wrap_diffuse(raw, surface.warm_wrap.w);
        direct = (diffuse * lobe + (vec3<f32>(specular) + sheen) * n_l) * frame.light.rgb * faded;
    }
    let ao = textureLoad(occlusion, vec2<i32>(o.clip.xy), 0).r;
    var ambient = frame.ambient.rgb;
    if on(HEMISPHERE) {
        ambient *= mix(surface.cool_tiles.rgb, surface.warm_wrap.rgb, hemisphere(n.y));
    }
    var colour = direct + ambient * base * ao
        + surroundings(n, v, base, vec3<f32>(0.04), ground.rough, 0.0) * ao;
    if frame.light.w > 0.5 {
        colour += local_lights(o.world, n, v, base, vec3<f32>(0.04), alpha, 0.0);
    }
    if on(RIM) {
        colour += mix(base, surface.rim.rgb, 0.5) * rim(dot(n, v)) * surface.rim.w * ambient * ao;
    }
    return vec4<f32>(veiled(apply_atmosphere(pooled(colour, o.clip.xy, o.world, v, ground), o.world), o.world), 1.0);
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    if on(WATER) {
        return water_surface(o);
    }
    if on(PBR_SURFACE) {
        return pbr_surface(o);
    }
    if surface.terms.x == 0u {
        return plain(o);
    }
    return stylised(o);
}

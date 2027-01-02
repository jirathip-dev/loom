const FLESH: u32 = 64u;
const HAIR: u32 = 128u;
// The share of the highlight in the tight lobe, the oil over the pores, for one unit of `oil`.
const SLICK: f32 = 0.45;
const WET_ROUGH: f32 = 0.16;
// A coarse pattern under the pores, so that no tile shows.
const COARSE: f32 = 0.31;
// The tilt of a hair's scales, which parts its two highlights.
const SCALES: f32 = 0.11;
// The radius in metres of the largest round body whose own far side does not cut off the light that goes round it.
const ROUND: f32 = 1.0;
// How thick in metres a part that light shines through is at most. What is farther towards the light blocks it.
const THICKEST: f32 = 0.04;

struct Living {
    soft: vec3<f32>,
    fine: vec3<f32>,
    v: vec3<f32>,
    base: vec3<f32>,
    scatter: vec3<f32>,
    f0: f32,
    rough: f32,
    oil: f32,
    thin: f32,
    open: f32,
}

// Red light travels farthest under skin, so each channel passes the edge of the light by its own `scatter`. Its fall is squared there, which keeps the light it adds small.
fn bled(n_l: f32, scatter: vec3<f32>) -> vec3<f32> {
    let lobe = clamp((vec3<f32>(n_l) + scatter) / (1.0 + scatter), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(lobe, 1.0 + scatter);
}

fn skin_gloss(s: Living, l: vec3<f32>) -> f32 {
    let h = safe_half(s.v, l, s.fine);
    let n_l = max(dot(s.fine, l), 0.0);
    let n_v = max(dot(s.fine, s.v), 1e-4);
    let n_h = max(dot(s.fine, h), 0.0);
    let fresnel = s.f0 + (1.0 - s.f0) * pow(1.0 - clamp(dot(s.v, h), 0.0, 1.0), 5.0);
    let broad = max(s.rough * s.rough, 0.002);
    let tight = max(broad * 0.36, 0.002);
    let one = ggx(n_h, broad) * smith(n_v, n_l, broad);
    let two = ggx(n_h, tight) * smith(n_v, n_l, tight);
    return mix(one, two, clamp(s.oil * SLICK, 0.0, 1.0)) * fresnel * n_l;
}

// `shade` is how much of the light reaches the skin, and `beyond` how much reaches the far side of a thin part.
fn skin_light(s: Living, l: vec3<f32>, light: vec3<f32>, shade: f32, beyond: f32) -> vec3<f32> {
    let scatter = s.scatter;
    // The pores shade green and blue light more than red, which has left them behind.
    let round = bled(dot(s.soft, l), scatter);
    let fine = bled(dot(s.fine, l), scatter);
    let lobe = mix(fine, round, clamp(scatter * 2.0, vec3<f32>(0.0), vec3<f32>(1.0)));
    let edge = mix(vec3<f32>(shade), vec3<f32>(sqrt(shade)), clamp(scatter * 1.5, vec3<f32>(0.0), vec3<f32>(1.0)));
    let through = behind_thin(s, l) * scatter * vec3<f32>(1.0, 0.42, 0.3) * (0.4 + 0.6 * pow(clamp(dot(-s.v, l), 0.0, 1.0), 3.0));
    return light * (s.base / PI * (lobe * edge + through * 1.8 * beyond) + vec3<f32>(skin_gloss(s, l) * shade * s.open));
}

fn behind_thin(s: Living, l: vec3<f32>) -> f32 {
    return clamp(0.35 - dot(s.soft, l), 0.0, 1.0) * s.thin;
}

// How the normal changes over the triangle: for a step `t` on it by `n1 * dot(g1, t) + n2 * dot(g2, t)`.
struct Curve {
    n1: vec3<f32>,
    n2: vec3<f32>,
    g1: vec3<f32>,
    g2: vec3<f32>,
}

fn own_curve(o: Out) -> Curve {
    let dp1 = dpdx(o.world);
    let dp2 = dpdy(o.world);
    let face = cross(dp1, dp2);
    let per_area = 1.0 / max(dot(face, face), 1e-36);
    return Curve(dpdx(o.normal), dpdy(o.normal), cross(dp2, face) * per_area, cross(face, dp1) * per_area);
}

// The radius in metres of the round body that the skin is part of, by how it curves towards the light. Skin that is flat or hollow that way is part of none, and its radius is 0.
fn own_radius(curve: Curve, soft: vec3<f32>, l: vec3<f32>) -> f32 {
    let t = l - soft * dot(soft, l);
    let bend = dot(curve.n1, t) * dot(curve.g1, t) + dot(curve.n2, t) * dot(curve.g2, t);
    let bent = bend / max(dot(t, t), 1e-6);
    return smoothstep(0.5, 0.95, bent * ROUND) / max(bent, 0.5 / ROUND);
}

// Where to look for what blocks the light: as far out as a ray to the light needs to clear the body's own curve where the skin turns from it, and at the skin elsewhere. `near` is 1 over the distance to the light, 0 for the sun.
fn round_body(world: vec3<f32>, soft: vec3<f32>, l: vec3<f32>, near: f32, curve: Curve) -> vec3<f32> {
    let past = clamp(dot(soft, l), -1.0, 0.0);
    let radius = own_radius(curve, soft, l);
    let k = radius * near;
    let ahead = 1.0 + 2.0 * k * past;
    // The cosine of the angle at the body's middle between this place and the last one that the light reaches.
    let beyond = (k * (k + past) + sqrt((1.0 - past * past) * max(ahead, 0.0))) / max(ahead + k * k, 1e-6);
    return world + soft * (radius * (1.0 / clamp(beyond, 0.55, 1.0) - 1.0));
}

fn lamp_fall(i: u32, world: vec3<f32>) -> vec4<f32> {
    let lamp = frame.point_pos[i];
    let to = lamp.xyz - world;
    let dist2 = dot(to, to);
    let reach = max(lamp.w, 0.1);
    let ratio = clamp(dist2 / (reach * reach), 0.0, 1.0);
    let window = 1.0 - ratio * ratio;
    return vec4<f32>(to * inverseSqrt(max(dist2, 1e-5)), window * window / (1.0 + dist2 * 0.14));
}

fn flesh(o: Out) -> vec4<f32> {
    let soft = normalize(o.normal);
    let pores = max(o.uv.y, 0.0) * surface.warm_wrap.w;
    let tiles = surface.cool_tiles.w;
    let close = own_triplanar(o, tiles);
    let coarse = own_triplanar(o, tiles * COARSE);
    let bump = normalize(mix(soft, normalize(close.normal + coarse.normal * 0.6), clamp(pores, 0.0, 1.0)));
    let pitted = mix(1.0, close.shade * mix(1.0, coarse.shade, 0.25), clamp(pores, 0.0, 1.0));
    let wet = clamp(-o.uv.y, 0.0, 1.0);
    let own_rough = surface.colour_roughness.w;
    let painted_skin = painted(surface.colour_roughness.rgb * o.colour.rgb * mix(1.0, pitted, 0.28), o.clip.xy);
    let ground = weathered(o.world, soft, bump, painted_skin, mix(own_rough, min(own_rough, WET_ROUGH), wet));
    let bare = 1.0 - ground.white;
    var s: Living;
    s.soft = soft;
    s.fine = ground.n;
    s.v = normalize(frame.eye.xyz - o.world);
    s.base = ground.base;
    s.rough = clamp(ground.rough + (1.0 - pitted) * 0.35, 0.05, 1.0);
    // Snow that lies on skin is snow: no light goes into it or through it, and it has no oil.
    s.scatter = surface.sheen_fuzz.rgb * bare;
    s.f0 = mix(0.04, 0.028, bare);
    s.oil = surface.sheen_fuzz.w * pitted * bare;
    s.thin = clamp(o.uv.x, 0.0, 1.0) * bare;
    // A hole such as a nostril has no highlight in it, though no shadow map is fine enough to say so.
    let ao = textureLoad(occlusion, vec2<i32>(o.clip.xy), 0).r;
    s.open = smoothstep(0.25, 0.75, ao);
    let l = safe_sun_dir();
    let facing = dot(soft, l);
    let curve = own_curve(o);
    // On the far side a ray from the skin only meets the body itself.
    let direct = smoothstep(0.0, FADE_FROM, facing);
    let reached = sunlit_past(o.clip.xy, round_body(o.world, soft, l, 0.0, curve), soft, direct);
    var beyond = 0.0;
    if behind_thin(s, l) > 0.0 {
        beyond = sunlit_past(o.clip.xy, o.world + l * THICKEST, l, 0.0);
    }
    var colour = skin_light(s, l, frame.light.rgb, reached, beyond);
    let count = min(u32(max(frame.light.w, 0.0) + 0.5), 16u);
    for (var i = 0u; i < count; i++) {
        let fall = lamp_fall(i, o.world);
        if fall.w > 1e-4 {
            let to = fall.xyz;
            let far = max(distance(frame.point_pos[i].xyz, o.world), 1e-3);
            let reach = lamp_shade(i, round_body(o.world, soft, to, 1.0 / far, curve), soft);
            var shone = 0.0;
            if behind_thin(s, to) > 0.0 {
                shone = lamp_shade(i, o.world + to * min(THICKEST, 0.5 * far), to);
            }
            colour += skin_light(s, to, frame.point_col[i].rgb * fall.w, reach, shone);
        }
    }
    // Light that bounces in a fold of skin comes out redder, never grey.
    let fold = pow(vec3<f32>(ao), vec3<f32>(1.0) - clamp(s.scatter, vec3<f32>(0.0), vec3<f32>(0.8)));
    colour += (frame.ambient.rgb * s.base + surroundings(s.fine, s.v, s.base, vec3<f32>(s.f0), s.rough, 0.0)) * fold;
    return vec4<f32>(veiled(apply_atmosphere(pooled(colour, o.clip.xy, o.world, s.v, ground), o.world), o.world), 1.0);
}

// The way from root to tip: how `uv.y` climbs over the strip's own plane, which is the same from both of its sides.
fn along_strand(o: Out, n: vec3<f32>) -> vec3<f32> {
    let dp1 = dpdx(o.world);
    let dp2 = dpdy(o.world);
    let face = cross(dp1, dp2);
    let wide = dot(face, face);
    let plane = select(n, face * inverseSqrt(wide), wide > 1e-36);
    let along = cross(dp2, plane) * dpdx(o.uv.y) + cross(plane, dp1) * dpdy(o.uv.y);
    let size = dot(along, along);
    return select(normalize(cross(n, vec3<f32>(0.0, 0.0, 1.0)) + 1e-4), along * inverseSqrt(size), size > 1e-20);
}

fn glint(t_h: f32, rough: f32) -> f32 {
    let wide = max(rough * rough, 0.02);
    return exp(-t_h * t_h / (2.0 * wide * wide)) / (wide * 2.5066283);
}

fn hair_light(ground: Ground, t: vec3<f32>, v: vec3<f32>, l: vec3<f32>, light: vec3<f32>, shade: f32) -> vec3<f32> {
    let t_l = clamp(dot(t, l), -1.0, 1.0);
    let t_v = clamp(dot(t, v), -1.0, 1.0);
    let half_angle = 0.5 * (asin(t_l) + asin(t_v));
    let base = ground.base;
    let rough = ground.rough;
    let round = clamp(dot(ground.n, l) * 0.6 + 0.4, 0.0, 1.0);
    let first = glint(sin(half_angle + SCALES), rough) * (0.046 + 0.954 * pow(1.0 - sqrt(max(1.0 - t_v * t_v, 0.0)) * clamp(dot(v, l) * 0.5 + 0.5, 0.0, 1.0), 5.0));
    let second = glint(sin(half_angle - SCALES * 1.5), rough * 1.5);
    let diffuse = base / PI * sqrt(max(1.0 - t_l * t_l, 0.0)) * round;
    let back = base * pow(clamp(dot(-v, l), 0.0, 1.0), 6.0) * 0.5;
    let shine = vec3<f32>(first) + sqrt(max(base, vec3<f32>(0.0))) * second * 0.12;
    let strands = diffuse + back + shine * surface.sheen_fuzz.w * round * 0.25;
    return light * mix(strands, base / PI * max(dot(ground.n, l), 0.0), ground.white) * shade;
}

fn hair(o: Out) -> vec4<f32> {
    let n = normalize(o.normal);
    let t = along_strand(o, n);
    let v = normalize(frame.eye.xyz - o.world);
    let paint = painted(surface.colour_roughness.rgb * o.colour.rgb, o.clip.xy);
    let ground = weathered(o.world, n, n, paint, surface.colour_roughness.w);
    let l = safe_sun_dir();
    var colour = hair_light(ground, t, v, l, frame.light.rgb, shaded(o, true));
    let count = min(u32(max(frame.light.w, 0.0) + 0.5), 16u);
    for (var i = 0u; i < count; i++) {
        let fall = lamp_fall(i, o.world);
        if fall.w > 1e-4 {
            colour += hair_light(ground, t, v, fall.xyz, frame.point_col[i].rgb * fall.w, lamp_shade(i, o.world, n));
        }
    }
    let ao = textureLoad(occlusion, vec2<i32>(o.clip.xy), 0).r;
    // Deep between the strands little of the sky is left.
    let root = mix(mix(0.35, 1.0, smoothstep(0.0, 0.7, o.uv.y)), 1.0, ground.white);
    let around = surroundings(ground.n, v, ground.base, vec3<f32>(0.0), 1.0, 0.0) * mix(0.6, 1.0, ground.white);
    colour = (colour + (frame.ambient.rgb * ground.base + around) * ao) * root;
    return vec4<f32>(veiled(apply_atmosphere(pooled(colour, o.clip.xy, o.world, v, ground), o.world), o.world), 1.0);
}

fn own_triplanar(o: Out, tiles: f32) -> Fleece {
    let n = normalize(o.normal);
    var w = pow(abs(normalize(o.own_normal)), vec3<f32>(4.0));
    w = w / max(w.x + w.y + w.z, 1e-4);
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
    let size = dot(bent, bent);
    out.normal = select(n, bent * inverseSqrt(size), size > 1e-8);
    out.shade = x.a * w.x + y.a * w.y + z.a * w.z;
    return out;
}

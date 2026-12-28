enable wgpu_ray_query;

struct View {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    ahead: vec4<f32>,
    key_at: vec4<f32>,
    key: vec4<f32>,
    fill: vec4<f32>,
    size: vec4<u32>,
    wool: vec4<u32>,
    ball: array<vec4<f32>, 2>,
    skin: array<vec4<f32>, 2>,
    nose: array<vec4<f32>, 2>,
    nose_shape: vec4<f32>,
    fibre: vec4<f32>,
    sun: vec4<f32>,
    sunlight: vec4<f32>,
    pane: vec4<f32>,
    pane_light: vec4<f32>,
}

struct Hit { t: f32, kind: u32, normal: vec3<f32>, at: u32, ball: u32 }

const FIBRE: u32 = 1u;
const WALL: u32 = 2u;
const SKIN: u32 = 3u;
const NOSE: u32 = 4u;
const FAR: f32 = 1e6;
const PI: f32 = 3.14159265;
const BOUNCES: u32 = 96u;
const FACES: u32 = 6u;

@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<uniform> view: View;
@group(0) @binding(2) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> colours: array<u32>;
@group(0) @binding(4) var<storage, read_write> film: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> rays: array<u32>;
@group(0) @binding(6) var<storage, read_write> kept: array<vec4<f32>>;

var<private> place: vec3<u32>;
var<private> draw: u32;
var<private> asked: u32;
var<private> most: f32;

fn chance() -> vec4<f32> {
    var v = vec4<u32>(place, draw ^ view.size.w) * 1664525u + 1013904223u;
    draw += 1u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v ^= v >> vec4<u32>(16u);
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return vec4<f32>(v >> vec4<u32>(8u)) / 16777216.0;
}

fn first(ball: u32, piece: u32) -> u32 {
    let fibre = piece / view.wool.x;
    return select(0u, view.wool.y, ball == 1u) + fibre * (view.wool.x + 1u) + piece % view.wool.x;
}

fn settle(o: vec3<f32>, d: vec3<f32>, t: f32, hit: ptr<function, Hit>) {
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(2u, 0xffu, t * 0.999999, t * 1.000001, o, d));
    while rayQueryProceed(&query) {
        let near = rayQueryGetCandidateIntersection(&query);
        if near.t != t { continue; }
        let at = near.primitive_index / FACES;
        if near.instance_custom_data < (*hit).ball || (near.instance_custom_data == (*hit).ball && at < (*hit).at) {
            (*hit).ball = near.instance_custom_data;
            (*hit).at = at;
        }
    }
}

fn search(o: vec3<f32>, d: vec3<f32>, least: f32, most: f32, any: bool, hit: ptr<function, Hit>) -> bool {
    if least > most { return false; }
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(select(0u, 4u, any), 0xffu, least, most, o, d));
    while rayQueryProceed(&query) {}
    let got = rayQueryGetCommittedIntersection(&query);
    if got.kind == 0u { return false; }
    (*hit).t = got.t;
    (*hit).kind = FIBRE;
    (*hit).ball = got.instance_custom_data;
    (*hit).at = got.primitive_index / FACES;
    if !any { settle(o, d, got.t, hit); }
    return true;
}

fn solids(o: vec3<f32>, d: vec3<f32>, any: bool, most: f32) -> Hit {
    var hit = Hit(most, 0u, vec3<f32>(0.0), 0u, 0u);
    if d.z < 0.0 {
        let t = (view.eye.w - o.z) / d.z;
        if t > 1e-4 && t < hit.t { hit = Hit(t, WALL, vec3<f32>(0.0, 0.0, 1.0), 0u, 0u); }
    }
    for (var i = 0u; i < 2u; i++) {
        let c = o - view.ball[i].xyz;
        let b = dot(c, d);
        let e = c - d * b;
        let q = view.ball[i].w * view.ball[i].w - dot(e, e);
        if q > 0.0 {
            let t = -b - sqrt(q);
            if t > 1e-5 && t < hit.t { hit = Hit(t, SKIN, normalize(c + d * t), 0u, i); }
        }
        let s = 1.0 / view.nose_shape.xyz;
        let co = (o - view.nose[i].xyz) * s;
        let cd = d * s;
        let k = dot(cd, cd);
        let kb = dot(co, cd) / k;
        let ke = co - cd * kb;
        let kq = (1.0 - dot(ke, ke)) / k;
        if kq > 0.0 {
            let t = -kb - sqrt(kq);
            if t > 1e-5 && t < hit.t { hit = Hit(t, NOSE, normalize((co + cd * t) * s), 0u, i); }
        }
    }
    return hit;
}

fn meet(o: vec3<f32>, d: vec3<f32>, least: f32) -> Hit {
    var hit = solids(o, d, false, FAR);
    var wool = hit;
    if search(o, d, least, min(hit.t, 100.0), false, &wool) { return wool; }
    return hit;
}

fn shut(o: vec3<f32>, d: vec3<f32>, least: f32, most: f32) -> bool {
    if solids(o, d, true, most).kind != 0u { return true; }
    var none = Hit(0.0, 0u, vec3<f32>(0.0), 0u, 0u);
    return search(o, d, least, most, true, &none);
}

fn sky(d: vec3<f32>) -> vec3<f32> {
    let soft = pow(max(dot(d, normalize(vec3<f32>(0.25, 0.75, 0.6))), 0.0), 2.0);
    let floor = max(-d.y, 0.0);
    return view.fill.rgb * (0.45 + 1.6 * soft) + vec3<f32>(0.42, 0.20, 0.085) * floor;
}

fn bars(at: vec2<f32>, soft: f32) -> f32 {
    let edge = 1.0 - smoothstep(vec2<f32>(1.0 - soft), vec2<f32>(1.0 + soft), abs(at));
    let bar = smoothstep(vec2<f32>(0.05 - soft * 0.5), vec2<f32>(0.05 + soft * 0.5), abs(at));
    return edge.x * edge.y * bar.x * bar.y;
}

fn pane_seen(d: vec3<f32>) -> vec3<f32> {
    let c = dot(d, view.pane.xyz);
    if c <= 0.0 { return vec3<f32>(0.0); }
    let f = frame(view.pane.xyz);
    let at = vec2<f32>(dot(d, f[0]), dot(d, f[1])) / (c * view.pane.w);
    return view.pane_light.rgb * bars(at, 0.02);
}

fn pane_from(u: vec2<f32>) -> Key {
    let f = frame(view.pane.xyz);
    let at = (2.0 * u - 1.0) * view.pane.w * 1.02;
    let far2 = 1.0 + dot(at, at);
    let d = (view.pane.xyz + f[0] * at.x + f[1] * at.y) / sqrt(far2);
    let wide = 2.04 * view.pane.w;
    return Key(d, 100.0, pane_seen(d) * wide * wide / (far2 * sqrt(far2)));
}

fn sunlit(p: vec3<f32>) -> vec3<f32> {
    let back = (view.eye.w - p.z) / view.sun.z;
    let q = p.xy + view.sun.xy * back;
    let at = (q - view.sunlight.zw) / vec2<f32>(0.42, 0.55);
    return vec3<f32>(1.0, 0.72, 0.42) * view.sun.w * bars(at, 0.12);
}

fn frame(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat3x3<f32>(vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3<f32>(b, s + n.y * n.y * a, -n.y), n);
}

struct Key { to: vec3<f32>, far: f32, light: vec3<f32> }

fn key_from(p: vec3<f32>, u: vec2<f32>) -> Key {
    let c = view.key_at.xyz - p;
    let far2 = dot(c, c);
    let r2 = view.key_at.w * view.key_at.w;
    let least = sqrt(max(1.0 - r2 / far2, 0.0));
    let z = 1.0 - u.x * (1.0 - least);
    let r = sqrt(max(1.0 - z * z, 0.0));
    let d = frame(c / sqrt(far2)) * vec3<f32>(r * cos(2.0 * PI * u.y), r * sin(2.0 * PI * u.y), z);
    let b = dot(c, d);
    let t = b - sqrt(max(r2 - (far2 - b * b), 0.0));
    return Key(d, t, view.key.rgb * (2.0 * PI * (1.0 - least)));
}

fn fresnel(c: f32, eta: f32) -> f32 {
    let s2 = (1.0 - c * c) / (eta * eta);
    let ct = sqrt(max(1.0 - s2, 0.0));
    let a = (eta * c - ct) / (eta * c + ct);
    let b = (c - eta * ct) / (c + eta * ct);
    return 0.5 * (a * a + b * b);
}

fn bessel(x: f32) -> f32 {
    var sum = 0.0;
    var x2 = 1.0;
    var fact = 1.0;
    var i4 = 1.0;
    for (var i = 0; i < 10; i++) {
        if i > 1 { fact *= f32(i); }
        sum += x2 / (i4 * fact * fact);
        x2 *= x * x;
        i4 *= 4.0;
    }
    return sum;
}

fn log_bessel(x: f32) -> f32 {
    if x > 12.0 { return x + 0.5 * (-log(2.0 * PI) + log(1.0 / x) + 1.0 / (8.0 * x)); }
    return log(bessel(x));
}

fn lengthwise(ci: f32, co: f32, si: f32, so: f32, v: f32) -> f32 {
    let a = ci * co / v;
    let b = si * so / v;
    if v <= 0.1 { return exp(log_bessel(a) - b - 1.0 / v + 0.6931 + log(1.0 / (2.0 * v))); }
    return exp(-b) * bessel(a) / (sinh(1.0 / v) * 2.0 * v);
}

fn logistic(x: f32, s: f32) -> f32 { return 1.0 / (1.0 + exp(-x / s)); }

fn around(phi: f32, s: f32) -> f32 {
    var x = phi - 2.0 * PI * round(phi / (2.0 * PI));
    let e = exp(-abs(x) / s);
    return e / (s * (1.0 + e) * (1.0 + e)) / (logistic(PI, s) - logistic(-PI, s));
}

struct Strand {
    along: vec3<f32>, y: vec3<f32>, z: vec3<f32>,
    so: f32, co: f32, go: f32, gt: f32, phi: f32, s: f32,
    ap0: f32, ap1: vec3<f32>, ap2: vec3<f32>, ap3: vec3<f32>, v: vec4<f32>, pick: vec4<f32>, r: f32, normal: vec3<f32>,
}

const ETA: f32 = 1.55;

fn facing(along: vec3<f32>, wo: vec3<f32>) -> mat3x3<f32> {
    let aside = wo - along * dot(wo, along);
    let far = length(aside);
    var y = frame(along)[0];
    if far > 1e-5 { y = aside / far; }
    y = normalize(y - along * dot(y, along));
    return mat3x3<f32>(along, y, cross(along, y));
}

fn strand(hit: Hit, at: vec3<f32>, wo: vec3<f32>) -> Strand {
    var out: Strand;
    let i = first(hit.ball, hit.at);
    let a = points[i];
    let b = points[i + 1u];
    out.r = 0.5 * (a.w + b.w);
    let axes = facing(normalize(b.xyz - a.xyz), wo);
    out.along = axes[0];
    out.y = axes[1];
    out.z = axes[2];
    let off = clamp(-dot(at - a.xyz, out.z) / out.r, -0.999, 0.999);
    out.so = clamp(dot(wo, out.along), -0.999, 0.999);
    out.co = sqrt(1.0 - out.so * out.so);
    out.phi = 0.0;
    out.normal = out.y * sqrt(1.0 - off * off) - out.z * off;

    let packed = unpack4x8unorm(colours[select(0u, view.wool.z, hit.ball == 1u) + hit.at / view.wool.x]).rgb;
    let share = f32(hit.at % view.wool.x) / f32(view.wool.x);
    let colour = clamp(packed * packed * (1.0 + view.fibre.w * share), vec3<f32>(0.002), vec3<f32>(0.985));
    let bm = view.fibre.x;
    let bn = view.fibre.y;
    let fit = 5.969 - 0.215 * bn + 2.532 * bn * bn - 10.73 * bn * bn * bn + 5.574 * bn * bn * bn * bn + 0.245 * bn * bn * bn * bn * bn;
    let root = log(colour) / fit;
    let sigma = root * root;
    let sin_t = out.so / ETA;
    let cos_t = sqrt(1.0 - sin_t * sin_t);
    let etap = sqrt(ETA * ETA - out.so * out.so) / out.co;
    let sin_gt = off / etap;
    out.go = asin(off);
    out.gt = asin(clamp(sin_gt, -1.0, 1.0));
    let through = exp(-sigma * (2.0 * cos(out.gt) / cos_t));
    let f = fresnel(out.co * sqrt(1.0 - off * off), ETA);
    out.ap0 = f;
    out.ap1 = (1.0 - f) * (1.0 - f) * through;
    out.ap2 = out.ap1 * through * f;
    out.ap3 = out.ap2 * f * through / (1.0 - through * f);
    let v = 0.726 * bm + 0.812 * bm * bm + 3.194 * pow(bm, 20.0);
    out.v = vec4<f32>(v * v, 0.25 * v * v, 4.0 * v * v, 4.0 * v * v);
    out.s = 0.626657 * (0.265 * bn + 1.194 * bn * bn + 5.372 * pow(bn, 22.0));
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    out.pick = vec4<f32>(out.ap0, dot(out.ap1, luma), dot(out.ap2, luma), dot(out.ap3, luma));
    out.pick /= out.pick.x + out.pick.y + out.pick.z + out.pick.w;
    return out;
}

fn bent(gt: f32, go: f32, k: f32) -> f32 {
    return 2.0 * k * gt - 2.0 * go + k * PI;
}

fn answer(own: Strand, wi: vec3<f32>) -> vec4<f32> {
    let si = clamp(dot(wi, own.along), -0.9999, 0.9999);
    let ci = sqrt(1.0 - si * si);
    let phi = atan2(dot(wi, own.z), dot(wi, own.y));
    let a = lengthwise(ci, own.co, si, own.so, own.v.x) * around(phi - bent(own.gt, own.go, 0.0), own.s);
    let b = lengthwise(ci, own.co, si, own.so, own.v.y) * around(phi - bent(own.gt, own.go, 1.0), own.s);
    let wide = lengthwise(ci, own.co, si, own.so, own.v.z);
    let c = wide * around(phi - bent(own.gt, own.go, 2.0), own.s);
    let d = wide * 0.5 / PI;
    let light = vec3<f32>(own.ap0 * a) + own.ap1 * b + own.ap2 * c + own.ap3 * d;
    return vec4<f32>(light, dot(own.pick, vec4<f32>(a, b, c, d)));
}

fn onward(own: Strand, u: vec4<f32>) -> vec3<f32> {
    let steps = vec3<f32>(own.pick.x, own.pick.x + own.pick.y, own.pick.x + own.pick.y + own.pick.z);
    let p = select(select(select(3.0, 2.0, u.x < steps.z), 1.0, u.x < steps.y), 0.0, u.x < steps.x);
    let v = select(select(own.v.z, own.v.y, p == 1.0), own.v.x, p == 0.0);
    let c = 1.0 + v * log(max(u.y, 1e-5) + (1.0 - u.y) * exp(-2.0 / v));
    let s = sqrt(max(1.0 - c * c, 0.0));
    let si = clamp(-c * own.so + s * cos(2.0 * PI * u.z) * own.co, -0.9999, 0.9999);
    let ci = sqrt(1.0 - si * si);
    let k = logistic(PI, own.s) - logistic(-PI, own.s);
    let x = -own.s * log(1.0 / clamp(u.w * k + logistic(-PI, own.s), 1e-6, 0.999999) - 1.0);
    let phi = select(bent(own.gt, own.go, p) + clamp(x, -PI, PI), 2.0 * PI * u.w, p == 3.0);
    return own.along * si + ci * (own.y * cos(phi) + own.z * sin(phi));
}

fn leave(own: Strand, d: vec3<f32>) -> f32 {
    let r = own.r;
    let s = dot(d, own.along);
    let into = -dot(d, own.normal);
    return 0.05 * r + select(0.0, 2.1 * r * into / max(1.0 - s * s, 0.02), into > 0.0) * view.fibre.z;
}

fn hemisphere(n: vec3<f32>, u: vec2<f32>) -> vec3<f32> {
    let r = sqrt(u.x);
    return frame(n) * vec3<f32>(r * cos(2.0 * PI * u.y), r * sin(2.0 * PI * u.y), sqrt(1.0 - u.x));
}

var<private> gloss: f32;

fn shine(n: vec3<f32>, wo: vec3<f32>, wi: vec3<f32>, base: vec3<f32>) -> vec4<f32> {
    let ci = dot(n, wi);
    let co = max(dot(n, wo), 1e-4);
    if ci <= 0.0 { return vec4<f32>(0.0); }
    let h = normalize(wo + wi);
    let ch = max(dot(n, h), 0.0);
    let k = ch * ch * (gloss - 1.0) + 1.0;
    let d = gloss / (PI * k * k);
    let f = fresnel(max(dot(wo, h), 0.0), 1.5);
    let g = 2.0 * ci * co / (co * sqrt(gloss + (1.0 - gloss) * ci * ci) + ci * sqrt(gloss + (1.0 - gloss) * co * co));
    let spec = f * d * g / (4.0 * co);
    let pdf = 0.5 * ci / PI + 0.5 * d * ch / (4.0 * max(dot(wo, h), 1e-4));
    return vec4<f32>(base * (1.0 - f) * ci / PI + spec, pdf);
}

fn held(light: vec3<f32>, bounce: u32) -> vec3<f32> {
    if bounce == 0u { return light; }
    return light * min(1.0, most / max(max(light.x, max(light.y, light.z)), 1e-6));
}

fn mirror(n: vec3<f32>, wo: vec3<f32>, wi: vec3<f32>) -> vec2<f32> {
    let none = shine(n, wo, wi, vec3<f32>(0.0));
    let pdf = 2.0 * (none.w - 0.5 * max(dot(n, wi), 0.0) / PI);
    return vec2<f32>(none.x, pdf);
}

fn spared(chance: f32, share: ptr<function, vec3<f32>>, gleam: ptr<function, vec3<f32>>) -> bool {
    let keep = min(max((*share).x, max((*share).y, (*share).z)), 0.95);
    if chance >= keep { return false; }
    *share /= keep;
    *gleam /= keep;
    return true;
}

fn path(start: vec3<f32>, along: vec3<f32>, cell: u32) {
    var o = start;
    var d = along;
    var least = 0.0;
    var gleam = vec3<f32>(0.0);
    var share = vec3<f32>(1.0);
    var sum = vec3<f32>(0.0);
    for (var bounce = 0u; bounce < BOUNCES; bounce++) {
        let hit = meet(o, d, least);
        if hit.kind == 0u { sum += held(share * sky(d) + gleam * pane_seen(d), bounce); kept[cell] = vec4<f32>(sum, f32(asked)); break; }
        gleam = vec3<f32>(0.0);
        if bounce == 0u { most = view.fill.w * select(1.0, 0.03, hit.kind == WALL); }
        gloss = select(0.25, 0.004, bounce == 0u);
        let at = o + d * hit.t;
        let a = chance();
        let b = chance();
        var key = key_from(at, a.xy);
        if a.w < 0.5 { key = pane_from(a.xy); }
        key.light *= 2.0;
        let beam = sunlit(at);
        var light = vec3<f32>(0.0);
        if hit.kind == FIBRE {
            let own = strand(hit, at, -d);
            let gives = answer(own, key.to).rgb;
            if max(gives.x, max(gives.y, gives.z)) > 1e-6 && !shut(at, key.to, leave(own, key.to), key.far) {
                light = gives * key.light;
            }
            if max(beam.x, beam.y) > 0.0 && !shut(at, view.sun.xyz, leave(own, view.sun.xyz), 100.0) {
                light += answer(own, view.sun.xyz).rgb * beam;
            }
            let next = onward(own, b);
            let f = answer(own, next);
            sum += held(share * light, bounce);
            kept[cell] = vec4<f32>(sum, f32(asked));
            if f.w <= 0.0 { break; }
            share *= f.rgb / f.w;
            least = leave(own, next);
            o = at;
            d = next;
        } else {
            let n = hit.normal;
            o = at + n * 2e-5;
            least = 0.0;
            var base = view.skin[hit.ball].rgb;
            if hit.kind == WALL { base = view.right.w * vec3<f32>(0.42, 0.98, 1.12); }
            if hit.kind == NOSE { base = vec3<f32>(0.075, 0.026, 0.015); }
            let facing = dot(n, key.to);
            if facing > 0.0 && !shut(o, key.to, 0.0, key.far) {
                if hit.kind == NOSE {
                    light = shine(n, -d, key.to, base).rgb;
                    if a.w < 0.5 { light -= mirror(n, -d, key.to).x; }
                    light = max(light, vec3<f32>(0.0)) * key.light;
                }
                else { light = base * facing / PI * key.light; }
            }
            let lit = dot(n, view.sun.xyz);
            if lit > 0.0 && max(beam.x, beam.y) > 0.0 && hit.kind != NOSE && !shut(o, view.sun.xyz, 0.0, 100.0) {
                light += base * lit / PI * beam;
            }
            sum += held(share * light, bounce);
            kept[cell] = vec4<f32>(sum, f32(asked));
            if hit.kind == NOSE {
                var next = hemisphere(n, b.xy);
                if b.z < 0.5 {
                    let ch = sqrt((1.0 - b.x) / (1.0 + (gloss - 1.0) * b.x));
                    let sh = sqrt(max(1.0 - ch * ch, 0.0));
                    let h = frame(n) * vec3<f32>(sh * cos(2.0 * PI * b.y), sh * sin(2.0 * PI * b.y), ch);
                    next = reflect(d, h);
                }
                let f = shine(n, -d, next, base);
                if f.w <= 1e-6 { break; }
                if b.z < 0.5 {
                    let m = mirror(n, -d, next);
                    gleam = share * m.x / max(0.5 * m.y, 1e-6);
                }
                share *= f.rgb / f.w;
                d = next;
            } else {
                share *= base;
                d = hemisphere(n, b.xy);
            }
        }
        if bounce > 3u && !spared(a.z, &share, &gleam) { break; }
    }
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= view.size.x || id.y >= view.size.y { return; }
    let cell = id.y * view.size.x + id.x;
    place = vec3<u32>(id.xy, view.size.z);
    let u = chance();
    let size = vec2<f32>(view.size.xy);
    let film_at = (vec2<f32>(id.xy) + u.xy - 0.5 * size) / (0.5 * size.y);
    let look = view.ahead.xyz + (view.right.xyz * film_at.x - view.up.xyz * film_at.y) * view.up.w;
    let r = view.ahead.w * sqrt(u.z);
    let lens = view.right.xyz * (r * cos(2.0 * PI * u.w)) + view.up.xyz * (r * sin(2.0 * PI * u.w));
    let focus = view.eye.xyz + look * view.key.w;
    let eye = view.eye.xyz + lens;
    path(eye, normalize(focus - eye), cell);
    let c = kept[cell].xyz;
    let grey = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    film[cell] += vec4<f32>(c, grey * grey);
    rays[cell] += u32(kept[cell].w);
}

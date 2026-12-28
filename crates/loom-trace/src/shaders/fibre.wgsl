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
    so: f32, co: f32, go: f32, gt: f32, s: f32,
    ap0: f32, ap1: vec3<f32>, ap2: vec3<f32>, ap3: vec3<f32>, v: vec4<f32>, pick: vec4<f32>, r: f32, normal: vec3<f32>, paint: vec3<f32>,
}

const ETA: f32 = 1.55;

fn facing(along: vec3<f32>, wo: vec3<f32>) -> mat3x3<f32> {
    let aside = wo - along * dot(wo, along);
    let far = length(aside);
    var y = frame_of(along)[0];
    if far > 1e-5 { y = aside / far; }
    y = normalize(y - along * dot(y, along));
    return mat3x3<f32>(along, y, cross(along, y));
}

// The way that `packed` in `words.rs` made one number of.
fn way_in(packed: f32) -> vec3<f32> {
    let n = u32(packed);
    return (vec3<f32>(vec3<u32>(n, n >> 8u, n >> 16u) & vec3<u32>(255u)) - 128.0) / 127.0;
}

fn strand(hit: Hit, at: vec3<f32>, wo: vec3<f32>) -> Strand {
    var out: Strand;
    let i = fibre_point(hit.own, hit.piece);
    let a = placed(hit.own, points[i].xyz);
    let b = placed(hit.own, points[i + 1u].xyz);
    out.r = max(0.5 * (points[i].w + points[i + 1u].w) * records[hit.own].tint.w, 1e-7);
    let axes = facing(normalize(b - a), wo);
    out.along = axes[0];
    out.y = axes[1];
    out.z = axes[2];
    let off = clamp(-dot(at - a, out.z) / out.r, -0.999, 0.999);
    out.so = clamp(dot(wo, out.along), -0.999, 0.999);
    out.co = sqrt(1.0 - out.so * out.so);
    out.normal = out.y * sqrt(1.0 - off * off) - out.z * off;

    let look = records[hit.own].look;
    let along = records[hit.own].steps;
    let own = colours[records[hit.own].paint + hit.piece / along];
    let paint = own.rgb * records[hit.own].tint.rgb;
    let share = f32(hit.piece % along) / f32(along);
    let far = share + clamp(dot(at - a, b - a) / max(dot(b - a, b - a), 1e-20), 0.0, 1.0) / f32(along);
    let tipped = 1.0 + (records[hit.own].tip.rgb - 1.0) * far;
    let skin = turned(hit.own, way_in(own.w));
    let shown = marked(paint * (look.x + look.y * share) * tipped, at, skin / max(length(skin), 1e-30), records[hit.own].tip.w);
    let colour = clamp(shown, vec3<f32>(0.002), vec3<f32>(0.985));
    out.paint = colour;
    let bm = look.z;
    let bn = look.w;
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
    return 0.05 * r + select(0.0, 2.1 * r * into / max(1.0 - s * s, 0.02), into > 0.0);
}

struct Face {
    at: vec3<f32>,
    n: vec3<f32>,
    flat: vec3<f32>,
    base: vec3<f32>,
    alpha: f32,
    metal: f32,
    f0: vec3<f32>,
    gloss: f32,
    glow: vec3<f32>,
    sheen: vec4<f32>,
    alphas: f32,
    kind: u32,
    look: vec4<f32>,
    uv: vec2<f32>,
    behind: bool,
}

fn over(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, share: vec2<f32>) -> vec3<f32> {
    return a * (1.0 - share.x - share.y) + b * share.x + c * share.y;
}

fn lifted(p: vec3<f32>, corner: Point) -> vec3<f32> {
    return p - corner.normal * min(dot(p - corner.at, corner.normal), 0.0);
}

fn far_out(p: vec3<f32>) -> f32 {
    return max(abs(p.x), max(abs(p.y), abs(p.z)));
}

// How far off a face a ray must start to miss it: more, the bigger the numbers its place is worked out from.
fn off_by(p: vec3<f32>, widest: vec3<f32>) -> f32 {
    return 2e-5 + 4e-6 * far_out(p) + 2e-7 * far_out(widest);
}

fn face_of(hit: Hit, there: vec3<f32>, wo: vec3<f32>) -> Face {
    let a = point_of(hit.own, hit.piece, 0u);
    let b = point_of(hit.own, hit.piece, 1u);
    let c = point_of(hit.own, hit.piece, 2u);
    var out: Face;
    var smooth_n = over(a.normal, b.normal, c.normal, hit.share);
    let crossed = cross(b.at - a.at, c.at - a.at);
    out.flat = crossed / max(length(crossed), 1e-30);
    out.behind = dot(out.flat, wo) < 0.0;
    if out.behind { out.flat = -out.flat; }
    smooth_n = select(out.flat, normalize(smooth_n), dot(smooth_n, smooth_n) > 1e-12);
    if dot(smooth_n, out.flat) < 0.0 { smooth_n = -smooth_n; }
    let round_at = over(lifted(there, a), lifted(there, b), lifted(there, c), hit.share);
    let bulges = dot(round_at - there, out.flat) > 0.0;
    out.at = select(there, round_at, bulges) + out.flat * off_by(there, max(abs(a.at), max(abs(b.at), abs(c.at))));
    out.n = smooth_n;
    let own = surfaces[records[hit.own].paint];
    let colour = a.colour * (1.0 - hit.share.x - hit.share.y) + b.colour * hit.share.x + c.colour * hit.share.y;
    let laid_on = laid(own, a, b, c, hit.share, out.n, there);
    out.n = laid_on.n;
    out.kind = own.kind.x;
    out.look = own.deep;
    out.uv = a.uv * (1.0 - hit.share.x - hit.share.y) + b.uv * hit.share.x + c.uv * hit.share.y;
    out.alphas = colour.a;
    out.base = own.colour.rgb * colour.rgb * laid_on.shade;
    if out.kind == SOLID { out.base = marked(out.base, there, smooth_n, 0.0); }
    out.sheen = own.sheen;
    out.alpha = own.colour.w * own.colour.w;
    out.metal = clamp(own.glow.w, 0.0, 1.0);
    out.gloss = max(own.more.x, out.metal);
    out.f0 = mix(vec3<f32>(0.04 * own.more.x), out.base, out.metal);
    out.glow = own.glow.rgb * colour.rgb;
    if out.kind == SHEER { out.glow = own.glow.rgb; }
    if out.kind == SOLID { out = weathered(out, there, smooth_n); }
    if out.kind == WATER { out = wetted(out, own, clamp(colour.a, 0.0, 1.0), there); }
    return out;
}

fn ggx(n_h: f32, a2: f32) -> f32 {
    let d = n_h * n_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn smith(n_v: f32, n_l: f32, a2: f32) -> f32 {
    let gv = n_l * sqrt(n_v * n_v * (1.0 - a2) + a2);
    let gl = n_v * sqrt(n_l * n_l * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

// How often a path leaves by the gloss and not by the colour under it.
fn mirrored(own: Face) -> f32 {
    return own.gloss * (0.5 + 0.5 * own.metal);
}

// The sheen of a cloth's loose ends.
fn cloth(sheen: vec4<f32>, n_h: f32, n_v: f32, n_l: f32) -> vec3<f32> {
    if max(sheen.x, max(sheen.y, sheen.z)) <= 0.0 { return vec3<f32>(0.0); }
    let inv = 1.0 / max(sheen.w, 0.05);
    let d = (2.0 + inv) * pow(max(1.0 - n_h * n_h, 0.0), inv * 0.5) / (2.0 * PI);
    return sheen.rgb * d / max(4.0 * (n_l + n_v - n_l * n_v), 1e-5);
}

struct Lobes { whole: vec3<f32>, chance: f32 }

fn lobes(own: Face, a2: f32, wo: vec3<f32>, wi: vec3<f32>) -> Lobes {
    let n_l = dot(own.n, wi);
    if n_l <= 0.0 || dot(own.flat, wi) <= 0.0 { return Lobes(vec3<f32>(0.0), 0.0); }
    let n_v = max(dot(own.n, wo), 1e-4);
    let h = normalize(wo + wi);
    let n_h = max(dot(own.n, h), 0.0);
    let v_h = clamp(dot(wo, h), 0.0, 1.0);
    let f = own.f0 + (vec3<f32>(own.gloss) - own.f0) * pow(1.0 - v_h, 5.0);
    let d = ggx(n_h, a2);
    let shine = f * (d * smith(n_v, n_l, a2) * n_l);
    let fuzz = cloth(own.sheen, n_h, n_v, n_l) * n_l;
    let matte = own.base * (1.0 - own.metal) / PI * (vec3<f32>(1.0) - f) * n_l;
    let mirrors = mirrored(own);
    let chance = (1.0 - mirrors) * n_l / PI + mirrors * d * n_h / (4.0 * max(v_h, 1e-4));
    return Lobes(matte + shine + fuzz, chance);
}

fn leaves(own: Face, a2: f32, wo: vec3<f32>, u: vec4<f32>) -> vec3<f32> {
    if u.z >= mirrored(own) { return hemisphere_of(own.n, u.xy); }
    let ch = sqrt((1.0 - u.x) / (1.0 + (a2 - 1.0) * u.x));
    let h = frame_of(own.n) * vec3<f32>(sqrt(max(1.0 - ch * ch, 0.0)) * round_of(u.y), ch);
    return reflect(-wo, h);
}

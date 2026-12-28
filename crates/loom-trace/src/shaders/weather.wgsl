const LOW: f32 = 0.4;
const CLEAR: f32 = 0.2;
const COVER_BLUR: f32 = 0.1;
const SNOW: vec3<f32> = vec3<f32>(0.60, 0.67, 0.77);
const RING_CELL: f32 = 0.42;
const POOL_MIRRORS: f32 = 0.3;

fn scattered(at: vec2<f32>) -> vec3<f32> {
    var p = fract(at.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.xxy + p.yzz) * p.zyx);
}

fn hills(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let u = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let near = mix(scattered(cell).x, scattered(cell + vec2<f32>(1.0, 0.0)).x, u.x);
    let far = mix(scattered(cell + vec2<f32>(0.0, 1.0)).x, scattered(cell + 1.0).x, u.x);
    return mix(near, far, u.y);
}

// How much of the sky straight above reaches a place that faces `up`: one ray, off to a side by chance, so a roof's edge is as soft as in the draft.
fn open_above(p: vec3<f32>, up: vec3<f32>) -> f32 {
    let faces = smoothstep(-0.5, 0.0, up.y);
    if faces <= 0.0 { return 0.0; }
    let u = chance();
    let aside = COVER_BLUR * sqrt(u.x) * round_of(u.y);
    let lift = (LOW - CLEAR) * smoothstep(0.5, 0.9, up.y);
    let start = p + up * CLEAR + vec3<f32>(aside.x, lift, aside.y);
    return select(faces, 0.0, stops(start, vec3<f32>(0.0, 1.0, 0.0), CASTS_MESH, 0.0, FAR));
}

// The slope of rings that spread from drops of rain, two sheets of them.
fn rings(p: vec3<f32>) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    if view.weather.x <= 0.0 { return slope; }
    for (var sheet = 0; sheet < 2; sheet++) {
        let moved = p.xz / RING_CELL + f32(sheet) * vec2<f32>(7.31, 3.77);
        let cell = floor(moved);
        let own = scattered(cell + f32(sheet) * 91.0);
        let times = floor(mix(3900.0, 5900.0, own.y));
        let turns = view.haze_colour.w / CLOCK * times + own.x;
        let which = floor(turns) - times * floor(turns / times);
        let drop = scattered(cell + vec2<f32>(which * 1.7, which * 0.9 + 13.0));
        if drop.z > view.weather.x * 1.1 { continue; }
        let age = fract(turns);
        let from_drop = moved - cell - mix(vec2<f32>(0.32), vec2<f32>(0.68), drop.xy);
        let far = length(from_drop);
        let edge = far - age * 0.3;
        slope += from_drop / max(far, 1e-3) * (sin(edge * 62.0) * exp(-edge * edge * 320.0) * (1.0 - age) * (1.0 - age));
    }
    let away = distance(p, view.eye.xyz);
    return slope * 0.7 / (1.0 + away * away * 0.0008);
}

// How far snow lies on a place, before what stands above it is asked for.
fn whitened(p: vec3<f32>, up: vec3<f32>, n: vec3<f32>) -> f32 {
    let lying = view.weather.z;
    if lying <= 0.0 { return 0.0; }
    let patches = 0.62 * hills(p.xz * 0.45) + 0.26 * hills(p.xz * 1.3 + 17.0) + 0.12 * hills(p.xz * 4.1 + 5.0);
    let least = 1.28 - lying * (0.62 + 0.31 * lying);
    return smoothstep(least, least + 0.14, 0.75 * up.y + 0.25 * n.y + (patches - 0.5) * 0.5) * min(lying * 8.0, 1.0);
}

// A solid face as rain and snow leave it, by the draft's rules: darker and smoother, pools where it is level, and white.
fn weathered(face: Face, p: vec3<f32>, up: vec3<f32>) -> Face {
    var out = face;
    let wet = view.weather.y;
    var white = whitened(p, up, face.n);
    if wet + white <= 0.0 { return out; }
    let open = open_above(p, up);
    if open <= 0.0 { return out; }
    white *= open;
    let level = smoothstep(0.9, 0.975, up.y) * open * (1.0 - white);
    let sunk = 0.7 * hills(p.xz * 0.8 + 31.0) + 0.3 * hills(p.xz * 2.3 + 11.0);
    let deep = 1.06 - 0.4 * wet;
    let there = level * select(0.0, 1.0, wet > 0.0);
    let pool = smoothstep(deep, deep + 0.025, sunk) * there;
    let bank = smoothstep(deep - 0.1, deep, sunk) * there;
    let soaked = wet * open * (1.0 - white);
    out.base = mix(face.base * ((1.0 - 0.4 * soaked) * (1.0 - 0.3 * bank) * (1.0 - 0.6 * pool)), SNOW, white);
    out.alpha = mix(mix(face.alpha * (1.0 - 0.6 * soaked), 0.02, pool), 0.4, white);
    out.metal *= 1.0 - white;
    out.sheen = vec4<f32>(face.sheen.rgb * (1.0 - white), face.sheen.w);
    out.gloss = max(face.gloss, max(pool, soaked));
    var still = up;
    if pool > 0.0 {
        let ring = rings(p) * pool;
        still = vec3<f32>(-ring.x, 1.0, -ring.y);
    }
    out.n = normalize(mix(mix(face.n, up, 0.65 * white), still, pool));
    out.f0 = mix(mix(vec3<f32>(0.04 * out.gloss), out.base, out.metal), vec3<f32>(POOL_MIRRORS), pool);
    return out;
}

// A drop or a flake in the air: its own light and how much of it is there, none under a roof.
fn fallen(face: Face, at: vec3<f32>) -> vec4<f32> {
    let square = 1.0 - face.uv * face.uv;
    let flake = smoothstep(0.0, 0.55, max(1.0 - dot(face.uv, face.uv), 0.0));
    let alpha = face.alphas * select(square.x * square.y, flake, face.look.x > 0.5);
    if alpha <= 0.0 || stops(at, vec3<f32>(0.0, 1.0, 0.0), CASTS_MESH, 0.0, FAR) { return vec4<f32>(0.0); }
    return vec4<f32>(face.base * alpha, alpha);
}

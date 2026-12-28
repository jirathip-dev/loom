fn texel_at(own: vec4<u32>, x: i32, y: i32, ends: bool) -> vec4<f32> {
    let size = vec2<i32>(own.yz);
    let held = clamp(vec2<i32>(x, y), vec2<i32>(0), size - 1);
    let at = vec2<u32>(select(((vec2<i32>(x, y) % size) + size) % size, held, ends));
    return unpack4x8unorm(texels[own.x + at.y * own.y + at.x]);
}

// A picture between its texels at a place from 0 to 1. Past its edges it either `ends`, its last texel going on, or begins again.
fn between(own: vec4<u32>, uv: vec2<f32>, ends: bool) -> vec4<f32> {
    let at = uv * vec2<f32>(own.yz) - 0.5;
    let first = floor(at);
    let part = at - first;
    let i = vec2<i32>(first);
    let near = mix(texel_at(own, i.x, i.y, ends), texel_at(own, i.x + 1, i.y, ends), part.x);
    let far = mix(texel_at(own, i.x, i.y + 1, ends), texel_at(own, i.x + 1, i.y + 1, ends), part.x);
    return mix(near, far, part.y);
}

fn picture_at(which: u32, uv: vec2<f32>) -> vec4<f32> {
    return between(pictures[which], fract(uv), false);
}

struct Edges { p1: vec3<f32>, p2: vec3<f32> }

fn mapped(n: vec3<f32>, e: Edges, uv1: vec2<f32>, uv2: vec2<f32>, texel: vec3<f32>) -> vec3<f32> {
    let p2 = cross(e.p2, n);
    let p1 = cross(n, e.p1);
    let t = p2 * uv1.x + p1 * uv2.x;
    let b = p2 * uv1.y + p1 * uv2.y;
    let most = max(dot(t, t), dot(b, b));
    if most < 1e-24 { return n; }
    let local = texel * 2.0 - 1.0;
    return normalize((t * local.x + b * local.y) * inverseSqrt(most) + n * local.z);
}

struct Laid { n: vec3<f32>, shade: f32 }

// The picture from three sides, `at` and its edges in the space it lies in.
fn from_sides(which: u32, tiles: f32, at: vec3<f32>, side: vec3<f32>, n: vec3<f32>, e: Edges, own: Edges) -> Laid {
    var w = pow(abs(side), vec3<f32>(4.0));
    w = w / max(w.x + w.y + w.z, 1e-4);
    let x = picture_at(which, at.zy * tiles);
    let y = picture_at(which, at.xz * tiles);
    let z = picture_at(which, at.xy * tiles);
    let bent = mapped(n, e, own.p1.zy, own.p2.zy, x.rgb) * w.x
        + mapped(n, e, own.p1.xz, own.p2.xz, y.rgb) * w.y
        + mapped(n, e, own.p1.xy, own.p2.xy, z.rgb) * w.z;
    return Laid(bent, x.a * w.x + y.a * w.y + z.a * w.z);
}

fn laid(own: Surface, a: Point, b: Point, c: Point, share: vec2<f32>, n: vec3<f32>, at: vec3<f32>) -> Laid {
    let which = own.kind.y;
    if which == NONE { return Laid(n, 1.0); }
    let tiles = own.more.z;
    let e = Edges(c.at - a.at, b.at - a.at);
    var out: Laid;
    if own.kind.z == 1u {
        let there = over(a.rest, b.rest, c.rest, share);
        let side = normalize(over(a.rest_normal, b.rest_normal, c.rest_normal, share));
        out = from_sides(which, tiles, there, side, n, e, Edges(c.rest - a.rest, b.rest - a.rest));
        out.shade *= 0.93 + 0.12 * out.shade;
    } else if own.kind.z == 2u {
        out = from_sides(which, tiles, at, n, n, e, e);
    } else {
        let uv = a.uv * (1.0 - share.x - share.y) + b.uv * share.x + c.uv * share.y;
        let texel = picture_at(which, uv);
        out = Laid(mapped(n, e, c.uv - a.uv, b.uv - a.uv, texel.rgb), texel.a);
    }
    let bent = mix(n, out.n, own.more.y);
    out.n = select(n, normalize(bent), dot(bent, bent) > 1e-8);
    return out;
}

// The marks thrown on a place: their colour, brighter by `lift` among fibres, and how much of what is under them they leave. A place without a normal takes them from every side.
fn marked(base: vec3<f32>, p: vec3<f32>, n: vec3<f32>, lift: f32) -> vec3<f32> {
    var out = base;
    for (var i = 0u; i < view.more.y; i++) {
        let own = decals[i];
        let at = vec4<f32>(p, 1.0);
        let local = vec3<f32>(dot(own.inverse[0], at), dot(own.inverse[1], at), dot(own.inverse[2], at));
        let inside = 1.0 - 2.0 * abs(local);
        if any(inside <= vec3<f32>(0.0)) { continue; }
        let faded = smoothstep(vec3<f32>(0.0), vec3<f32>(max(own.look.x, 1e-3)), inside);
        var texel = vec4<f32>(1.0);
        let which = bitcast<u32>(own.look.y);
        if which != NONE { texel = between(pictures[which], local.xz + 0.5, true); }
        let faces = select(smoothstep(0.15, 0.5, abs(dot(n, own.up.xyz))), 1.0, all(n == vec3<f32>(0.0)));
        let alpha = own.colour.a * texel.a * faded.x * faded.y * faded.z * faces;
        let paint = own.colour.rgb * texel.rgb;
        out = mix(out, paint + lift * paint * max(1.0 - paint, vec3<f32>(0.0)), alpha);
    }
    return out;
}

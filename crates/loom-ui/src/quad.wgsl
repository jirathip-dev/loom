struct Screen {
    size: vec2<f32>,
    srgb: f32,
    pad: f32,
}

struct Quad {
    @location(0) rect: vec4<f32>,
    @location(1) fill: vec4<f32>,
    @location(2) border: vec4<f32>,
    @location(3) shadow: vec4<f32>,
    @location(4) stitch: vec4<f32>,
    @location(5) shape: vec4<f32>,
    @location(6) extra: vec4<f32>,
    @location(7) uv: vec4<f32>,
    @location(8) slice: vec4<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) border: vec4<f32>,
    @location(4) shadow: vec4<f32>,
    @location(5) stitch: vec4<f32>,
    @location(6) shape: vec4<f32>,
    @location(7) extra: vec4<f32>,
    @location(8) uv: vec4<f32>,
    @location(9) slice: vec4<f32>,
}

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var skin: texture_2d<f32>;
@group(0) @binding(2) var skin_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) corner: u32, quad: Quad) -> Out {
    let grow = quad.shape.z + max(abs(quad.extra.x), abs(quad.extra.y)) + 1.0;
    let unit = vec2<f32>(f32(corner & 1u), f32(corner >> 1u));
    let local = (unit * (quad.rect.zw + 2.0 * grow)) - grow;
    let at = quad.rect.xy + local;
    let ndc = vec2<f32>(at.x / screen.size.x * 2.0 - 1.0, 1.0 - at.y / screen.size.y * 2.0);
    var out: Out;
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    out.local = local;
    out.rect = quad.rect;
    out.fill = quad.fill;
    out.border = quad.border;
    out.shadow = quad.shadow;
    out.stitch = quad.stitch;
    out.shape = quad.shape;
    out.extra = quad.extra;
    out.uv = quad.uv;
    out.slice = quad.slice;
    return out;
}

fn rounded(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn slice_axis(p: f32, size: f32, inset: f32, lo: f32, hi: f32, margin: f32) -> f32 {
    let span = max(size, 0.0);
    let c = clamp(p, 0.0, span);
    let i = min(max(inset, 0.0), span * 0.5);
    let m = min(max(margin, 0.0), max(hi - lo, 0.0) * 0.5);
    if c < i {
        return lo + c / max(i, 1e-4) * m;
    }
    if c > span - i {
        return hi - (span - c) / max(i, 1e-4) * m;
    }
    return lo + m + (c - i) / max(span - 2.0 * i, 1e-4) * (hi - lo - 2.0 * m);
}

fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    return top + under * (1.0 - top.a);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    let half = in.rect.zw * 0.5;
    let r = min(in.shape.x, min(half.x, half.y));
    let p = in.local - half;
    let d = rounded(p, half, r);
    let inside = clamp(0.5 - d, 0.0, 1.0);

    let blur = max(in.shape.z, 1e-3);
    let ds = rounded(p - in.extra.xy, half, r);
    var colour = in.shadow * (1.0 - smoothstep(-blur, blur, ds));

    var fill = in.fill;
    if in.slice.w > 0.5 {
        let raw_uv = vec2<f32>(
            slice_axis(in.local.x, in.rect.z, in.slice.x, in.uv.x, in.uv.z, in.slice.y),
            slice_axis(in.local.y, in.rect.w, in.slice.x, in.uv.y, in.uv.w, in.slice.z),
        );
        let half_texel = 0.5 / vec2<f32>(textureDimensions(skin));
        let uv_lo = min(in.uv.xy, in.uv.zw);
        let uv_hi = max(in.uv.xy, in.uv.zw);
        let mid = (uv_lo + uv_hi) * 0.5;
        let uv = clamp(raw_uv, min(uv_lo + half_texel, mid), max(uv_hi - half_texel, mid));
        let sample = textureSampleLevel(skin, skin_sampler, uv, 0.0);
        fill = fill * sample;
    }
    colour = over(fill * inside, colour);

    let edge = clamp(0.5 - abs(d + in.shape.y * 0.5) + in.shape.y * 0.5, 0.0, 1.0) * inside;
    colour = over(in.border * select(edge, 0.0, in.shape.y <= 0.0), colour);

    let seam = abs(d + in.shape.w) - in.extra.w * 0.5;
    let along = select(p.y, p.x, half.y - abs(p.y) < half.x - abs(p.x));
    let dashed = step(0.5, fract(along / max(2.0 * in.extra.z, 1e-3)));
    let on = clamp(0.5 - seam, 0.0, 1.0) * dashed * select(1.0, 0.0, in.extra.w <= 0.0);
    colour = over(in.stitch * on, colour);

    if screen.srgb < 0.5 && colour.a > 0.0 {
        colour = vec4<f32>(encode(colour.rgb / colour.a) * colour.a, colour.a);
    }
    return colour;
}

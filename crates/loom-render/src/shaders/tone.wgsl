@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var exposure: texture_2d<f32>;
@group(0) @binding(2) var lut: texture_2d<f32>;
@group(0) @binding(3) var sheer: texture_2d<f32>;
@group(0) @binding(4) var share: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn shift(r: u32, g: u32, b: u32, n: u32) -> vec3<f32> {
    return textureLoad(lut, vec2<u32>(r + b * n, g), 0).rgb;
}

fn graded(c: vec3<f32>) -> vec3<f32> {
    let n = textureDimensions(lut).y;
    let e = encode(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
    let at = e * f32(n - 1u);
    let lo = vec3<u32>(floor(at));
    let hi = min(lo + 1u, vec3<u32>(n - 1u));
    let f = at - floor(at);
    let low = mix(
        mix(shift(lo.x, lo.y, lo.z, n), shift(hi.x, lo.y, lo.z, n), f.x),
        mix(shift(lo.x, hi.y, lo.z, n), shift(hi.x, hi.y, lo.z, n), f.x),
        f.y,
    );
    let high = mix(
        mix(shift(lo.x, lo.y, hi.z, n), shift(hi.x, lo.y, hi.z, n), f.x),
        mix(shift(lo.x, hi.y, hi.z, n), shift(hi.x, hi.y, hi.z, n), f.x),
        f.y,
    );
    return decode(clamp(e + mix(low, high, f.z), vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn within(at: vec2<i32>, size: vec2<u32>) -> vec2<i32> {
    return clamp(at, vec2<i32>(0), vec2<i32>(size) - 1);
}

fn exposed(light: vec3<f32>, cover: f32, gain: f32) -> vec3<f32> {
    return cover * aces(max(light, vec3<f32>(0.0)) / max(cover, 1e-4) * gain);
}

fn mapped(at: vec2<i32>) -> vec3<f32> {
    let held = within(at, textureDimensions(hdr));
    let texel = textureLoad(hdr, held, 0);
    let front = textureLoad(sheer, within(held, textureDimensions(sheer)), 0).rgb;
    let blended = textureLoad(share, within(held, textureDimensions(share)), 0);
    let gain = exp2(textureLoad(exposure, vec2<i32>(0), 0).r);
    let open = 1.0 - texel.a;
    let sky = select(max(texel.rgb - front, vec3<f32>(0.0)) * open, blended.rgb, blended.a > 0.0);
    let surface = exposed(texel.rgb - front - sky, texel.a, gain);
    return graded(sky + exposed(front, open, gain) + surface);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let centre = mapped(p);
    let north = mapped(p + vec2<i32>(0, -1));
    let south = mapped(p + vec2<i32>(0, 1));
    let east = mapped(p + vec2<i32>(1, 0));
    let west = mapped(p + vec2<i32>(-1, 0));
    let lc = luma(centre);
    let ln = luma(north);
    let ls = luma(south);
    let le = luma(east);
    let lw = luma(west);
    let high = max(lc, max(max(ln, ls), max(le, lw)));
    let low = min(lc, min(min(ln, ls), min(le, lw)));
    let range = high - low;
    if range < max(0.0312, high * 0.125) {
        return vec4<f32>(centre, 1.0);
    }
    let across_rows = abs(ln + ls - 2.0 * lc) >= abs(le + lw - 2.0 * lc);
    var other = east;
    if across_rows {
        other = select(south, north, abs(ln - lc) >= abs(ls - lc));
    } else {
        other = select(east, west, abs(lw - lc) >= abs(le - lc));
    }
    let blend = smoothstep(0.0, 1.0, clamp(abs((ln + ls + le + lw) * 0.25 - lc) / range, 0.0, 1.0));
    return vec4<f32>(mix(centre, other, blend * blend * 0.5), 1.0);
}

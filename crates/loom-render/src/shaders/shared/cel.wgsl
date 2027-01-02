const CEL: u32 = 256u;
// How near to facing away a surface must be to take the line of light on its far edge.
const THIN_RIM: f32 = 0.62;
// The share of the light that is the sun's below which its shade fades: without a sun nothing is turned from it.
const FADES: f32 = 0.05;

// 0 below `edge` and 1 above it, over `soft` or at least over one pixel, so that the edge is clean and never jagged.
fn parted(value: f32, edge: f32, soft: f32) -> f32 {
    let wide = max(soft * 0.5, fwidth(value) * 0.75) + 1e-5;
    return smoothstep(edge - wide, edge + wide, value);
}

fn largest(c: vec3<f32>) -> f32 {
    return max(c.r, max(c.g, c.b));
}

// `uv.x` moves the edge of the shade: 1 keeps a place in the light and -1 in the shade. `uv.y` is the share of the line round it that is left out.
fn cel(o: Out) -> vec4<f32> {
    let n = normalize(o.normal);
    let v = normalize(frame.eye.xyz - o.world);
    let l = safe_sun_dir();
    let soft = surface.colour_roughness.w;
    let paint = painted(surface.colour_roughness.rgb * o.colour.rgb, o.clip.xy);
    let sun = frame.light.rgb / PI;
    let level = sun + frame.ambient.rgb;
    let sunny = smoothstep(0.0, FADES, largest(sun) / max(largest(level), 1e-6));
    let kept = clamp(o.uv.x, -1.0, 1.0);
    // Far enough for the whole soft edge, and the last step is exact: at 1 and -1 no wrap and no softness has a say.
    let moved = mix(1.0, dot(n, l), sunny) + kept * (2.0 + soft * 0.5);
    let facing = parted(moved, -surface.sheen_fuzz.w, soft);
    let shadow = mix(1.0, smoothstep(0.35, 0.65, shaded(o, true)), sunny);
    let free = facing * max(shadow, clamp(kept * 2.0, 0.0, 1.0));
    let lit = select(select(free, 0.0, kept < -0.9999), 1.0, kept > 0.9999);
    var colour = paint * mix(surface.sheen_fuzz.rgb, vec3<f32>(1.0), lit) * level;
    let shine = surface.warm_wrap.x;
    if shine > 0.0 {
        let round = dot(n, safe_half(v, l, n));
        colour += shine * sunny * level * lit * parted(round, mix(0.6, 0.999, surface.warm_wrap.y), soft * 0.1);
    }
    let edge = surface.warm_wrap.z * parted(1.0 - max(dot(n, v), 0.0), THIN_RIM, soft);
    let count = min(u32(max(frame.light.w, 0.0) + 0.5), 16u);
    for (var i = 0u; i < count; i++) {
        let fall = lamp_fall(i, o.world);
        let reach = parted(dot(n, fall.xyz), 0.1, soft) * lamp_shade(i, o.world, n) * fall.w;
        colour += frame.point_col[i].rgb / PI * reach * (paint + edge);
    }
    // Shown as it is painted: with no cover the exposure and the tone curve leave it alone, as they do the sky.
    return vec4<f32>(veiled(apply_atmosphere(colour, o.world), o.world), 0.0);
}

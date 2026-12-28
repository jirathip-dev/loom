struct Key { to: vec3<f32>, far: f32, light: vec3<f32>, chance: f32 }

const DARK: Key = Key(vec3<f32>(0.0, 1.0, 0.0), 0.0, vec3<f32>(0.0), 0.0);

fn dome(d: vec3<f32>) -> vec3<f32> {
    let glow = pow(max(dot(d, view.glow.xyz), 0.0), max(view.glow.w, 1e-3));
    return view.dome.rgb + view.glow_light.rgb * glow + view.floor.rgb * max(-d.y, 0.0);
}

fn bars(at: vec2<f32>, soft: f32) -> f32 {
    let edge = 1.0 - smoothstep(vec2<f32>(1.0 - soft), vec2<f32>(1.0 + soft), abs(at));
    let bar = smoothstep(vec2<f32>(0.05 - soft * 0.5), vec2<f32>(0.05 + soft * 0.5), abs(at));
    return edge.x * edge.y * bar.x * bar.y;
}

fn pane_seen(d: vec3<f32>) -> vec3<f32> {
    let c = dot(d, view.pane.xyz);
    if view.counts.y == 0u || c <= 0.0 { return vec3<f32>(0.0); }
    let f = frame_of(view.pane.xyz);
    let at = vec2<f32>(dot(d, f[0]), dot(d, f[1])) / (c * view.pane.w);
    return view.pane_light.rgb * bars(at, 0.02);
}

// How likely `pane_from` is to choose a way, for each steradian.
fn pane_chance(d: vec3<f32>) -> f32 {
    let c = dot(d, view.pane.xyz);
    if view.counts.y == 0u || c <= 0.0 { return 0.0; }
    let f = frame_of(view.pane.xyz);
    let at = vec2<f32>(dot(d, f[0]), dot(d, f[1])) / (c * view.pane.w * 1.02);
    if max(abs(at.x), abs(at.y)) > 1.0 { return 0.0; }
    let wide = 2.04 * view.pane.w;
    return 1.0 / (c * c * c * wide * wide * f32(view.counts.x + 1u));
}

fn pane_from(u: vec2<f32>) -> Key {
    let f = frame_of(view.pane.xyz);
    let at = (2.0 * u - 1.0) * view.pane.w * 1.02;
    let d = normalize(view.pane.xyz + f[0] * at.x + f[1] * at.y);
    let chance = pane_chance(d);
    if chance <= 0.0 { return DARK; }
    return Key(d, FAR, pane_seen(d) / chance, chance);
}

fn ball_from(i: u32, p: vec3<f32>, u: vec2<f32>) -> Key {
    let ball = view.balls[2u * i];
    let c = ball.xyz - p;
    let far2 = dot(c, c);
    let r2 = ball.w * ball.w;
    if far2 <= r2 { return DARK; }
    let least = sqrt(1.0 - r2 / far2);
    let d = cone_of(c / sqrt(far2), least, u);
    let b = dot(c, d);
    let t = b - sqrt(max(r2 - (far2 - b * b), 0.0));
    let many = f32(view.counts.x + view.counts.y);
    return Key(d, t, view.balls[2u * i + 1u].rgb * (2.0 * PI * (1.0 - least) * many), 0.0);
}

// One of the scene's balls of light or its window, each as often.
fn key_from(p: vec3<f32>, u: vec4<f32>) -> Key {
    let many = view.counts.x + view.counts.y;
    if many == 0u { return DARK; }
    let which = min(u32(u.w * f32(many)), many - 1u);
    if which < view.counts.x { return ball_from(which, p, u.xy); }
    return pane_from(u.xy);
}

// The sun that falls through a window: how much of it reaches a place.
fn beam_at(p: vec3<f32>) -> vec3<f32> {
    if view.counts.z == 0u { return vec3<f32>(0.0); }
    let normal = cross(view.beam_right.xyz, view.beam_up.xyz);
    let q = p - view.beam_at.xyz;
    let on = q - view.beam.xyz * (dot(q, normal) / dot(view.beam.xyz, normal));
    let at = vec2<f32>(dot(on, view.beam_right.xyz) / view.beam_right.w, dot(on, view.beam_up.xyz) / view.beam_up.w);
    return view.beam_light.rgb * bars(at, view.beam_at.w);
}

// The sun as one place on its disc.
fn sun_from(u: vec2<f32>) -> Key {
    if view.sun_light.w <= 0.0 { return DARK; }
    return Key(cone_of(view.sun.xyz, view.sun.w, u), FAR, view.sun_light.rgb, 0.0);
}

fn fades(p: vec3<f32>, own: Lamp) -> f32 {
    let to = own.at.xyz - p;
    let far2 = dot(to, to);
    let ratio = clamp(far2 / (own.light.w * own.light.w), 0.0, 1.0);
    let window = 1.0 - ratio * ratio;
    return window * window / (1.0 + far2 * 0.14);
}

// One of the scene's lamps, a brighter one more often, and one place on its ball.
fn lamp_from(p: vec3<f32>, u: vec4<f32>) -> Key {
    var all = 0.0;
    for (var i = 0u; i < view.more.x; i++) {
        all += fades(p, lamps[i]) * max(lamps[i].light.x, max(lamps[i].light.y, lamps[i].light.z));
    }
    if all <= 0.0 { return DARK; }
    var left = u.z * all;
    for (var i = 0u; i < view.more.x; i++) {
        let own = lamps[i];
        let much = fades(p, own) * max(own.light.x, max(own.light.y, own.light.z));
        left -= much;
        if (left > 0.0 && i + 1u < view.more.x) || much <= 0.0 { continue; }
        let z = 1.0 - 2.0 * u.x;
        let place = own.at.xyz + own.at.w * vec3<f32>(sqrt(max(1.0 - z * z, 0.0)) * round_of(u.y), z);
        let to = place - p;
        let far = max(length(to), 1e-5);
        return Key(to / far, max(far - own.more.x, 0.0), own.light.rgb * (fades(p, own) * all / much), 0.0);
    }
    return DARK;
}

// What is behind everything: the sky's picture, or the dome.
fn beyond(d: vec3<f32>) -> vec3<f32> {
    let size = view.more.zw;
    if size.x == 0u { return dome(d); }
    let round = atan2(d.z, d.x) / (2.0 * PI);
    let down = acos(clamp(d.y, -1.0, 1.0)) / PI;
    let at = vec2<f32>(fract(round), down) * vec2<f32>(size) - 0.5;
    let first = floor(at);
    let part = at - first;
    let x = (vec2<i32>(i32(first.x)) + vec2<i32>(0, 1) + i32(size.x)) % i32(size.x);
    let y = clamp(vec2<i32>(i32(first.y)) + vec2<i32>(0, 1), vec2<i32>(0), vec2<i32>(i32(size.y) - 1)) * i32(size.x);
    let near = mix(sky[y.x + x.x], sky[y.x + x.y], part.x);
    let far = mix(sky[y.y + x.x], sky[y.y + x.y], part.x);
    return mix(near, far, part.y).rgb;
}

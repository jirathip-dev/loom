const CLOCK: f32 = 4096.0;

fn wave_phase(rate: f32) -> f32 {
    let cycles = round(rate * CLOCK / (2.0 * PI));
    return fract(view.haze_colour.w / CLOCK * cycles) * 2.0 * PI;
}

struct Wave { slope: vec2<f32>, crest: f32, bed: f32 }

fn wave_at(p: vec2<f32>, speed: f32) -> Wave {
    let a = dot(p, vec2<f32>(0.82, 0.57)) * 1.15;
    let b = dot(p, vec2<f32>(-0.54, 0.84)) * 1.95;
    let c = dot(p, vec2<f32>(0.31, -0.95)) * 3.4;
    let d = dot(p, vec2<f32>(-0.91, -0.41)) * 5.7;
    let first = a + wave_phase(speed * 1.35);
    let slope = vec2<f32>(0.82, 0.57) * (cos(first) * 0.052)
        + vec2<f32>(-0.54, 0.84) * (cos(b - wave_phase(speed * 1.85)) * 0.042)
        + vec2<f32>(0.31, -0.95) * (cos(c + wave_phase(speed * 2.45)) * 0.028)
        + vec2<f32>(-0.91, -0.41) * (cos(d - wave_phase(speed * 3.05)) * 0.016);
    let second = b * 0.75 - wave_phase(speed * 1.3875);
    let others = c * 0.85 + wave_phase(speed * 2.0825) + d * 0.45 - wave_phase(speed * 1.3725);
    let net = sin(b * 1.2 - wave_phase(speed * 2.22) + sin(c * 0.9 + wave_phase(speed * 2.205)))
        * sin(a * 1.1 + wave_phase(speed * 1.485) - cos(d * 0.7 - wave_phase(speed * 2.135)));
    return Wave(slope, 0.5 + 0.28 * sin(first + sin(second)) + 0.22 * sin(others), pow(max(0.5 + 0.5 * net, 0.0), 3.0));
}

// Water as `loom-render` colours it, marks and wind too, but what shows in it is what a ray finds.
fn wetted(face: Face, own: Surface, shallow: f32, p: vec3<f32>) -> Face {
    var out = face;
    let wave = wave_at(face.at.xz * max(own.deep.w, 0.05), own.foam.w);
    var slope = wave.slope * (1.0 + min(view.weather.w * 0.15, 2.0));
    if view.weather.x > 0.0 { slope += rings(face.at) * open_above(face.at, vec3<f32>(0.0, 1.0, 0.0)); }
    let bent = vec3<f32>(face.n.x - slope.x, face.n.y, face.n.z - slope.y);
    out.n = normalize(bent);
    let bed = mix(vec3<f32>(1.0), vec3<f32>(1.16, 1.08, 0.86), shallow * shallow);
    let body = mix(own.deep.rgb, own.colour.rgb, pow(shallow, 0.72)) * bed;
    let shown = marked(body, p, face.n, 0.0) + wave.bed * shallow * own.more.w * 0.34;
    let shore = smoothstep(0.79, 0.985, shallow + wave.crest * 0.075) * 0.82;
    let foam = clamp(shore + smoothstep(0.91, 0.995, wave.crest) * (0.04 + 0.26 * shallow), 0.0, 0.9);
    out.base = mix(shown, own.foam.rgb, foam);
    out.alpha = mix(0.0064, 1.0, foam);
    out.metal = 0.0;
    out.gloss = 1.0 - foam;
    out.f0 = vec3<f32>(0.02 * out.gloss);
    out.sheen = vec4<f32>(0.0);
    return out;
}

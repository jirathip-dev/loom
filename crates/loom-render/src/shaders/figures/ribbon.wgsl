struct Strand {
    @location(0) at: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) rest_normal: vec4<f32>,
    @location(3) direction: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) rest: vec4<f32>,
    @location(6) colour: vec4<f32>,
    @location(7) shape: vec4<f32>,
    @location(8) tip: vec4<f32>,
}

struct Ribbon {
    world: vec3<f32>,
    normal: vec3<f32>,
    tone: vec3<f32>,
}

fn ribbon(v: Strand, id: u32) -> Ribbon {
    let t = f32(id / 2u) / round(v.tip.w * 127.0);
    let edge = f32(id % 2u) * 2.0 - 1.0;
    let n = normalize(v.normal.xyz);
    let ahead = normalize(v.direction.xyz - n * dot(v.direction.xyz, n));
    let side = cross(n, ahead);
    let curl = v.shape.x;
    let chance = v.shape.z;
    let arch = sin(3.14159265 * t);
    let rise = mix(1.0, 0.2, v.shape.y);
    let run = sqrt(1.0 - rise * rise);
    let lift = (rise * t + arch * curl * 0.55 - 0.08 * (1.0 - t)) * v.colour.w;
    let bow = (chance - 0.5) * arch * curl * 1.3;
    var spine = n * lift + ahead * (run * mix(t, t * t, v.direction.w)) + side * bow;
    if v.normal.w > 0.0 {
        let spin = 6.2831853 * (1.5 * t + chance);
        let round = side * cos(spin) + (n * run - ahead * rise) * sin(spin);
        spine = n * (rise * t * 0.8 * v.colour.w) + ahead * (run * t * 0.6) + round * (v.normal.w * v.normal.w) * smoothstep(0.0, 0.35, t);
    }
    let twist = sin(t * 3.6 + chance * 1.4) * curl;
    let flat_side = normalize(side * (0.9 + twist * 0.21) + n * ((twist - 0.44 * curl) * 0.49));
    let half_width = v.rest.w * (1.0 - 0.88 * t * t);
    var out: Ribbon;
    out.world = v.at.xyz + spine * v.at.w + flat_side * (edge * half_width);
    out.normal = normalize(n + side * (edge * 0.41) + ahead * ((t - 0.5) * 0.47));
    out.tone = (0.66 + 0.50 * t) * (1.0 + v.tip.rgb * t);
    return out;
}

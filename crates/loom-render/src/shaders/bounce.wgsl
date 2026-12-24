const SAMPLES: u32 = 16u;
const BRIGHTEST: f32 = 4.0;

@group(2) @binding(0) var hdr: texture_2d<f32>;
@group(2) @binding(1) var depth: texture_depth_2d;
@group(2) @binding(2) var normals: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    let pixel = min(vec2<i32>(at.xy) * 4 + 2, vec2<i32>(size) - 1);
    let d = textureLoad(depth, pixel, 0);
    if d >= 1.0 {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let own = place_of((vec2<f32>(pixel) + 0.5) / size, d);
    let n = textureLoad(normals, pixel, 0).xyz;
    let radius = effects.near_light.w;
    let shift = noise(floor(at.xy));
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < SAMPLES; i++) {
        let y = 1.0 - 2.0 * (f32(i) + 0.5) / f32(SAMPLES);
        let turn = f32(i) * GOLDEN + shift * 2.0 * PI;
        let round = sqrt(1.0 - y * y);
        var along = vec3<f32>(cos(turn) * round, y, sin(turn) * round);
        along *= select(-1.0, 1.0, dot(along, n) >= 0.0);
        let seen = on_screen(own + along * radius * fract(f32(i) * 0.618034 + shift));
        if seen.z == 0.0 {
            continue;
        }
        let there = vec2<i32>(seen.xy * size);
        let other = place_of(seen.xy, textureLoad(depth, there, 0));
        let gap = other - own;
        let far = length(gap);
        let to = gap / max(far, 1e-4);
        let faces = max(dot(n, to), 0.0) * smoothstep(0.0, 0.2, -dot(textureLoad(normals, there, 0).xyz, to));
        let fall = max(1.0 - far / radius, 0.0);
        sum += min(textureLoad(hdr, there, 0).rgb, vec3<f32>(BRIGHTEST)) * faces * fall;
    }
    return vec4<f32>(sum * 4.0 / f32(SAMPLES), distance(own, frame.eye.xyz));
}

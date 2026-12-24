@group(2) @binding(0) var occlusion: texture_2d<f32>;
@group(2) @binding(1) var depth: texture_depth_2d;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(at.xy);
    let last = vec2<i32>(textureDimensions(depth)) - 1;
    let uv = at.xy / vec2<f32>(last + 1);
    let ray = ray_of(uv);
    let own = far_on(ray, textureLoad(depth, pixel, 0));
    var sum = 0.0;
    var weight = 0.0;
    for (var x = -2; x <= 2; x++) {
        for (var y = -2; y <= 2; y++) {
            let near = clamp(pixel + vec2<i32>(x, y) * 2, vec2<i32>(0), last);
            let share = alike(own, far_on(ray, textureLoad(depth, near, 0)));
            sum += textureLoad(occlusion, near, 0).r * share;
            weight += share;
        }
    }
    return vec4<f32>(sum / max(weight, 1e-4));
}

@group(0) @binding(0) var rough: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var linear: sampler;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let ray = ray_of(at.xy / vec2<f32>(textureDimensions(depth)));
    let own = far_on(ray, textureLoad(depth, vec2<i32>(at.xy), 0));
    let size = vec2<f32>(textureDimensions(rough));
    let middle = at.xy * 0.5;
    let first = floor(middle - 1.5);
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0; i < 4; i++) {
        let corner = first + vec2<f32>(f32(i & 1), f32(i >> 1u)) * 2.0 + 1.0;
        let open = textureGather(0, rough, linear, corner / size);
        let far = textureGather(1, rough, linear, corner / size);
        let x = corner.x - middle.x + vec4<f32>(-0.5, 0.5, 0.5, -0.5);
        let y = corner.y - middle.y + vec4<f32>(0.5, 0.5, -0.5, -0.5);
        let away = clamp(2.0 - abs(x), vec4<f32>(0.0), vec4<f32>(1.0)) * clamp(2.0 - abs(y), vec4<f32>(0.0), vec4<f32>(1.0));
        let share = away * (exp(-abs(own - far) / (0.01 * own + 0.02)) + 1e-3);
        sum += dot(open, share);
        weight += dot(share, vec4<f32>(1.0));
    }
    return vec4<f32>(sum / weight);
}

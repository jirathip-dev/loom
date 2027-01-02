@group(0) @binding(0) var rough: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;

// The mean of the sixteen pixels around, over those as far away as this one: the rays of four by four pixels point all over the sun.
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = textureDimensions(depth);
    let ray = ray_of(at.xy / vec2<f32>(size));
    let d = textureLoad(depth, vec2<i32>(at.xy), 0);
    if d >= 1.0 {
        return vec4<f32>(1.0);
    }
    let own = far_on(ray, d);
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0; i < 16; i++) {
        let by = within(vec2<i32>(at.xy) + vec2<i32>(i & 3, i >> 2u) - 1, size);
        let share = alike(own, far_on(ray, textureLoad(depth, by, 0))) + 1e-4;
        sum += textureLoad(rough, by, 0).r * share;
        weight += share;
    }
    return vec4<f32>(sum / weight);
}

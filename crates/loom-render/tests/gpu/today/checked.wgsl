var<private> unanswered: bool = false;

fn checked_pow(x: f32, y: f32) -> f32 {
    unanswered = unanswered || x < 0.0;
    return pow(max(x, 0.0), y);
}

fn checked_normalize(v: vec3<f32>) -> vec3<f32> {
    let nothing = dot(v, v) == 0.0;
    unanswered = unanswered || nothing;
    return normalize(select(v, vec3<f32>(0.0, 1.0, 0.0), nothing));
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let colour = drawn(o);
    return vec4<f32>(max(colour.rgb, vec3<f32>(0.0)), select(1.0, 0.0, unanswered));
}

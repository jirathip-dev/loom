struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var sight: texture_2d<f32>;
@group(1) @binding(2) var sight_sampler: sampler;

struct Went {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) stood: vec3<f32>,
    @location(1) was: vec3<f32>,
}

fn went(now: vec4<f32>, before: vec4<f32>) -> Went {
    let clip = frame.view_proj * now;
    let stood = effects.past * clip;
    let was = effects.past * (frame.view_proj * before);
    return Went(clip, stood.xyw, was.xyw);
}

@fragment
fn fs_main(o: Went) -> @location(0) vec2<f32> {
    if o.stood.z <= 0.0 || o.was.z <= 0.0 {
        return vec2<f32>(0.0);
    }
    return (o.was.xy / o.was.z - o.stood.xy / o.stood.z) * vec2<f32>(0.5, -0.5);
}

struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    towards: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
    sky: vec4<f32>,
    inverse: mat4x4<f32>,
}

@group(0) @binding(1) var scene_depth: texture_depth_2d;
@group(1) @binding(0) var<uniform> frame: Frame;
@group(2) @binding(0) var<uniform> effects: Effects;
@group(2) @binding(1) var sight: texture_2d<f32>;
@group(2) @binding(2) var sight_sampler: sampler;

fn in_view(pixel: vec2<i32>) -> f32 {
    let d = textureLoad(scene_depth, pixel, 0);
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(textureDimensions(scene_depth));
    let world = frame.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    return in_sight(world.xyz / world.w);
}

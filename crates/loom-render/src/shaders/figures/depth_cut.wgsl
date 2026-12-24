@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var sight: texture_2d<f32>;
@group(1) @binding(2) var sight_sampler: sampler;

fn gone(world: vec3<f32>, at: vec2<f32>) -> bool {
    return cut(world, at);
}

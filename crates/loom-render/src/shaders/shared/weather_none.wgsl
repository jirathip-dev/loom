struct Ground {
    n: vec3<f32>,
    base: vec3<f32>,
    rough: f32,
    white: f32,
}

fn dappled(world: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(0.0);
}

fn ring_light(slope: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(0.0);
}

fn weathered(world: vec3<f32>, up: vec3<f32>, n: vec3<f32>, base: vec3<f32>, rough: f32) -> Ground {
    return Ground(n, base, rough, 0.0);
}

fn pooled(colour: vec3<f32>, at: vec2<f32>, world: vec3<f32>, v: vec3<f32>, ground: Ground) -> vec3<f32> {
    return colour;
}

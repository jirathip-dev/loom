fn painted(base: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    return base;
}

fn lamp_shade(lamp: u32, world: vec3<f32>, n: vec3<f32>) -> f32 {
    return 1.0;
}

fn contact_shade(at: vec2<f32>) -> f32 {
    return 1.0;
}

// How much of the sun gets to `world`, a place beside the surface drawn at `at`. `direct` is how much of it comes straight to that surface, and not round or through its body.
fn sunlit_past(at: vec2<f32>, world: vec3<f32>, n: vec3<f32>, direct: f32) -> f32 {
    return sunlit(world, n);
}

fn surroundings(n: vec3<f32>, v: vec3<f32>, base: vec3<f32>, f0: vec3<f32>, rough: f32, metallic: f32) -> vec3<f32> {
    return vec3<f32>(0.0);
}

fn in_water(at: vec2<f32>, world: vec3<f32>, n: vec3<f32>, along: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(0.0);
}

fn mirrored_share(fresnel: f32) -> f32 {
    return fresnel;
}

fn veiled(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    return colour;
}

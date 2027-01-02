fn contact_shade(at: vec2<f32>) -> f32 {
    if effects.near_light.y <= 0.0 {
        return 1.0;
    }
    return textureLoad(contact, vec2<i32>(at), 0).r;
}

// How much of the sun gets to `world`, a place beside the surface drawn at `at`. `direct` is how much of it comes straight to that surface, and not round or through its body.
fn sunlit_past(at: vec2<f32>, world: vec3<f32>, n: vec3<f32>, direct: f32) -> f32 {
    return sunlit(world, n) * mix(1.0, contact_shade(at), direct);
}

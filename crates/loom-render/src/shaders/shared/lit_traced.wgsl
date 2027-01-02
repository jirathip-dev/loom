// The shadow map itself, also where `shadow_map` is the one that shadows nothing.
@group(2) @binding(9) var every_map: texture_depth_2d_array;

fn contact_shade(at: vec2<f32>) -> f32 {
    return textureLoad(contact, vec2<i32>(at), 0).r;
}

// How much of the sun gets to `world`, a place beside the surface drawn at `at`. `direct` is how much of it comes straight to that surface, and not round or through its body.
// No ray of this pixel tells of light that comes another way, so the map does.
fn sunlit_past(at: vec2<f32>, world: vec3<f32>, n: vec3<f32>, direct: f32) -> f32 {
    return mix(sunlit_by(every_map, world, n), sunlit(world, n) * contact_shade(at), direct);
}

struct Out {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Out {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return Out(vec4<f32>(x, y, 0.0, 1.0), vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5));
}

fn read(source: texture_2d<f32>, linear: sampler, uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, linear, uv, 0.0).rgb;
}

fn tented(source: texture_2d<f32>, linear: sampler, uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(source));
    let place = uv * size - 0.5;
    let first = floor(place);
    let f = place - first;
    // Nine reads a texel apart weigh four texels a side; two reads between them weigh the same.
    let low = (3.0 - 2.0 * f) * 0.25;
    let near = (first - 0.5 + (2.0 - f) / (3.0 - 2.0 * f)) / size;
    let far = (first + 1.5 + f / (1.0 + 2.0 * f)) / size;
    let above = mix(read(source, linear, vec2<f32>(far.x, near.y)), read(source, linear, near), low.x);
    let below = mix(read(source, linear, far), read(source, linear, vec2<f32>(near.x, far.y)), low.x);
    return mix(below, above, low.y);
}

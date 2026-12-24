@vertex
fn vs_skinned(v: In, @location(10) rest: vec3<f32>, @location(11) rest_normal: vec3<f32>) -> Out {
    var out = laid(v);
    out.own = rest;
    out.own_normal = rest_normal;
    return out;
}

@vertex
fn vs_coat(v: Strand, @builtin(vertex_index) id: u32) -> Out {
    let made = ribbon(v, id);
    var out: Out;
    out.clip = frame.view_proj * vec4<f32>(made.world, 1.0);
    out.world = made.world;
    out.normal = made.normal;
    out.uv = v.uv;
    out.colour = vec4<f32>(v.colour.rgb * made.tone, 1.0);
    out.own = v.rest.xyz;
    out.own_normal = v.rest_normal.xyz;
    return out;
}

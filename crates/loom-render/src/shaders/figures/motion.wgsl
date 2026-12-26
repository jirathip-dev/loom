@vertex
fn vs_coat(v: Strand, @location(9) root: vec4<f32>, @builtin(vertex_index) id: u32) -> Went {
    let world = ribbon(v, id).world;
    return went(vec4<f32>(world, 1.0), vec4<f32>(world - v.at.xyz + root.xyz, 1.0));
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Out {
    let x = f32(index & 1u) * 4.0 - 1.0;
    let y = f32(index >> 1u) * 4.0 - 1.0;
    return Out(vec4<f32>(x, y, 1.0, 1.0), vec2<f32>(x, y));
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let round = 3.1415927 * (o.ndc.x + 1.0);
    let down = 1.5707964 * (1.0 - o.ndc.y);
    return sky_towards(vec3<f32>(sin(down) * cos(round), cos(down), sin(down) * sin(round)));
}

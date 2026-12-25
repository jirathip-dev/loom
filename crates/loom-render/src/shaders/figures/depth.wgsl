struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

struct Out {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) @interpolate(flat) whole: f32,
}

@vertex
fn vs_coat(v: Strand, @builtin(vertex_index) id: u32) -> Out {
    let made = ribbon(v, id);
    return Out(frame.view_proj * vec4<f32>(made.world, 1.0), made.normal, made.world, v.shape.w);
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    if o.whole < 0.5 && gone(o.world, o.clip.xy) {
        discard;
    }
    return vec4<f32>(normalize(o.normal), 1.0);
}

struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> effects: Effects;
@group(1) @binding(1) var sight: texture_2d<f32>;
@group(1) @binding(2) var sight_sampler: sampler;

struct In {
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) place0: vec4<f32>,
    @location(5) place1: vec4<f32>,
    @location(6) place2: vec4<f32>,
    @location(7) place3: vec4<f32>,
    @location(9) life: vec4<f32>,
}

struct Out {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) @interpolate(flat) whole: f32,
}

@vertex
fn vs_main(v: In) -> Out {
    let place = mat4x4<f32>(v.place0, v.place1, v.place2, v.place3);
    let world = place * vec4<f32>(posed(v.at, v.normal, v.colour.a, v.life), 1.0);
    var out: Out;
    out.clip = frame.view_proj * world;
    out.normal = (place * vec4<f32>(v.normal, 0.0)).xyz;
    out.world = world.xyz;
    out.whole = v.life.w;
    return out;
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    if o.whole < 0.5 && cut(o.world, o.clip.xy) {
        discard;
    }
    return vec4<f32>(normalize(o.normal), 1.0);
}

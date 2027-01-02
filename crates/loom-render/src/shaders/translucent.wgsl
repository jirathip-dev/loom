struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    towards: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
    sky: vec4<f32>,
    inverse: mat4x4<f32>,
    cascades: array<mat4x4<f32>, 3>,
    horizon: vec4<f32>,
    fog: vec4<f32>,
}

struct Surface {
    colour: vec4<f32>,
    glow_edge: vec4<f32>,
}

const PI: f32 = 3.14159265;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> surface: Surface;

struct In {
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) place0: vec4<f32>,
    @location(5) place1: vec4<f32>,
    @location(6) place2: vec4<f32>,
    @location(7) place3: vec4<f32>,
    @location(8) tint: vec4<f32>,
    @location(9) life: vec4<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
}

@vertex
fn vs_main(v: In) -> Out {
    let place = mat4x4<f32>(v.place0, v.place1, v.place2, v.place3);
    let world = place * vec4<f32>(posed(v.at, v.normal, v.colour.a, v.life), 1.0);
    var out: Out;
    out.clip = frame.view_proj * world;
    out.world = world.xyz;
    out.normal = (place * vec4<f32>(v.normal, 0.0)).xyz;
    out.colour = v.colour * v.tint;
    return out;
}

@fragment
fn fs_main(o: Out) -> Sheer {
    // First of all, and not where it is needed: lavapipe before Mesa 26 crashes if group 3 is first read behind a branch that only some pixels take.
    let open_behind = bare(o.clip, textureLoad(scene_depth, vec2<i32>(o.clip.xy), 0));
    let n = normalize(o.normal);
    let v = normalize(frame.eye.xyz - o.world);
    let edge = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 2.5);
    let own = clamp(surface.colour * o.colour, vec4<f32>(0.0), vec4<f32>(1.0));
    let alpha = clamp(own.a + edge * surface.glow_edge.w, 0.0, 1.0);
    let sun = max(dot(n, towards_sun()), 0.0) * sun_reaches(o.world) / PI;
    let body = own.rgb * (frame.ambient.rgb + frame.light.rgb * sun);
    let glow = surface.glow_edge.rgb * mix(1.0, edge, surface.glow_edge.w);
    return sheer(vec4<f32>(veiled(hazed(body * alpha + glow, alpha, o.world), o.world), alpha), open_behind);
}

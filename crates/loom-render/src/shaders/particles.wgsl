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

struct Particle {
    at_size: vec4<f32>,
    colour: vec4<f32>,
    look: vec4<f32>,
}

const PI: f32 = 3.14159265;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<storage, read> particles: array<Particle>;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) @interpolate(flat) own: u32,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) own: u32) -> Out {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vertex];
    let one = particles[own].at_size;
    let world = one.xyz + (effects.right.xyz * corner.x + effects.up.xyz * corner.y) * one.w;
    return Out(frame.view_proj * vec4<f32>(world, 1.0), world, corner, own);
}

@fragment
fn fs_main(o: Out) -> Sheer {
    let round = max(1.0 - dot(o.corner, o.corner), 0.0);
    if round <= 0.0 {
        discard;
    }
    let one = particles[o.own];
    let uv = o.clip.xy / vec2<f32>(textureDimensions(scene_depth));
    let d = textureLoad(scene_depth, vec2<i32>(o.clip.xy), 0);
    let behind = frame.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let far = distance(o.world, frame.eye.xyz);
    let gap = distance(behind.xyz / behind.w, frame.eye.xyz) - far;
    let soft = select(clamp(gap / one.look.z, 0.0, 1.0), 1.0, d >= 1.0) * smoothstep(0.15, 0.6, far);
    let alpha = one.colour.a * round * round * soft * in_sight(o.world);
    var light = vec3<f32>(1.0);
    if one.look.y > 0.0 {
        let sun = frame.light.rgb * sun_reaches(one.at_size.xyz) * 0.5 / PI;
        light = mix(light, frame.ambient.rgb + sun, one.look.y);
    }
    let cover = alpha * (1.0 - one.look.x);
    return sheer(vec4<f32>(hazed(one.colour.rgb * light * alpha, cover, o.world), cover), bare(o.clip, d));
}

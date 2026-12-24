struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    towards: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
    sky: vec4<f32>,
    inverse: mat4x4<f32>,
}

struct Decal {
    place: mat4x4<f32>,
    inverse: mat4x4<f32>,
    colour: vec4<f32>,
    soft: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var scene_depth: texture_depth_2d;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> decals: array<Decal>;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var picture_sampler: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) own: u32,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) own: u32) -> Out {
    var corners = array<u32, 36>(
        0u, 2u, 1u, 1u, 2u, 3u, 4u, 5u, 6u, 5u, 7u, 6u,
        0u, 1u, 4u, 1u, 5u, 4u, 2u, 6u, 3u, 3u, 6u, 7u,
        0u, 4u, 2u, 2u, 4u, 6u, 1u, 3u, 5u, 3u, 7u, 5u,
    );
    let corner = corners[vertex];
    let at = vec3<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u), f32(corner >> 2u)) - 0.5;
    return Out(frame.view_proj * decals[own].place * vec4<f32>(at, 1.0), own);
}

@fragment
fn fs_main(o: Out) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(o.clip.xy);
    let d = textureLoad(scene_depth, pixel, 0);
    if d >= 1.0 {
        discard;
    }
    let decal = decals[o.own];
    let uv = o.clip.xy / vec2<f32>(textureDimensions(scene_depth));
    let point = frame.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let local = (decal.inverse * vec4<f32>(point.xyz / point.w, 1.0)).xyz;
    let inside = 1.0 - 2.0 * abs(local);
    if any(inside <= vec3<f32>(0.0)) {
        discard;
    }
    let faded = smoothstep(vec3<f32>(0.0), vec3<f32>(max(decal.soft.x, 1e-3)), inside);
    let facing = abs(dot(textureLoad(normals, pixel, 0).xyz, normalize(decal.place[1].xyz)));
    let texel = textureSampleLevel(picture, picture_sampler, local.xz + 0.5, 0.0);
    let alpha = decal.colour.a * texel.a * faded.x * faded.y * faded.z * smoothstep(0.15, 0.5, facing);
    return vec4<f32>(decal.colour.rgb * texel.rgb * alpha, alpha);
}

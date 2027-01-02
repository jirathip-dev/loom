@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var normals: texture_2d<f32>;
@group(0) @binding(2) var world: acceleration_structure;
// How far a ray may stray from the middle of the sun, as the tangent of its angle.
@group(0) @binding(3) var<uniform> settings: vec4<f32>;

const FURTHEST: f32 = 1e5;
// A body that bends is where the last frame had it. A place on its skin may lie that far inside it, and must not be shaded by the side it leaves through.
const LAG: f32 = 0.25;

fn across(way: vec3<f32>) -> vec3<f32> {
    return normalize(cross(way, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(way.x) > 0.7)));
}

fn met(at: vec3<f32>, way: vec3<f32>, least: f32) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(1u, 0xffu, least, FURTHEST, at, way));
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query);
}

// How much of the sun a pixel sees, by one ray.
@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    let d = textureLoad(depth, vec2<i32>(at.xy), 0);
    let sun2 = dot(frame.towards.xyz, frame.towards.xyz);
    if d >= 1.0 {
        return vec4<f32>(1.0);
    }
    // Straight above where the scene names no direction, as the shadow map has it.
    let sun = select(vec3<f32>(0.0, 1.0, 0.0), frame.towards.xyz * inverseSqrt(max(sun2, 1e-30)), sun2 > 1e-12);
    let n = textureLoad(normals, vec2<i32>(at.xy), 0).xyz;
    let start = place_of(at.xy / size, d);
    let far = distance(start, frame.eye.xyz);
    let side = across(sun);
    let turn = 2.0 * PI * noise(floor(at.xy));
    let wide = settings.x * sqrt(noise(floor(at.xy) + vec2<f32>(37.0, 17.0)));
    let way = normalize(sun + (side * cos(turn) + cross(sun, side) * sin(turn)) * wide);
    let lifted = start + n * (0.002 + far * 0.0005);
    var hit = met(lifted, way, 0.0);
    let bends = (hit.instance_custom_data & BENDS) != 0u;
    if hit.kind != RAY_QUERY_INTERSECTION_NONE && bends && !hit.front_face && hit.t < LAG {
        hit = met(lifted, way, hit.t + 1e-4);
    }
    return vec4<f32>(select(0.0, 1.0, hit.kind == RAY_QUERY_INTERSECTION_NONE));
}

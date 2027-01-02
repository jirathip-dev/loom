struct Settings {
    // How far a ray may stray from the middle of the sun, as the tangent of its angle.
    soft: f32,
    turn: u32,
    rays: u32,
    part: u32,
    // The number of the first shell in the scene, and how many there are.
    shells: vec2<u32>,
}

// A coat in the scene: how much light a metre of it stops, and the longest way through it that is believed.
struct Coat {
    thick: f32,
    most: f32,
}

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var normals: texture_2d<f32>;
@group(0) @binding(2) var world: acceleration_structure;
@group(0) @binding(3) var<uniform> settings: Settings;
@group(0) @binding(4) var<storage, read> coats: array<Coat>;

const FURTHEST: f32 = 1e5;
// A body that bends is where the last frame had it. A place on its skin may lie that far inside it, and must not be shaded by the side it leaves through.
const LAG: f32 = 0.25;
const BODIES: u32 = 1u;
const SHELLS: u32 = 2u;
const COATS: u32 = 4u;

fn across(way: vec3<f32>) -> vec3<f32> {
    return normalize(cross(way, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(way.x) > 0.7)));
}

fn met(at: vec3<f32>, way: vec3<f32>, least: f32) -> RayIntersection {
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(1u, BODIES, least, FURTHEST, at, way));
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query);
}

// What is left of the light on its way through the coats: each shell is as thick as the way from where the ray goes in to where it comes out, or from its start if that lies within.
fn through_coats(at: vec3<f32>, way: vec3<f32>) -> f32 {
    var own: array<u32, 4>;
    var long: array<f32, 4>;
    var out: array<i32, 4>;
    var used = 0u;
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(0u, SHELLS, 0.0, FURTHEST, at, way));
    while rayQueryProceed(&query) {
        let side = rayQueryGetCandidateIntersection(&query);
        let coat = side.instance_custom_data & NUMBER;
        var slot = 0u;
        while slot < used && own[slot] != coat {
            slot++;
        }
        if slot == COATS {
            continue;
        }
        if slot == used {
            own[slot] = coat;
            used++;
        }
        let leaves = select(1, -1, side.front_face);
        long[slot] += side.t * f32(leaves);
        out[slot] += leaves;
    }
    var stopped = 0.0;
    for (var slot = 0u; slot < used; slot++) {
        let coat = coats[own[slot] - settings.shells.x];
        let way_through = select(abs(long[slot]), long[slot] * f32(sign(out[slot])), out[slot] != 0);
        stopped += coat.thick * clamp(way_through, 0.0, coat.most);
    }
    return exp(-stopped);
}

// How much of the sun one ray from `start` finds.
fn sunlight(start: vec3<f32>, way: vec3<f32>) -> f32 {
    var hit = met(start, way, 0.0);
    let bends = (hit.instance_custom_data & BENDS) != 0u;
    if hit.kind != RAY_QUERY_INTERSECTION_NONE && bends && !hit.front_face && hit.t < LAG {
        hit = met(start, way, hit.t + 1e-4);
    }
    if hit.kind != RAY_QUERY_INTERSECTION_NONE {
        return 0.0;
    }
    if settings.shells.y == 0u {
        return 1.0;
    }
    return through_coats(start, way);
}

// Evenly spread over the pixels about one, and over the rays of one pixel and the next frames'.
fn chance(at: vec2<f32>, nth: u32) -> f32 {
    let turned = at + 5.588238 * f32(nth % 64u);
    return fract(52.9829189 * fract(dot(turned, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let own = casts_at(vec2<i32>(at.xy), settings.turn, settings.part);
    let pixel = vec2<f32>(own);
    let size = vec2<f32>(textureDimensions(depth));
    let d = textureLoad(depth, own, 0);
    if d >= 1.0 || pixel.x >= size.x {
        return vec4<f32>(1.0);
    }
    // Straight above where the scene names no direction, as the shadow map has it.
    let sun2 = dot(frame.towards.xyz, frame.towards.xyz);
    let sun = select(vec3<f32>(0.0, 1.0, 0.0), frame.towards.xyz * inverseSqrt(max(sun2, 1e-30)), sun2 > 1e-12);
    let n = textureLoad(normals, own, 0).xyz;
    let place = place_of((pixel + 0.5) / size, d);
    let start = place + n * (0.002 + distance(place, frame.eye.xyz) * 0.0005);
    let side = across(sun);
    let rays = max(settings.rays, 1u);
    var sum = 0.0;
    for (var i = 0u; i < rays; i++) {
        let nth = settings.turn * rays + i;
        let turn = 2.0 * PI * chance(pixel, nth);
        let wide = settings.soft * sqrt(chance(pixel + vec2<f32>(37.0, 17.0), nth));
        sum += sunlight(start, normalize(sun + (side * cos(turn) + cross(sun, side) * sin(turn)) * wide));
    }
    return vec4<f32>(sum / f32(rays));
}

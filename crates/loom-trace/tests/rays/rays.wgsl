enable wgpu_ray_query;

struct Ray {
    start: vec3<f32>,
    along: vec3<f32>,
}

const BALL: vec3<f32> = vec3<f32>(3.0, 0.0, 0.0);
const RADIUS: f32 = 0.5;

@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<storage, read> rays: array<Ray>;
@group(0) @binding(2) var<storage, read_write> hits: array<vec4<f32>>;

fn ball(start: vec3<f32>, along: vec3<f32>) -> f32 {
    let to = start - BALL;
    let half = dot(to, along);
    let inside = half * half - dot(to, to) + RADIUS * RADIUS;
    return select(-1.0, -half - sqrt(max(inside, 0.0)), inside >= 0.0);
}

@compute @workgroup_size(1)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let ray = rays[id.x];
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(0u, 0xffu, 0.001, 100.0, ray.start, ray.along));
    var boxes = 0.0;
    while rayQueryProceed(&query) {
        let near = rayQueryGetCandidateIntersection(&query);
        if near.kind == RAY_QUERY_INTERSECTION_AABB {
            boxes += 1.0;
            let t = ball(ray.start, ray.along);
            if t > 0.0 {
                rayQueryGenerateIntersection(&query, t);
            }
        }
    }
    let hit = rayQueryGetCommittedIntersection(&query);
    hits[id.x] = vec4<f32>(f32(hit.kind), select(-1.0, hit.t, hit.kind != 0u), f32(hit.instance_custom_data), boxes);
}

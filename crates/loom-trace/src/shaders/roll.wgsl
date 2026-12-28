@group(0) @binding(9) var<storage, read> wanted: array<vec2<u32>>;
@group(0) @binding(10) var<storage, read_write> there: array<u32>;

fn called(own: u32) -> array<vec3<f32>, 2> {
    if records[own].kind == FIBRE {
        let i = fibre_point(own, records[own].trial);
        let a = placed(own, points[i].xyz);
        let b = placed(own, points[i + 1u].xyz);
        let middle = 0.5 * (a + b);
        let wide = (points[i].w + points[i + 1u].w) * records[own].tint.w;
        let aside = frame_of(normalize(b - a))[0] * (2.0 * wide + 8.0 * near(middle));
        return array<vec3<f32>, 2>(middle + aside, middle - aside);
    }
    let a = point_of(own, records[own].trial, 0u).at;
    let b = point_of(own, records[own].trial, 1u).at;
    let c = point_of(own, records[own].trial, 2u).at;
    let across = cross(b - a, c - a);
    let middle = (a + b + c) / 3.0;
    let aside = normalize(across) * (0.01 * sqrt(length(across)) + 8.0 * near(middle));
    return array<vec3<f32>, 2>(middle + aside, middle - aside);
}

fn near(p: vec3<f32>) -> f32 {
    return 4e-6 * max(abs(p.x), max(abs(p.y), abs(p.z)));
}

// Whether each instance of the scene is met by a ray through a piece of one of its records: one lost in the building is not.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let which = id.y * 65535u * 64u + id.x;
    if which >= arrayLength(&wanted) { return; }
    let own = wanted[which].x;
    let ends = called(wanted[which].y);
    let far = length(ends[1] - ends[0]);
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(2u, 0xffu, 0.0, far, ends[0], (ends[1] - ends[0]) / far));
    while rayQueryProceed(&query) {
        if rayQueryGetCandidateIntersection(&query).instance_custom_data == own { there[which] = 1u; }
    }
}

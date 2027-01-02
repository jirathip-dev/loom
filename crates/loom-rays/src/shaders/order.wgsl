@group(0) @binding(2) var<storage, read_write> order: array<u32>;

// The corners of every ribbon's triangles: a strip as a list.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= job.span.y {
        return;
    }
    let many = job.span.w * 2u;
    for (var i = 0u; i < many; i++) {
        let to = (id.x * many + i) * 3u;
        let corner = id.x * (many + 2u) + i;
        order[to] = corner;
        order[to + 1u] = corner + 1u;
        order[to + 2u] = corner + 2u;
    }
}

@group(0) @binding(1) var<storage, read> rest: array<u32>;
@group(0) @binding(2) var<storage, read_write> corners: array<f32>;

const CORNER: u32 = 9u;

fn three(at: u32) -> vec3<f32> {
    return bitcast<vec3<f32>>(vec3<u32>(rest[at], rest[at + 1u], rest[at + 2u]));
}

// Each corner of a mesh where its instance's sway and blink put it.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= job.span.y {
        return;
    }
    let start = (job.span.x + id.x) * CORNER;
    let still = unpack4x8unorm(rest[start + 8u]).a;
    let bent = posed(three(start), three(start + 3u), still, job.life);
    let at = (job.place * vec4<f32>(bent, 1.0)).xyz;
    let to = (job.span.z + id.x) * 3u;
    corners[to] = at.x;
    corners[to + 1u] = at.y;
    corners[to + 2u] = at.z;
}

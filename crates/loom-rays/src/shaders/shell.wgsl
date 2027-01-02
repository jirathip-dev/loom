@group(0) @binding(1) var<storage, read> rest: array<u32>;
@group(0) @binding(2) var<storage, read_write> corners: array<f32>;
@group(0) @binding(3) var<storage, read> grown: array<f32>;
@group(0) @binding(4) var<storage, read> twins: array<u32>;

const CORNER: u32 = 9u;
const MOST_TWINS: u32 = 256u;
// A spike is lifted at most this many times as high as its sides.
const SHARPEST: f32 = 2.0;

fn three(at: u32) -> vec3<f32> {
    return bitcast<vec3<f32>>(vec3<u32>(rest[at], rest[at + 1u], rest[at + 2u]));
}

// Each corner of a figure lifted off its skin until the sides about it are as high as the fibres on them stand. Corners at one place are lifted alike, so the shell is as closed as the mesh.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= job.span.y {
        return;
    }
    var up = vec3<f32>(0.0);
    var long = 0.0;
    var many = 0.0;
    var twin = id.x;
    for (var i = 0u; i < MOST_TWINS; i++) {
        up += three((job.span.x + twin) * CORNER + 3u);
        if twin < arrayLength(&grown) {
            long += grown[twin];
        }
        many += 1.0;
        twin = twins[twin];
        if twin == id.x {
            break;
        }
    }
    let start = (job.span.x + id.x) * CORNER;
    let own = three(start + 3u);
    let wide = length(up);
    let sharp = clamp(many / max(wide, 1e-6), 1.0, SHARPEST);
    let lift = select(own, up / max(wide, 1e-6) * sharp, wide > 1e-3 * many) * (job.life.w * long / many);
    let still = unpack4x8unorm(rest[start + 8u]).a;
    let at = (job.place * vec4<f32>(posed(three(start), own, still, job.life) + lift, 1.0)).xyz;
    let to = (job.span.z + id.x) * 3u;
    corners[to] = at.x;
    corners[to + 1u] = at.y;
    corners[to + 2u] = at.z;
}

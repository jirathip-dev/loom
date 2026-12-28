struct Grow {
    fibres: u32,
    steps: u32,
    start: u32,
    wide: f32,
}

const PI: f32 = 3.14159265;
const TURN: f32 = 2.0943951;

@group(0) @binding(0) var<uniform> grow: Grow;
@group(0) @binding(1) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> skin: array<f32>;
@group(0) @binding(3) var<storage, read_write> faces: array<u32>;

fn unit(v: vec3<f32>, other: vec3<f32>) -> vec3<f32> {
    let long = dot(v, v);
    return select(other, v * inverseSqrt(max(long, 1e-30)), long > 1e-24);
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let fibre = id.y * 65535u * 64u + id.x;
    if fibre >= grow.fibres { return; }
    let rings = grow.steps + 1u;
    let own = grow.start + fibre * rings;
    let built = fibre * rings;
    var across = vec3<f32>(0.31, 0.77, 0.55);
    var along = vec3<f32>(0.0, 1.0, 0.0);
    for (var ring = 0u; ring < rings; ring++) {
        let at = points[own + ring];
        let before = points[own + max(ring, 1u) - 1u].xyz;
        let after = points[own + min(ring + 1u, grow.steps)].xyz;
        along = unit(after - before, along);
        across = unit(across - along * dot(across, along), frame_of(along)[0]);
        let side = cross(along, across);
        for (var turn = 0u; turn < 3u; turn++) {
            let out = across * cos(f32(turn) * TURN) + side * sin(f32(turn) * TURN);
            let corner = at.xyz + out * (at.w * grow.wide);
            let slot = (built + ring) * 9u + turn * 3u;
            skin[slot] = corner.x;
            skin[slot + 1u] = corner.y;
            skin[slot + 2u] = corner.z;
        }
    }
    for (var piece = 0u; piece < grow.steps; piece++) {
        for (var turn = 0u; turn < 3u; turn++) {
            let a = (built + piece) * 3u + turn;
            let b = (built + piece) * 3u + (turn + 1u) % 3u;
            let slot = (fibre * grow.steps + piece) * 18u + turn * 6u;
            faces[slot] = a;
            faces[slot + 1u] = b;
            faces[slot + 2u] = a + 3u;
            faces[slot + 3u] = b;
            faces[slot + 4u] = b + 3u;
            faces[slot + 5u] = a + 3u;
        }
    }
}

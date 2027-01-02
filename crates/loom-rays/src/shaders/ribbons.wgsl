@group(0) @binding(1) var<storage, read> strands: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read_write> corners: array<f32>;

// Each corner of a fibre's ribbon, where the vertex shader puts it.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= job.span.y {
        return;
    }
    let start = (job.span.x + id.x) * 4u;
    let root = strands[start];
    let ways = strands[start + 1u];
    let rest = strands[start + 2u];
    let paint = strands[start + 3u];
    var own: Strand;
    own.at = bitcast<vec4<f32>>(root);
    own.normal = unpack4x8snorm(ways.x);
    own.direction = unpack4x8snorm(ways.z);
    own.rest = bitcast<vec4<f32>>(rest) * vec4<f32>(1.0, 1.0, 1.0, job.life.x);
    own.colour = vec4<f32>(unpack2x16float(paint.x), unpack2x16float(paint.y));
    own.shape = unpack4x8unorm(paint.z);
    own.tip = unpack4x8snorm(paint.w);
    own.tip.w = f32(job.span.w) / 127.0;
    let many = job.span.w * 2u + 2u;
    for (var i = 0u; i < many; i++) {
        let at = (job.place * vec4<f32>(ribbon(own, i).world, 1.0)).xyz;
        let to = (job.span.z + id.x * many + i) * 3u;
        corners[to] = at.x;
        corners[to + 1u] = at.y;
        corners[to + 2u] = at.z;
    }
}

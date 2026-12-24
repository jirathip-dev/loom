@group(0) @binding(2) var<storage, read> skins: array<u32>;
@group(0) @binding(3) var<storage, read> palette: array<mat4x4<f32>>;
@group(0) @binding(4) var<storage, read_write> bent: array<u32>;

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= figure.counts.x {
        return;
    }
    let source = id.x * CORNER;
    let to = (figure.counts.y + id.x) * CORNER;
    let own = id.x * 5u;
    var bend = mat4x4<f32>();
    for (var i = 0u; i < 4u; i++) {
        let joint = extractBits(skins[own], i * 8u, 8u);
        bend += palette[figure.counts.z + joint] * bitcast<f32>(skins[own + 1u + i]);
    }
    let at = bend * vec4<f32>(floats(rest[source], rest[source + 1u], rest[source + 2u]), 1.0);
    let still = floats(rest[source + 3u], rest[source + 4u], rest[source + 5u]);
    let normal = unit((bend * vec4<f32>(still, 0.0)).xyz, still);
    bent[to] = bitcast<u32>(at.x);
    bent[to + 1u] = bitcast<u32>(at.y);
    bent[to + 2u] = bitcast<u32>(at.z);
    bent[to + 3u] = bitcast<u32>(normal.x);
    bent[to + 4u] = bitcast<u32>(normal.y);
    bent[to + 5u] = bitcast<u32>(normal.z);
    bent[to + 6u] = rest[source + 6u];
    bent[to + 7u] = rest[source + 7u];
    bent[to + 8u] = rest[source + 8u];
}

struct Record {
    place: mat4x4<f32>,
    probe: vec4<u32>,
}

struct Probe {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
}

@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<storage, read> records: array<Record>;
@group(0) @binding(2) var<storage, read> probes: array<Probe>;
@group(0) @binding(3) var<storage, read_write> there: array<u32>;

fn near(p: vec3<f32>) -> f32 {
    return 4e-6 * max(abs(p.x), max(abs(p.y), abs(p.z)));
}

// Whether a ray through the widest triangle of each shape meets that shape: one lost in the building does not.
@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = id.x;
    if own >= arrayLength(&records) {
        return;
    }
    let record = records[own];
    let probe = probes[record.probe.x];
    let a = (record.place * vec4<f32>(probe.a.xyz, 1.0)).xyz;
    let b = (record.place * vec4<f32>(probe.b.xyz, 1.0)).xyz;
    let c = (record.place * vec4<f32>(probe.c.xyz, 1.0)).xyz;
    let across = cross(b - a, c - a);
    let wide = length(across);
    if probe.a.w <= 0.0 || !(wide > 1e-20 && wide < 1e30) {
        there[own] = 1u;
        return;
    }
    let middle = (a + b + c) / 3.0;
    let way = across / wide;
    let aside = 0.01 * sqrt(wide) + 8.0 * near(middle);
    var query: ray_query;
    rayQueryInitialize(&query, world, RayDesc(2u, 0xffu, 0.0, 2.0 * aside, middle + way * aside, -way));
    while rayQueryProceed(&query) {
        if (rayQueryGetCandidateIntersection(&query).instance_custom_data & NUMBER) == own {
            there[own] = 1u;
        }
    }
}

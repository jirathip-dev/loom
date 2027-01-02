struct Probe {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
}

@group(0) @binding(1) var<storage, read> corners: array<f32>;
@group(0) @binding(2) var<storage, read> order: array<u32>;
@group(0) @binding(3) var<storage, read_write> probes: array<Probe>;

const LANES: u32 = 64u;

var<workgroup> widest: array<f32, 64>;
var<workgroup> which: array<u32, 64>;

fn corner(triangle: u32, nth: u32) -> vec3<f32> {
    let at = (job.span.x + order[triangle * 3u + nth]) * job.span.w;
    return vec3<f32>(corners[at], corners[at + 1u], corners[at + 2u]);
}

// The widest of the shape's triangles, for one ray to look for: its area is in `a.w`, and 0 where there is none to hit.
@compute @workgroup_size(64)
fn cs_main(@builtin(local_invocation_index) lane: u32) {
    let all = job.span.y;
    let step = max((all + MOST - 1u) / MOST, 1u);
    var best = 0.0;
    var found = 0u;
    for (var i = lane * step; i < all; i += LANES * step) {
        let a = corner(i, 0u);
        let across = cross(corner(i, 1u) - a, corner(i, 2u) - a);
        let wide = length(across);
        if wide > best && wide < 1e30 {
            best = wide;
            found = i;
        }
    }
    widest[lane] = best;
    which[lane] = found;
    workgroupBarrier();
    if lane != 0u {
        return;
    }
    for (var i = 1u; i < LANES; i++) {
        if widest[i] > best {
            best = widest[i];
            found = which[i];
        }
    }
    probes[job.span.z] = Probe(vec4<f32>(corner(found, 0u), best), vec4<f32>(corner(found, 1u), 0.0), vec4<f32>(corner(found, 2u), 0.0));
}

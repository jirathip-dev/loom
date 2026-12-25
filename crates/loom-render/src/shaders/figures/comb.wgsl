struct Strand {
    at: vec3<f32>,
    length: f32,
    normal: u32,
    rest_normal: u32,
    direction: u32,
    uv: u32,
    rest: vec3<f32>,
    width: f32,
    colour: vec2<u32>,
    shape: u32,
    segments: f32,
}

struct Corner {
    rest: vec3<f32>,
    rest_normal: vec3<f32>,
    uv: vec2<f32>,
    world: vec3<f32>,
    normal: vec3<f32>,
}

const ROOT: u32 = 7u;
const FLOCK: f32 = 2.3;
const BRIGHTEST: f32 = 60000.0;

@group(0) @binding(2) var<storage, read> roots: array<u32>;
@group(0) @binding(3) var<storage, read> bent: array<u32>;
@group(0) @binding(4) var<storage, read_write> strands: array<Strand>;

fn corner(index: u32) -> Corner {
    let r = index * CORNER;
    let b = (figure.counts.w + index) * CORNER;
    let at = floats(bent[b], bent[b + 1u], bent[b + 2u]);
    let normal = floats(bent[b + 3u], bent[b + 4u], bent[b + 5u]);
    let still = unpack4x8unorm(rest[r + 8u]).a;
    var out: Corner;
    out.rest = floats(rest[r], rest[r + 1u], rest[r + 2u]);
    out.rest_normal = floats(rest[r + 3u], rest[r + 4u], rest[r + 5u]);
    out.uv = bitcast<vec2<f32>>(vec2<u32>(rest[r + 6u], rest[r + 7u]));
    out.world = (figure.place * vec4<f32>(posed(at, normal, still, figure.life), 1.0)).xyz;
    out.normal = unit((figure.place * vec4<f32>(normal, 0.0)).xyz, vec3<f32>(0.0, 1.0, 0.0));
    return out;
}

fn hash(at: vec3<u32>) -> vec3<f32> {
    var v = at * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}

fn drift(at: vec3<f32>) -> f32 {
    let low = floor(at);
    let part = smoothstep(vec3<f32>(0.0), vec3<f32>(1.0), at - low);
    let cell = vec3<i32>(low);
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let far = vec3<i32>(i & 1, (i >> 1u) & 1, i >> 2u);
        let share = mix(1.0 - part, part, vec3<f32>(far));
        sum += hash(vec3<u32>(cell + far)).x * share.x * share.y * share.z;
    }
    return sum;
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= figure.counts.x {
        return;
    }
    let own = id.x * ROOT;
    let a = corner(roots[own]);
    let b = corner(roots[own + 1u]);
    let c = corner(roots[own + 2u]);
    let u = bitcast<f32>(roots[own + 3u]);
    let v = bitcast<f32>(roots[own + 4u]);
    let w = 1.0 - u - v;
    let grown = bitcast<f32>(roots[own + 6u]);

    let rest_at = a.rest * w + b.rest * u + c.rest * v;
    let rest_normal = unit(a.rest_normal * w + b.rest_normal * u + c.rest_normal * v, vec3<f32>(0.0, 1.0, 0.0));
    let normal = unit(a.normal * w + b.normal * u + c.normal * v, vec3<f32>(0.0, 1.0, 0.0));

    let chance = hash(vec3<u32>(id.x, id.x >> 8u, 77u));
    let flock = drift(rest_at / (figure.shape.x * FLOCK));
    let curl = figure.shape.z;
    let sweep = ((flock - 0.5) * 4.4 + (chance.x - 0.5) * 2.1) * mix(0.3, 1.0, curl);
    let down = select(vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(rest_normal.y) > 0.94);
    let across = normalize(cross(rest_normal, down));
    let comb = across * sin(sweep) + cross(across, rest_normal) * cos(sweep);

    let e = b.rest - a.rest;
    let f = c.rest - a.rest;
    let grid = vec3<f32>(dot(e, e), dot(e, f), dot(f, f));
    let det = max(grid.x * grid.z - grid.y * grid.y, 1e-20);
    let along = vec2<f32>(dot(comb, e), dot(comb, f));
    let bent_e = b.world - a.world;
    let bent_f = c.world - a.world;
    let turned = bent_e * ((along.x * grid.z - along.y * grid.y) / det)
        + bent_f * ((along.y * grid.x - along.x * grid.y) / det);
    let other = cross(normal, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(normal.x) > 0.7));
    let direction = unit(turned - normal * dot(turned, normal), normalize(other));
    let stretch = sqrt(length(cross(bent_e, bent_f)) / sqrt(det));

    let paint = unpack4x8unorm(roots[own + 5u]).rgb * figure.tint.rgb * (0.80 + 0.26 * chance.y + 0.14 * flock);
    let colour = clamp(paint, vec3<f32>(0.0), vec3<f32>(BRIGHTEST));
    let scale = grown * stretch;
    var out: Strand;
    out.at = a.world * w + b.world * u + c.world * v;
    out.length = figure.shape.x * scale * (0.65 + 0.70 * chance.y + 0.45 * (flock - 0.5));
    out.normal = pack4x8snorm(vec4<f32>(normal, 0.0));
    out.rest_normal = pack4x8snorm(vec4<f32>(rest_normal, 0.0));
    out.direction = pack4x8snorm(vec4<f32>(direction, 0.0));
    out.uv = pack2x16float(a.uv * w + b.uv * u + c.uv * v);
    out.rest = rest_at;
    out.width = max(figure.shape.y * scale * figure.level.x * (0.7 + 0.6 * chance.z), figure.level.y);
    out.colour = vec2<u32>(pack2x16float(colour.rg), pack2x16float(vec2<f32>(colour.b, 1.0)));
    out.shape = pack4x8unorm(vec4<f32>(curl, figure.shape.w, chance.z, figure.life.w));
    out.segments = figure.level.z;
    strands[figure.counts.y + id.x] = out;
}

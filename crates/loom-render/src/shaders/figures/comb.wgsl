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
    tip: u32,
}

struct Worn {
    at: vec3<f32>,
    radius: f32,
    pressed: f32,
    wet: f32,
}

struct Corner {
    rest: vec3<f32>,
    rest_normal: vec3<f32>,
    uv: vec2<f32>,
    blink: vec3<f32>,
    lift: f32,
    posed: vec3<f32>,
    normal: vec3<f32>,
}

const ROOT: u32 = 9u;
const FLOCK: f32 = 2.3;
const LEAST_FLOCK: f32 = 1e-5;
const FURTHEST_CELL: f32 = 1073741824.0;
const LOOSE: f32 = 0.17;
const LONGER: f32 = 1.2;
const WIDER: f32 = 1.6;
const ROUNDING: f32 = 1e-6;
const GATHER: f32 = 1.2;
const MOST_TURN: f32 = 0.6;
const THINNEST_COIL: f32 = 1.0 / 127.0;
const BRIGHTEST: f32 = 60000.0;
const ABOUT_ONE: f32 = 1e-2;
const SHORTEST: f32 = 1e-20;
const LONGEST: f32 = 1e38;

@group(0) @binding(2) var<storage, read> roots: array<u32>;
@group(0) @binding(3) var<storage, read> bent: array<u32>;
@group(0) @binding(4) var<storage, read> skins: array<u32>;
@group(0) @binding(5) var<storage, read> palette: array<mat4x4<f32>>;
@group(0) @binding(6) var<storage, read> worn: array<Worn>;
@group(0) @binding(7) var<storage, read_write> strands: array<Strand>;

fn upright(normal: vec3<f32>) -> vec3<f32> {
    let square = dot(normal, normal);
    if abs(square - 1.0) < ABOUT_ONE {
        return normal;
    }
    let known = square > SHORTEST && square < LONGEST;
    let one_long = normal * inverseSqrt(clamp(square, SHORTEST, LONGEST));
    return select(vec3<f32>(0.0, 1.0, 0.0), one_long, known);
}

fn corner(index: u32) -> Corner {
    let r = index * CORNER;
    let b = (figure.counts.w + index) * CORNER;
    let at = floats(bent[b], bent[b + 1u], bent[b + 2u]);
    let normal = floats(bent[b + 3u], bent[b + 4u], bent[b + 5u]);
    let still = unpack4x8unorm(rest[r + 8u]).a;
    var out: Corner;
    out.rest = floats(rest[r], rest[r + 1u], rest[r + 2u]);
    out.rest_normal = upright(floats(rest[r + 3u], rest[r + 4u], rest[r + 5u]));
    out.uv = bitcast<vec2<f32>>(vec2<u32>(rest[r + 6u], rest[r + 7u]));
    out.blink = normal * ((still - 1.0) * BLINK_REACH * figure.life.z);
    out.lift = max(at.y + out.blink.y, 0.0);
    out.posed = posed(at, normal, still, figure.life);
    out.normal = unit((figure.place * vec4<f32>(upright(normal), 0.0)).xyz, vec3<f32>(0.0, 1.0, 0.0));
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
    let held = clamp(at, vec3<f32>(-FURTHEST_CELL), vec3<f32>(FURTHEST_CELL));
    let low = floor(held);
    let part = smoothstep(vec3<f32>(0.0), vec3<f32>(1.0), held - low);
    let cell = vec3<i32>(low);
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let far = vec3<i32>(i & 1, (i >> 1u) & 1, i >> 2u);
        let share = mix(1.0 - part, part, vec3<f32>(far));
        sum += hash(vec3<u32>(cell + far)).x * share.x * share.y * share.z;
    }
    return sum;
}

fn along_skin(way: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    return way - normal * dot(way, normal);
}

fn any_across(way: vec3<f32>) -> vec3<f32> {
    return normalize(cross(way, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(way.x) > 0.7)));
}

fn carry(way: vec3<f32>, from_normal: vec3<f32>, to_normal: vec3<f32>) -> vec3<f32> {
    return way - (from_normal + to_normal) * (dot(way, to_normal) / (1.0 + dot(from_normal, to_normal)));
}

struct Lock {
    cell: vec3<i32>,
    behind: bool,
    to: vec3<f32>,
    lean: vec3<f32>,
    bend: f32,
}

fn nearest_lock(at: vec3<f32>, normal: vec3<f32>) -> Lock {
    let low = vec3<i32>(floor(at));
    var least = 1e9;
    var out: Lock;
    out.cell = low;
    for (var i = 0; i < 27; i++) {
        let cell = low + vec3<i32>(i % 3, (i / 3) % 3, i / 9) - 1;
        let to = vec3<f32>(cell) + 0.15 + 0.7 * hash(vec3<u32>(cell)) - at;
        let far = dot(to, to);
        if far < least {
            least = far;
            out.cell = cell;
            out.to = to;
        }
    }
    let faces = hash(vec3<u32>(out.cell + 911));
    let round = 6.2831853 * faces.y;
    let up = faces.x * 2.0 - 1.0;
    let pole = vec3<f32>(vec2<f32>(cos(round), sin(round)) * sqrt(max(1.0 - up * up, 0.0)), up).xzy;
    out.behind = dot(pole, normal) < 0.0;
    let facing = select(pole, -pole, out.behind);
    let chance = hash(vec3<u32>(out.cell + select(1777, 2887, out.behind)));
    let turn = 6.2831853 * chance.x;
    let across = any_across(facing);
    let lean = across * cos(turn) + cross(facing, across) * sin(turn);
    out.lean = carry(lean, facing, normal);
    out.bend = chance.y;
    return out;
}

struct Pull {
    by: vec3<f32>,
    size: f32,
}

fn share(index: u32, i: u32) -> f32 {
    return bitcast<f32>(skins[index * 5u + 1u + i]);
}

fn joint(index: u32, i: u32) -> u32 {
    return figure.counts.z + extractBits(skins[index * 5u], i * 8u, 8u);
}

fn alike(one: u32, other: u32) -> bool {
    let a = palette[one];
    let b = palette[other];
    return all(a[0] == b[0]) && all(a[1] == b[1]) && all(a[2] == b[2]) && all(a[3] == b[3]);
}

fn turns(bone: mat4x4<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(bone[0].xyz, bone[1].xyz, bone[2].xyz);
}

fn bent_edge(from_index: u32, to_index: u32, at: vec3<f32>, edge: vec3<f32>) -> Pull {
    if figure.skinned == 0u {
        return Pull(edge, 0.0);
    }
    var out: Pull;
    var joints: array<u32, 8>;
    var more: array<f32, 8>;
    var used = 0u;
    for (var i = 0u; i < 8u; i++) {
        let ends = i >= 4u;
        let index = select(from_index, to_index, ends);
        let part = share(index, i % 4u);
        if part > 0.0 {
            let own = joint(index, i % 4u);
            var slot = 0u;
            while slot < used && !alike(joints[slot], own) {
                slot++;
            }
            if slot == used {
                joints[slot] = own;
                used++;
            }
            more[slot] += select(-part, part, ends);
            if ends {
                out.by += turns(palette[own]) * edge * part;
            }
        }
    }
    var most = 0u;
    for (var slot = 1u; slot < used; slot++) {
        most = select(most, slot, abs(more[slot]) > abs(more[most]));
    }
    let base = palette[joints[most]];
    for (var slot = 0u; slot < used; slot++) {
        if abs(more[slot]) > ROUNDING {
            let own = palette[joints[slot]];
            let turned = (turns(own) - turns(base)) * at;
            let moved = own[3].xyz - base[3].xyz;
            out.by += (turned + moved) * more[slot];
            out.size += (length(turned) + length(moved)) * abs(more[slot]);
        }
    }
    return out;
}

fn alive(a: Corner, b: Corner, edge: Pull) -> Pull {
    let shut = edge.by + (b.blink - a.blink);
    let higher = select(b.lift - a.lift, shut.y, a.lift > 0.0 && b.lift > 0.0);
    let sway = figure.life.y * higher * (a.lift + b.lift);
    let by = shut + vec3<f32>(sin(figure.life.x), 0.0, cos(figure.life.x)) * sway;
    return Pull(by, edge.size + length(a.blink) + length(b.blink));
}

struct Sheet {
    e: vec3<f32>,
    f: vec3<f32>,
    bent_e: vec3<f32>,
    bent_f: vec3<f32>,
    face: vec3<f32>,
    det: f32,
}

fn pulled(sheet: Sheet, way: vec3<f32>) -> vec3<f32> {
    return sheet.bent_e * (dot(cross(way, sheet.f), sheet.face) / sheet.det)
        + sheet.bent_f * (dot(cross(sheet.e, way), sheet.face) / sheet.det);
}

fn face_normal(e: vec3<f32>, f: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let square = unit(cross(unit(e, normal), unit(f, normal)), normal);
    return select(square, -square, dot(square, normal) < 0.0);
}

fn laid(sheet: Sheet, way: vec3<f32>, rest_normal: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let flat = carry(way, rest_normal, face_normal(sheet.e, sheet.f, rest_normal));
    let bent = unit(pulled(sheet, flat), any_across(normal));
    return unit(carry(bent, face_normal(sheet.bent_e, sheet.bent_f, normal), normal), any_across(normal));
}

fn least_stretch(
    e: vec3<f32>,
    f: vec3<f32>,
    bent_e: vec3<f32>,
    bent_f: vec3<f32>,
    flat: f32,
    bent_face: f32,
    reach: vec2<f32>,
) -> f32 {
    let base = max(length(e), 1e-10);
    let high = flat / base;
    let along = bent_e * (high / base);
    let up = bent_f - bent_e * (dot(e, f) / (base * base));
    let half = (dot(along, along) + dot(up, up)) * 0.5;
    let most = max(sqrt(half + length(vec2<f32>(dot(along, along) - half, dot(along, up)))), 1e-20);
    let unsure = ROUNDING * (reach.y + reach.x * (most / high)) * ((length(e) + length(f)) / flat);
    return bent_face / (base * most) - unsure;
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= figure.counts.x {
        return;
    }
    let own = id.x * ROOT;
    let on = vec3<u32>(roots[own], roots[own + 1u], roots[own + 2u]);
    let a = corner(on.x);
    let b = corner(on.y);
    let c = corner(on.z);
    let u = bitcast<f32>(roots[own + 3u]);
    let v = bitcast<f32>(roots[own + 4u]);
    let w = 1.0 - u - v;
    let grown = bitcast<f32>(roots[own + 6u]);
    let number = roots[own + 8u];

    let rest_at = a.rest * w + b.rest * u + c.rest * v;
    let rest_normal = unit(a.rest_normal * w + b.rest_normal * u + c.rest_normal * v, vec3<f32>(0.0, 1.0, 0.0));
    let normal = unit(a.normal * w + b.normal * u + c.normal * v, vec3<f32>(0.0, 1.0, 0.0));

    let chance = hash(vec3<u32>(number, number >> 8u, 77u));
    let flock = drift(rest_at / max(figure.shape.x * FLOCK, LEAST_FLOCK));
    let kind = kind_of(hash(vec3<u32>(number, number >> 8u, 78u)));
    let alone = kind.which != LOCKED;
    let curl = figure.shape.z;
    let combed = ((flock - 0.5) * 4.4 + (chance.x - 0.5) * 2.1) * mix(0.3, 1.0, curl);
    let sweep = select(combed, kind.turn, alone);
    let down = select(vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(rest_normal.y) > 0.94);
    let across = normalize(cross(rest_normal, down));
    let onward = cross(across, rest_normal);

    let e = b.rest - a.rest;
    let f = c.rest - a.rest;
    let face = cross(e, f);
    let det = max(dot(face, face), 1e-20);
    let grows = mat3x3<f32>(figure.place[0].xyz, figure.place[1].xyz, figure.place[2].xyz);
    let pull_e = alive(a, b, bent_edge(on.x, on.y, a.rest, e));
    let pull_f = alive(a, c, bent_edge(on.x, on.z, a.rest, f));
    let bent_e = grows * pull_e.by;
    let bent_f = grows * pull_f.by;
    let sheet = Sheet(e, f, bent_e, bent_f, face, det);
    var bend = chance.z;
    var direction: vec3<f32>;
    let wool = select(figure.level.w, 0.0, alone);
    if wool > 0.0 {
        let lock = nearest_lock(rest_at / wool, rest_normal);
        let aside = cross(rest_normal, lock.lean);
        let lean = laid(sheet, lock.lean, rest_normal, normal);
        let square = cross(normal, lean);
        let side = select(square, -square, dot(laid(sheet, aside, rest_normal, normal), square) < 0.0);
        let turn = clamp(dot(lock.to, aside) * GATHER + (chance.x - 0.5) * 0.5, -MOST_TURN, MOST_TURN);
        direction = lean * cos(turn) + side * sin(turn);
        bend = saturate(0.1 + 0.8 * lock.bend + (chance.z - 0.5) * 0.12);
    } else {
        var comb = across * sin(sweep) + onward * cos(sweep);
        if figure.flags.y != 0u && !alone {
            comb = threaded(sheet, vec2<f32>(b.uv.x - a.uv.x, c.uv.x - a.uv.x), rest_normal, onward, chance.x);
        }
        direction = unit(along_skin(pulled(sheet, comb), normal), any_across(normal));
    }
    let flat = sqrt(det);
    let bent_face = length(cross(bent_e, bent_f));
    let stretch = sqrt(bent_face / flat);
    let largest = max(length(grows[0]), max(length(grows[1]), length(grows[2])));
    let reach = vec2<f32>(
        length(e) + length(f),
        largest * (pull_e.size + pull_f.size) + length(bent_e) + length(bent_f),
    );
    let fair = max(least_stretch(e, f, bent_e, bent_f, flat, bent_face, reach), figure.size);

    let world = (figure.place * vec4<f32>(a.posed * w + b.posed * u + c.posed * v, 1.0)).xyz;
    let varies = 0.65 + 0.70 * chance.y + 0.45 * (flock - 0.5);
    let coil = clamp(sqrt(LOOSE * wool / figure.shape.x), THINNEST_COIL, 1.0);
    var rests = Settled(direction, kind.lean, curl, coil, 1.0, 1.0);
    if figure.flags.x != 0u {
        let long = figure.shape.x * grown * varies * kind.long;
        rests = settled(rests, kind.which, sheet, rest_at, rest_normal, normal, long, world);
    }

    var paint = unpack4x8unorm(roots[own + 5u]).rgb * figure.tint.rgb * (0.80 + 0.26 * chance.y + 0.14 * flock);
    if figure.flags.x != 0u {
        paint *= rests.shade * select(vec3<f32>(1.0), figure.pale.rgb, kind.which == UNDER);
    }
    let colour = clamp(paint, vec3<f32>(0.0), vec3<f32>(BRIGHTEST));
    var out: Strand;
    out.at = world;
    out.length = figure.shape.x * grown * min(stretch, fair * LONGER) * varies * kind.long;
    out.normal = pack4x8snorm(vec4<f32>(normal, select(0.0, max(rests.coil, THINNEST_COIL), wool > 0.0)));
    out.rest_normal = pack4x8snorm(vec4<f32>(rest_normal, 0.0));
    out.direction = pack4x8snorm(vec4<f32>(rests.direction, figure.pale.w));
    out.uv = pack2x16float(a.uv * w + b.uv * u + c.uv * v);
    out.rest = rest_at;
    let wide = grown * min(stretch, fair * WIDER) * figure.level.x * kind.wide;
    out.width = max(figure.shape.y * wide * (0.7 + 0.6 * chance.z), figure.level.y);
    let widest = bitcast<f32>(roots[own + 7u]);
    if widest > 0.0 {
        out.width = min(out.width, widest * min(stretch, fair * LONGER));
    }
    out.colour = vec2<u32>(pack2x16float(colour.rg), pack2x16float(vec2<f32>(colour.b, rests.stands)));
    out.shape = pack4x8unorm(vec4<f32>(rests.curl, rests.lean, bend, figure.life.w));
    out.tip = pack4x8snorm(vec4<f32>(figure.tip.rgb, figure.level.z / 127.0));
    strands[figure.counts.y + id.x] = out;
}

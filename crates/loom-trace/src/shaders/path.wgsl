const BOUNCES: u32 = 96u;
const LAYERS: u32 = 4096u;
const ROUGHENED: f32 = 0.25;
const SMOOTHEST: f32 = 1e-5;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

@group(0) @binding(9) var<storage, read_write> film: array<vec4<f32>>;
@group(0) @binding(10) var<storage, read_write> kept: array<vec4<f32>>;
@group(0) @binding(11) var<storage, read_write> rays: array<u32>;
@group(0) @binding(17) var<storage, read> still: array<u32>;

var<private> most: f32;
var<private> sky_way: vec3<f32>;

fn held(light: vec3<f32>, bounce: u32) -> vec3<f32> {
    if bounce == 0u { return light; }
    return light * min(1.0, most / max(max(light.x, max(light.y, light.z)), 1e-6));
}

// A path's light goes to memory at each bounce: kept in a variable until its neighbours had ended too, one in 40 million was lost.
fn keep(cell: u32, light: vec3<f32>, open: vec3<f32>, solid: f32) {
    kept[2u * cell] = vec4<f32>(light, f32(asked));
    kept[2u * cell + 1u] = vec4<f32>(open, solid);
}

fn spared(chance: f32, share: ptr<function, vec3<f32>>) -> bool {
    let stays = min(max((*share).x, max((*share).y, (*share).z)), 0.95);
    if chance >= stays { return false; }
    *share /= stays;
    return true;
}

// The sunlight in the air on the eye's way from where it was last counted to `to`.
fn aired(way: ptr<function, Way>, to: f32) -> vec3<f32> {
    let begins = (*way).air;
    (*way).air = to;
    return shafts((*way).start + (*way).along * begins, (*way).along, to - begins);
}

struct Met { fibre: bool, strand: Strand, face: Face, a2: f32, at: vec3<f32> }

fn gives(met: ptr<function, Met>, wo: vec3<f32>, wi: vec3<f32>) -> Lobes {
    if (*met).fibre {
        let f = answer((*met).strand, wi);
        return Lobes(f.rgb, f.w);
    }
    return lobes((*met).face, (*met).a2, wo, wi);
}

fn clears(met: ptr<function, Met>, d: vec3<f32>) -> f32 {
    if (*met).fibre { return leave((*met).strand, d); }
    return 0.0;
}

// What the eye met, for the cleanup of the frame: the way it faces, its colour, and for a fibre how it lies in the picture, the same from either end. Beside their sums go those of their squares.
fn noted(cell: u32, met: ptr<function, Met>) {
    var normal = (*met).face.n;
    var colour = (*met).face.base;
    var lies = vec2<f32>(0.0);
    if (*met).fibre {
        let along = (*met).strand.along;
        let at = vec2<f32>(dot(along, view.right.xyz), dot(along, view.up.xyz));
        normal = (*met).strand.normal;
        colour = (*met).strand.paint;
        lies = vec2<f32>(at.x * at.x - at.y * at.y, 2.0 * at.x * at.y);
    }
    film[6u * cell + 2u].w += lies.x;
    film[6u * cell + 3u] += vec4<f32>(normal, select(0.0, 1.0, (*met).fibre));
    film[6u * cell + 4u] += vec4<f32>(colour, lies.y);
    film[6u * cell + 5u] += vec4<f32>(0.0, dot(normal, normal), dot(lies, lies), dot(colour, colour));
}

// The light one lamp of the scene throws on a place and sends on towards `wo`.
fn thrown(met: ptr<function, Met>, wo: vec3<f32>, key: Key) -> vec3<f32> {
    if max(key.light.x, max(key.light.y, key.light.z)) <= 0.0 { return vec3<f32>(0.0); }
    let lobe = gives(met, wo, key.to);
    let fair = select(1.0, key.chance / (key.chance + lobe.chance), key.chance > 0.0 && !(*met).fibre);
    let light = lobe.whole * key.light * fair;
    if max(light.x, max(light.y, light.z)) <= 1e-7 || shut((*met).at, key.to, clears(met, key.to), key.far) {
        return vec3<f32>(0.0);
    }
    return light;
}

fn lit(met: ptr<function, Met>, wo: vec3<f32>, a: vec4<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    if view.counts.x + view.counts.y > 0u { light += thrown(met, wo, key_from((*met).at, a)); }
    if view.counts.z > 0u { light += thrown(met, wo, Key(view.beam.xyz, FAR, beam_at((*met).at), 0.0)); }
    if view.sun_light.w > 0.0 { light += thrown(met, wo, sun_from(chance().xy)); }
    if view.more.x > 0u { light += thrown(met, wo, lamp_from((*met).at, chance())); }
    return light;
}

// How much of a soft spot a thing close behind it leaves: what its own ray meets there, and as far off for the eye as in the draft.
fn eased(way: Way, puff: Hit, at: vec3<f32>, soft: f32, eyed: bool) -> f32 {
    if soft <= 0.0 { return 1.0; }
    let slanted = eyed && view.ends.z > 0.0;
    var on = way;
    on.last = puff;
    if !slanted { on.end = min(way.end, puff.t + soft); }
    let next = meet(&on, SEEN_MESH + SEEN_FIBRE, eyed);
    if next.own == NONE { return 1.0; }
    let there = on.start + on.along * next.t;
    var gap = distance(there, at);
    if slanted { gap = distance(there, view.eye.xyz) - distance(at, view.eye.xyz); }
    return clamp(gap / soft, 0.0, 1.0);
}

// A soft spot: what it adds to a path, and how much of what is behind it is hidden.
fn puffed(face: Face, at: vec3<f32>, way: Way, hit: Hit, eyed: bool) -> vec4<f32> {
    let round = max(1.0 - dot(face.uv, face.uv), 0.0);
    if round <= 0.0 { return vec4<f32>(0.0); }
    var alpha = face.alphas * round * round * eased(way, hit, at, face.look.z, eyed);
    if eyed { alpha *= smoothstep(0.15, 0.6, distance(at, view.eye.xyz)); }
    var around = vec3<f32>(1.0);
    if face.look.y > 0.0 {
        var sun = sun_from(vec2<f32>(0.0));
        if shut(at, sun.to, 0.0, FAR) { sun.light = vec3<f32>(0.0); }
        around = mix(around, view.dome.rgb + sun.light * 0.5 / PI, face.look.y);
    }
    return vec4<f32>(face.base * around * alpha, alpha * (1.0 - face.look.x));
}

// Whether the eye sees nothing solid behind a clear thing that it met, as the depth of the draft tells it.
fn before_the_sky(way: Way, hit: Hit) -> bool {
    var on = way;
    on.last = hit;
    return meet(&on, SEEN_MESH + SEEN_FIBRE, true).own == NONE;
}

// Glass or a ghost: its own light, and how much of it is there.
fn sheered(face: Face, wo: vec3<f32>) -> vec4<f32> {
    let edge = pow(1.0 - clamp(dot(face.n, wo), 0.0, 1.0), 2.5);
    return vec4<f32>(face.glow * mix(1.0, edge, face.look.y), clamp(face.look.x * face.alphas + edge * face.look.y, 0.0, 1.0));
}

// The way from the eye to a place that it sees `along` its ray: with a parallel lens the two differ.
fn from_eye(at: vec3<f32>, along: vec3<f32>) -> vec3<f32> {
    if view.ends.z <= 0.0 { return along; }
    let to = at - view.eye.xyz;
    return to / max(length(to), 1e-6);
}

// Anything that is partly there: its own light, and how much of what is behind it is hidden.
fn layered(face: Face, at: vec3<f32>, way: Way, hit: Hit, eyed: bool) -> vec4<f32> {
    if face.kind == PUFF { return puffed(face, at, way, hit, eyed); }
    if face.kind == FALLING { return fallen(face, at); }
    if eyed { return sheered(face, -from_eye(at, way.along)); }
    return sheered(face, -way.along);
}

// What is clear covers nothing where only the sky is behind it, however much it hides, as in the draft: all its light stands before the sky.
// A path bounces off what is solid. What lets it through is no bounce, and past the last of its `LAYERS` it meets what is solid alone, so that nothing clear ever hides what is behind it.
fn path(first: Way, cell: u32) {
    var way = first;
    var share = vec3<f32>(1.0);
    var last = 0.0;
    var eyed = true;
    var clear = true;
    var rough = false;
    var covers = 1.0;
    var sum = vec3<f32>(0.0);
    var layers = 0u;
    for (var bounce = 0u; bounce < BOUNCES;) {
        let seen = select(SEEN_MESH + SEEN_FIBRE, SEEN_MESH + SEEN_FIBRE + SEEN_SHEER, layers < LAYERS);
        let hit = meet(&way, seen, eyed);
        if hit.own == NONE {
            if eyed { keep(cell, sum + share * aired(&way, way.end), share * beyond(sky_way), 0.0); break; }
            var open = dome(way.along);
            if clear { open = beyond(way.along); }
            open += pane_seen(way.along) * (last / max(last + pane_chance(way.along), 1e-20));
            sum += held(share * open, bounce);
            keep(cell, sum, vec3<f32>(0.0), covers);
            break;
        }
        let at = way.start + way.along * hit.t;
        let wo = -way.along;
        let a = chance();
        let b = chance();
        var met: Met;
        met.at = at;
        met.fibre = records[hit.own].kind == FIBRE;
        var haze = 0.0;
        var air = vec3<f32>(0.0);
        if eyed {
            haze = hazed(at);
            air = haze * haze_towards(from_eye(at, way.along));
            sum += share * aired(&way, hit.t);
        }
        if met.fibre {
            met.strand = strand(hit, at, wo);
        } else {
            met.face = face_of(hit, at, wo);
            met.at = met.face.at;
            if met.face.behind && met.face.kind == SHEER {
                way.last = hit;
                layers++;
                continue;
            }
            if met.face.kind == SHEER || met.face.kind == PUFF || met.face.kind == FALLING {
                let layer = layered(met.face, at, way, hit, eyed);
                sum += held(share * layer.rgb * (1.0 - haze), bounce);
                if chance().x >= layer.w {
                    keep(cell, sum, vec3<f32>(0.0), select(covers, 0.0, eyed));
                    way.last = hit;
                    layers++;
                    continue;
                }
                if eyed && before_the_sky(way, hit) { covers = 0.0; }
                if met.face.kind != SHEER {
                    keep(cell, sum + share * air, vec3<f32>(0.0), covers);
                    break;
                }
                met.face.glow = vec3<f32>(0.0);
            }
            met.a2 = max(met.face.alpha * met.face.alpha, select(SMOOTHEST, ROUGHENED, rough));
        }
        if eyed {
            most = view.caps.x * select(1.0, view.caps.y, !met.fibre && met.face.alpha > 0.5 && met.face.gloss <= 0.0);
            noted(cell, &met);
        }
        sum += share * air;
        share *= 1.0 - haze;
        var light = lit(&met, wo, a);
        if !met.fibre { light += met.face.glow; }
        sum += held(share * light, bounce);
        keep(cell, sum, vec3<f32>(0.0), covers);
        var next: vec3<f32>;
        if met.fibre { next = onward(met.strand, b); } else { next = leaves(met.face, met.a2, wo, b); }
        let f = gives(&met, wo, next);
        if f.chance <= select(1e-6, 0.0, met.fibre) { break; }
        share *= f.whole / f.chance;
        last = select(f.chance, 0.0, met.fibre);
        clear = !met.fibre && met.a2 < 0.02 && b.z < mirrored(met.face);
        rough = rough || !clear;
        eyed = false;
        way = Way(met.at, next, clears(&met, next), FAR, NOTHING, 0.0);
        if bounce > 3u && !spared(a.z, &share) { break; }
        bounce++;
    }
}

// The way of a parallel lens from a place `aside` the eye. The sky behind it is the one that the eye has there at the far plane, as in the draft.
fn parallel_from(aside: vec3<f32>, lens: vec3<f32>) -> Way {
    let foot = view.eye.xyz + aside;
    let along = normalize(view.ahead.xyz * view.right.w - lens);
    let sees = view.ends.xy / max(dot(along, view.ahead.xyz), 1e-6);
    sky_way = from_eye(foot + view.ahead.xyz * view.ends.y, along);
    return Way(foot + lens + along * sees.x, along, 0.0, min(sees.y - sees.x, FAR), NOTHING, -sees.x);
}

fn seen_from(id: vec2<u32>) -> Way {
    let u = chance();
    let size = vec2<f32>(view.size.xy);
    let at = (vec2<f32>(id) + u.xy - 0.5 * size) / (0.5 * size.y);
    let look = view.ahead.xyz + (view.right.xyz * at.x - view.up.xyz * at.y) * view.up.w;
    let lens = (view.right.xyz * round_of(u.w).x + view.up.xyz * round_of(u.w).y) * (view.eye.w * sqrt(u.z));
    if view.ends.z > 0.0 { return parallel_from(look - view.ahead.xyz, lens); }
    let along = normalize(look * view.right.w - lens);
    let sees = view.ends.xy / max(dot(along, view.ahead.xyz), 1e-6);
    sky_way = along;
    return Way(view.eye.xyz + lens + along * sees.x, along, 0.0, min(sees.y - sees.x, FAR), NOTHING, -sees.x);
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= view.size.x || id.y >= view.size.y { return; }
    let cell = id.y * view.size.x + id.x;
    if still[cell] == 0u { return; }
    place = vec3<u32>(id.xy, view.size.z);
    path(seen_from(id.xy), cell);
    let light = kept[2u * cell];
    let open = kept[2u * cell + 1u];
    let whole = light.xyz + open.xyz;
    film[6u * cell] += vec4<f32>(light.xyz, open.w);
    film[6u * cell + 1u] += vec4<f32>(open.xyz, dot(light.xyz * light.xyz + open.xyz * open.xyz, LUMA));
    film[6u * cell + 2u] += vec4<f32>(light.xyz * (1.0 - open.w), 0.0);
    film[6u * cell + 5u].x += dot(whole * whole, LUMA);
    rays[cell] += u32(light.w);
}

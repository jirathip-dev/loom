struct Hit { t: f32, own: u32, piece: u32, share: vec2<f32> }

const NOTHING: Hit = Hit(FAR, NONE, 0u, vec2<f32>(0.0));

fn owner(custom: u32, primitive: u32) -> vec2<u32> {
    if records[custom].kind == FIBRE { return vec2<u32>(custom, primitive / FACES); }
    let pieces = records[custom].pieces;
    return vec2<u32>(custom + primitive / pieces, primitive % pieces);
}

// Whether a ray comes to a face of a mesh from its back.
fn behind(hit: Hit, d: vec3<f32>) -> bool {
    if hit.own == NONE || records[hit.own].kind == FIBRE { return false; }
    let a = point_of(hit.own, hit.piece, 0u).at;
    let b = point_of(hit.own, hit.piece, 1u).at;
    let c = point_of(hit.own, hit.piece, 2u).at;
    return dot(cross(b - a, c - a), d) > 0.0;
}

// A ray from `start`, which misses fibres up to `least` and ends at `end`, the `last` thing that let it through, and up to where the light in its `air` is counted.
struct Way { start: vec3<f32>, along: vec3<f32>, least: f32, end: f32, last: Hit, air: f32 }

// The things on a ray are in the order of their distance, and those at one distance in the order of their owners and pieces.
fn comes_after(hit: Hit, last: Hit) -> bool {
    if hit.own == last.own && hit.piece == last.piece { return false; }
    if hit.t != last.t { return hit.t > last.t; }
    return hit.own > last.own || (hit.own == last.own && hit.piece > last.piece);
}

// Two pieces met at exactly the same distance: the lowest has the hit, however the tree was built. With `fronts` a face seen from its back has none.
fn settle(o: vec3<f32>, d: vec3<f32>, mask: u32, fronts: bool, hit: ptr<function, Hit>) {
    let t = (*hit).t;
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(2u, mask, t * 0.999999, t * 1.000001, o, d));
    while rayQueryProceed(&query) {
        let near = rayQueryGetCandidateIntersection(&query);
        if near.t != t { continue; }
        let at = owner(near.instance_custom_data, near.primitive_index);
        if at.x < (*hit).own || (at.x == (*hit).own && at.y < (*hit).piece) {
            let own = Hit(t, at.x, at.y, near.barycentrics);
            if !fronts || !behind(own, d) { *hit = own; }
        }
    }
}

fn nearest(o: vec3<f32>, d: vec3<f32>, mask: u32, least: f32, most: f32) -> Hit {
    if least >= most { return NOTHING; }
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(0u, mask, least, most, o, d));
    while rayQueryProceed(&query) {}
    let got = rayQueryGetCommittedIntersection(&query);
    if got.kind == 0u { return NOTHING; }
    let at = owner(got.instance_custom_data, got.primitive_index);
    var hit = Hit(got.t, at.x, at.y, got.barycentrics);
    settle(o, d, mask, false, &hit);
    return hit;
}

// `nearest` among all but the faces that a ray comes to from the back, however many of those are in its way.
fn nearest_front(o: vec3<f32>, d: vec3<f32>, mask: u32, least: f32, most: f32) -> Hit {
    if least >= most { return NOTHING; }
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(2u, mask, least, most, o, d));
    while rayQueryProceed(&query) {
        let near = rayQueryGetCandidateIntersection(&query);
        let at = owner(near.instance_custom_data, near.primitive_index);
        if !behind(Hit(near.t, at.x, at.y, near.barycentrics), d) { rayQueryConfirmIntersection(&query); }
    }
    let got = rayQueryGetCommittedIntersection(&query);
    if got.kind == 0u { return NOTHING; }
    let at = owner(got.instance_custom_data, got.primitive_index);
    var hit = Hit(got.t, at.x, at.y, got.barycentrics);
    settle(o, d, mask, true, &hit);
    return hit;
}

// The first thing within `off` of the last one on a way that comes after it, by looking at each one there.
fn close_after(way: Way, mask: u32, fronts: bool, off: f32) -> Hit {
    var first = NOTHING;
    let begins = max(way.last.t - off, 0.0);
    let ends = min(way.last.t + off, way.end);
    if begins >= ends { return first; }
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(2u, mask, begins, ends, way.start, way.along));
    while rayQueryProceed(&query) {
        let near = rayQueryGetCandidateIntersection(&query);
        let at = owner(near.instance_custom_data, near.primitive_index);
        let own = Hit(near.t, at.x, at.y, near.barycentrics);
        if !comes_after(own, way.last) || (first.own != NONE && !comes_after(first, own)) { continue; }
        if own.t < way.least && records[own.own].kind == FIBRE { continue; }
        if !fronts || !behind(own, way.along) { first = own; }
    }
    return first;
}

// The next thing of `mask` that a ray meets. A ray that leaves a fibre misses other fibres up to `least`, and no mesh: its root stands on one. The eye's ray goes through a mesh it comes to from the back.
// What is close behind the last thing is found from the same start, by the same distances, so none is passed over or met twice. Where nothing is close, the ray starts again in the middle of that room, for a search from far off looks at all that is behind it too.
fn meet(way: ptr<function, Way>, mask: u32, eyed: bool) -> Hit {
    if (*way).last.own != NONE {
        let off = off_by((*way).start + (*way).along * (*way).last.t, (*way).start);
        let close = close_after(*way, mask, eyed, off);
        if close.own != NONE { return close; }
        let on = (*way).last.t + 0.5 * off;
        (*way).start += (*way).along * on;
        (*way).least = max((*way).least - on, 0.0);
        (*way).end -= on;
        (*way).air -= on;
        (*way).last = NOTHING;
    }
    let o = (*way).start;
    let d = (*way).along;
    let near = nearest(o, d, mask & ~SEEN_FIBRE, 0.0, (*way).least);
    if near.own != NONE { return near; }
    let hit = nearest(o, d, mask, (*way).least, (*way).end);
    if !eyed || !behind(hit, d) { return hit; }
    return nearest_front(o, d, mask, (*way).least, (*way).end);
}

fn stops(o: vec3<f32>, d: vec3<f32>, mask: u32, least: f32, most: f32) -> bool {
    if least >= most { return false; }
    var query: ray_query;
    asked += 1u;
    rayQueryInitialize(&query, world, RayDesc(4u, mask, least, most, o, d));
    while rayQueryProceed(&query) {}
    return rayQueryGetCommittedIntersection(&query).kind != 0u;
}

fn shut(o: vec3<f32>, d: vec3<f32>, least: f32, most: f32) -> bool {
    return stops(o, d, CASTS_MESH, 0.0, min(least, most)) || stops(o, d, CASTS_MESH + CASTS_FIBRE, least, most);
}

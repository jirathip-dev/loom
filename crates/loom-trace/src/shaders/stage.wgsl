enable wgpu_ray_query;

struct View {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    ahead: vec4<f32>,
    ends: vec4<f32>,
    size: vec4<u32>,
    counts: vec4<u32>,
    caps: vec4<f32>,
    dome: vec4<f32>,
    glow: vec4<f32>,
    glow_light: vec4<f32>,
    floor: vec4<f32>,
    pane: vec4<f32>,
    pane_light: vec4<f32>,
    beam: vec4<f32>,
    beam_light: vec4<f32>,
    beam_at: vec4<f32>,
    beam_right: vec4<f32>,
    beam_up: vec4<f32>,
    sun: vec4<f32>,
    sun_light: vec4<f32>,
    haze: vec4<f32>,
    haze_colour: vec4<f32>,
    weather: vec4<f32>,
    more: vec4<u32>,
    balls: array<vec4<f32>, 16>,
}

struct Record {
    place: array<vec4<f32>, 3>,
    tint: vec4<f32>,
    kind: u32,
    paint: u32,
    first: u32,
    corners: u32,
    posed: u32,
    pieces: u32,
    trial: u32,
    steps: u32,
    look: vec4<f32>,
    tip: vec4<f32>,
}

struct Surface {
    colour: vec4<f32>,
    glow: vec4<f32>,
    sheen: vec4<f32>,
    more: vec4<f32>,
    deep: vec4<f32>,
    foam: vec4<f32>,
    kind: vec4<u32>,
}

struct Lamp {
    at: vec4<f32>,
    light: vec4<f32>,
    more: vec4<f32>,
}

struct Decal {
    up: vec4<f32>,
    inverse: array<vec4<f32>, 3>,
    colour: vec4<f32>,
    look: vec4<f32>,
}

const PI: f32 = 3.14159265;
const NONE: u32 = 0xffffffffu;
const MESH: u32 = 1u;
const FIBRE: u32 = 2u;
const FACES: u32 = 6u;
const CORNER: u32 = 9u;
const FAR: f32 = 1e6;
const SEEN_MESH: u32 = 1u;
const CASTS_MESH: u32 = 2u;
const SEEN_FIBRE: u32 = 4u;
const CASTS_FIBRE: u32 = 8u;
const SEEN_SHEER: u32 = 16u;
const SOLID: u32 = 0u;
const SHEER: u32 = 1u;
const PUFF: u32 = 2u;
const WATER: u32 = 3u;
const FALLING: u32 = 4u;

@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<uniform> view: View;
@group(0) @binding(2) var<storage, read> records: array<Record>;
@group(0) @binding(3) var<storage, read> corners: array<u32>;
@group(0) @binding(4) var<storage, read> indices: array<u32>;
@group(0) @binding(5) var<storage, read> posed_corners: array<f32>;
@group(0) @binding(6) var<storage, read> surfaces: array<Surface>;
@group(0) @binding(7) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read> colours: array<vec4<f32>>;
@group(0) @binding(12) var<storage, read> pictures: array<vec4<u32>>;
@group(0) @binding(13) var<storage, read> texels: array<u32>;
@group(0) @binding(14) var<storage, read> lamps: array<Lamp>;
@group(0) @binding(15) var<storage, read> decals: array<Decal>;
@group(0) @binding(16) var<storage, read> sky: array<vec4<f32>>;

fn placed(own: u32, at: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(at, 1.0);
    return vec3<f32>(dot(records[own].place[0], p), dot(records[own].place[1], p), dot(records[own].place[2], p));
}

fn turned(own: u32, way: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(way, 0.0);
    return vec3<f32>(dot(records[own].place[0], p), dot(records[own].place[1], p), dot(records[own].place[2], p));
}

struct Point {
    at: vec3<f32>,
    normal: vec3<f32>,
    rest: vec3<f32>,
    rest_normal: vec3<f32>,
    uv: vec2<f32>,
    colour: vec4<f32>,
}

fn numbers(i: u32) -> vec3<f32> {
    return bitcast<vec3<f32>>(vec3<u32>(corners[i], corners[i + 1u], corners[i + 2u]));
}

fn point_of(own: u32, piece: u32, which: u32) -> Point {
    let index = indices[records[own].first + piece * 3u + which];
    let c = (records[own].corners + index) * CORNER;
    var out: Point;
    out.rest = numbers(c);
    out.rest_normal = numbers(c + 3u);
    out.uv = bitcast<vec2<f32>>(vec2<u32>(corners[c + 6u], corners[c + 7u]));
    out.colour = unpack4x8unorm(corners[c + 8u]) * records[own].tint;
    if records[own].posed == NONE {
        out.at = placed(own, out.rest);
        out.normal = turned(own, out.rest_normal);
    } else {
        let p = (records[own].posed + index) * 6u;
        out.at = vec3<f32>(posed_corners[p], posed_corners[p + 1u], posed_corners[p + 2u]);
        out.normal = vec3<f32>(posed_corners[p + 3u], posed_corners[p + 4u], posed_corners[p + 5u]);
    }
    out.normal = normalize(select(out.normal, vec3<f32>(0.0, 1.0, 0.0), dot(out.normal, out.normal) < 1e-30));
    return out;
}

fn fibre_point(own: u32, piece: u32) -> u32 {
    let along = records[own].steps;
    return records[own].first + piece / along * (along + 1u) + piece % along;
}

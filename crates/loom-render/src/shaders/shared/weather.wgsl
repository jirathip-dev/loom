@group(2) @binding(8) var cover: texture_depth_2d;

const LOW: f32 = 0.4;
const CLEAR: f32 = 0.2;
const SNOW: vec3<f32> = vec3<f32>(0.60, 0.67, 0.77);
const RING_CELL: f32 = 0.42;
const RING_LIGHT: f32 = 0.9;

struct Ground {
    n: vec3<f32>,
    base: vec3<f32>,
    rough: f32,
    white: f32,
    pool: f32,
    ring: vec2<f32>,
}

fn scattered(at: vec2<f32>) -> vec3<f32> {
    var p = fract(vec3<f32>(at.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.xxy + p.yzz) * p.zyx);
}

fn hills(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let f = at - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let near = mix(scattered(cell).x, scattered(cell + vec2<f32>(1.0, 0.0)).x, u.x);
    let far = mix(scattered(cell + vec2<f32>(0.0, 1.0)).x, scattered(cell + 1.0).x, u.x);
    return mix(near, far, u.y);
}

fn patches(at: vec2<f32>) -> f32 {
    return 0.62 * hills(at * 0.45) + 0.26 * hills(at * 1.3 + 17.0) + 0.12 * hills(at * 4.1 + 5.0);
}

// How much of the sky straight above reaches a surface that faces `up`, 0 under a roof and on what faces down. It is looked for CLEAR off the surface, past its own edge in the map. What is lower than LOW above a level place shelters nothing there; a wall has no such lift, so it stays dry right up to a thin roof.
fn open_above(world: vec3<f32>, up: vec3<f32>) -> f32 {
    let faces = smoothstep(-0.5, 0.0, up.y);
    if faces <= 0.0 {
        return 0.0;
    }
    let lift = (LOW - CLEAR) * smoothstep(0.5, 0.9, up.y);
    let at = effects.above * vec4<f32>(world + up * CLEAR + vec3<f32>(0.0, lift, 0.0), 1.0);
    let uv = vec2<f32>(0.5 + 0.5 * at.x, 0.5 - 0.5 * at.y);
    let rim = max(abs(at.x), abs(at.y));
    if rim >= 1.0 || at.z >= 1.0 {
        return faces;
    }
    let texel = 1.0 / vec2<f32>(textureDimensions(cover));
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let aside = vec2<f32>(f32(i % 2), f32(i / 2)) * 2.4 - 1.2;
        sum += textureSampleCompareLevel(cover, shadow_sampler, uv + aside * texel, at.z);
    }
    return faces * mix(sum / 4.0, 1.0, smoothstep(0.9, 1.0, rim));
}

// The slope of rings that spread from drops, two sheets of them, each cell's drop at another place each time.
fn rings(at: vec2<f32>, away: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    for (var sheet = 0; sheet < 2; sheet++) {
        let moved = at / RING_CELL + f32(sheet) * vec2<f32>(7.31, 3.77);
        let cell = floor(moved);
        let own = scattered(cell + f32(sheet) * 91.0);
        let times = floor(mix(3900.0, 5900.0, own.y));
        let turns = frame.towards.w / TIME_WRAP_SECS * times + own.x;
        let which = floor(turns) - times * floor(turns / times);
        let drop = scattered(cell + vec2<f32>(which * 1.7, which * 0.9 + 13.0));
        if drop.z > effects.weather.x * 1.1 {
            continue;
        }
        let age = fract(turns);
        let from_drop = moved - cell - mix(vec2<f32>(0.32), vec2<f32>(0.68), drop.xy);
        let far = length(from_drop);
        let edge = far - age * 0.3;
        let ring = sin(edge * 62.0) * exp(-edge * edge * 320.0) * (1.0 - age) * (1.0 - age);
        slope += from_drop / max(far, 1e-3) * ring;
    }
    return slope * 0.7 / (1.0 + away * away * 0.0008);
}

fn ring_light(slope: vec2<f32>) -> vec3<f32> {
    return (frame.sky.rgb + frame.ambient.rgb) * dot(slope, vec2<f32>(-0.6, -0.8)) * RING_LIGHT;
}

fn dappled(world: vec3<f32>) -> vec2<f32> {
    if effects.weather.x <= 0.0 {
        return vec2<f32>(0.0);
    }
    return rings(world.xz, distance(world, frame.eye.xyz)) * open_above(world, vec3<f32>(0.0, 1.0, 0.0));
}

fn weathered(world: vec3<f32>, up: vec3<f32>, n: vec3<f32>, base: vec3<f32>, rough: f32) -> Ground {
    let wet = effects.weather.z;
    let lying = effects.weather.w;
    if wet + lying <= 0.0 {
        return Ground(n, base, rough, 0.0, 0.0, vec2<f32>(0.0));
    }
    var white = 0.0;
    if lying > 0.0 {
        // The patches move a place by a quarter at most, so they are only worked out where that decides it.
        let least = 1.28 + 0.4 * (1.0 - HOLDS) - lying * (0.62 + 0.31 * lying);
        var hold = 0.75 * up.y + 0.25 * n.y;
        if hold > least - 0.25 && hold < least + 0.39 {
            hold += (patches(world.xz) - 0.5) * 0.5;
        }
        white = smoothstep(least, least + 0.14, hold) * min(lying * 8.0, 1.0) * sqrt(HOLDS);
    }
    if wet + white <= 0.0 {
        return Ground(n, base, rough, 0.0, 0.0, vec2<f32>(0.0));
    }
    let open = open_above(world, up);
    if open <= 0.0 {
        return Ground(n, base, rough, 0.0, 0.0, vec2<f32>(0.0));
    }
    white *= open;
    let level = smoothstep(0.9, 0.975, up.y) * HOLDS * open * (1.0 - white);
    var pool = 0.0;
    var bank = 0.0;
    if wet * level > 0.0 {
        let sunk = 0.7 * hills(world.xz * 0.8 + 31.0) + 0.3 * hills(world.xz * 2.3 + 11.0);
        let deep = 1.06 - 0.4 * wet;
        pool = smoothstep(deep, deep + 0.025, sunk) * level;
        bank = smoothstep(deep - 0.1, deep, sunk) * level;
    }
    let soaked = wet * open * (1.0 - white);
    var out: Ground;
    out.base = mix(base * (1.0 - 0.4 * soaked) * (1.0 - 0.3 * bank) * (1.0 - 0.6 * pool), SNOW, white);
    let alpha = mix(rough * rough * (1.0 - 0.6 * soaked), 0.02, pool);
    out.rough = sqrt(mix(alpha, 0.4, white));
    out.white = white;
    var still = up;
    if pool > 0.0 {
        out.ring = rings(world.xz, distance(world, frame.eye.xyz)) * pool;
        still = vec3<f32>(-out.ring.x, 1.0, -out.ring.y);
    }
    out.n = normalize(mix(mix(n, up, 0.65 * white), still, pool));
    out.pool = pool;
    return out;
}

fn pooled(colour: vec3<f32>, at: vec2<f32>, world: vec3<f32>, v: vec3<f32>, ground: Ground) -> vec3<f32> {
    if ground.pool <= 0.0 {
        return colour;
    }
    let along = reflect(-v, ground.n);
    let horizon = select(frame.sky.rgb, frame.horizon.rgb, any(frame.horizon.rgb > vec3<f32>(0.0)));
    let sky = mix(horizon, frame.sky.rgb, sqrt(clamp(along.y, 0.0, 1.0)));
    // A puddle lies level, however its rings tilt the ray.
    let seen = in_water(at, world, vec3<f32>(0.0, 1.0, 0.0), along);
    let share = 0.3 + 0.7 * pow(1.0 - clamp(dot(ground.n, v), 0.0, 1.0), 5.0);
    let shown = mix(colour, mix(sky, seen.rgb, seen.a), share * ground.pool);
    return max(shown + ring_light(ground.ring), vec3<f32>(0.0));
}

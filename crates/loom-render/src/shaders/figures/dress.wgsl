struct Kind {
    which: u32,
    long: f32,
    wide: f32,
    lean: f32,
    turn: f32,
}

struct Settled {
    direction: vec3<f32>,
    lean: f32,
    curl: f32,
    coil: f32,
    stands: f32,
    shade: f32,
}

struct Touched {
    pressed: f32,
    wet: f32,
    away: vec3<f32>,
}

const LOCKED: u32 = 0u;
const UNDER: u32 = 1u;
const STRAY: u32 = 2u;
const STANDING: u32 = 3u;
const MOST_TILT: f32 = 0.97;
const FLATTEST: f32 = 0.98;
const IN_WIND: f32 = 0.22;
const WET_DRAW: f32 = 0.7;
const WET_DARK: f32 = 0.45;
const LEFT_STANDING: f32 = 0.15;

fn kind_of(chance: vec3<f32>) -> Kind {
    let shares = figure.kinds;
    let turn = 6.2831853 * chance.z;
    if figure.flags.x == 0u || chance.x >= shares.z + shares.x + shares.y {
        return Kind(LOCKED, 1.0, 1.0, figure.shape.w, 0.0);
    }
    if chance.x < shares.z {
        return Kind(UNDER, shares.w, 1.0, leaning(0.20 + 0.36 * chance.y), turn);
    }
    if chance.x < shares.z + shares.x {
        return Kind(STRAY, 1.6, 0.72, leaning(0.30 + 0.34 * chance.y), turn);
    }
    return Kind(STANDING, 0.5, 0.55, leaning(0.28 + 0.38 * chance.y), turn);
}

fn leaning(rise: f32) -> f32 {
    return saturate((1.0 - rise) / 0.8);
}

fn blown(at: vec2<f32>) -> vec2<f32> {
    var parts: array<f32, 3>;
    var wave = 0.0;
    for (var i = 0; i < 3; i++) {
        let own = figure.waves[i];
        parts[i] = sin(dot(own.xy, at) - own.z);
        wave += parts[i] * own.w;
    }
    let along = figure.push.xy;
    let aside = vec2<f32>(-along.y, along.x) * (parts[1] * parts[2] * figure.push.w);
    return along * (1.0 + figure.push.z * wave) + aside;
}

fn touched(at: vec3<f32>, normal: vec3<f32>) -> Touched {
    var out: Touched;
    for (var i = 0u; i < figure.worn.y; i++) {
        let own = worn[figure.worn.x + i];
        let from_middle = at - own.at;
        let far = length(from_middle) / own.radius;
        let much = 1.0 - smoothstep(0.5, 1.0, far);
        out.wet = max(out.wet, much * own.wet);
        if much * own.pressed > out.pressed {
            out.pressed = much * own.pressed;
            out.away = along_skin(from_middle, normal) / own.radius;
        }
    }
    return out;
}

fn threaded(sheet: Sheet, u: vec2<f32>, normal: vec3<f32>, onward: vec3<f32>, chance: f32) -> vec3<f32> {
    let slope = (cross(sheet.f, sheet.face) * u.x + cross(sheet.face, sheet.e) * u.y) / sheet.det;
    let along = unit(along_skin(slope, normal), onward);
    let turn = figure.tip.w + (chance - 0.5) * figure.shape.z;
    return along * cos(turn) + cross(normal, along) * sin(turn);
}

fn settled(
    own: Settled,
    which: u32,
    sheet: Sheet,
    at: vec3<f32>,
    rest_normal: vec3<f32>,
    normal: vec3<f32>,
    long: f32,
    world: vec3<f32>,
) -> Settled {
    var out = own;
    let size = figure.tuft.x;
    let lock = nearest_lock(at / size, rest_normal);
    let here = touched(at, rest_normal);
    let rise = mix(1.0, 0.2, own.lean);
    let run = sqrt(max(1.0 - rise * rise, 0.0));
    var tilt = own.direction * run;
    let draw = max(select(0.0, figure.tuft.y, which == LOCKED), here.wet * WET_DRAW);
    let to = along_skin(lock.to, rest_normal) * (size / max(long, 1e-6));
    let far = length(to);
    if draw > 0.0 && far > 1e-6 {
        tilt += laid(sheet, to / far, rest_normal, normal) * (min(far, MOST_TILT) * draw);
    }
    let push = blown(world.xz) * (IN_WIND * (1.0 - figure.tuft.w) * (1.0 - 0.6 * here.wet));
    tilt += along_skin(vec3<f32>(push.x, 0.0, push.y), normal);
    let most = max(run, MOST_TILT);
    tilt *= most / max(length(tilt), most);
    if here.pressed > 0.0 {
        let out_of = length(here.away);
        var flat = tilt;
        if out_of > 1e-6 {
            flat += laid(sheet, here.away / out_of, rest_normal, normal) * (2.0 * out_of);
        }
        tilt = mix(tilt, unit(flat, own.direction) * FLATTEST, here.pressed);
    }
    out.direction = unit(tilt, own.direction);
    out.lean = leaning(sqrt(max(1.0 - dot(tilt, tilt), 0.0)));
    out.curl = own.curl * (1.0 - 0.6 * here.wet) * (1.0 - 0.7 * here.pressed);
    out.coil = own.coil * (1.0 - 0.4 * here.pressed);
    out.stands = mix(1.0, LEFT_STANDING, here.pressed);
    let tone = hash(vec3<u32>(lock.cell + 914)).x - 0.5;
    out.shade = (1.0 + figure.tuft.z * tone) * (1.0 - WET_DARK * here.wet);
    return out;
}

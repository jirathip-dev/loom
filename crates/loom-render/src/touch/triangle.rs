use glam::DVec3;

/// Corners of 32 bits a side, held in 64, so that what is worked out from them is as right as they are.
pub type Triangle = [DVec3; 3];
pub type Share = [f64; 2];

const FLAT: f64 = 1e-30;
const SLIVER: f64 = 1e-14;

/// The nearest places of two triangles, as the share of each one's corners, and the square of what is between them.
#[derive(Clone, Copy, Debug)]
pub struct Between {
    pub shares: [Share; 2],
    pub squared: f64,
}

pub fn over(of: &Triangle, [second, third]: Share) -> DVec3 {
    let [a, b, c] = *of;
    a + (b - a) * second + (c - a) * third
}

pub fn edges(of: &Triangle) -> [(DVec3, DVec3); 3] {
    let [a, b, c] = *of;
    [(a, b), (b, c), (c, a)]
}

fn on_edge(edge: usize, along: f64) -> Share {
    match edge {
        0 => [along, 0.0],
        1 => [1.0 - along, along],
        _ => [0.0, 1.0 - along],
    }
}

/// The way a triangle faces, as long as twice its area.
pub fn across(of: &Triangle) -> DVec3 {
    let [a, b, c] = *of;
    (b - a).cross(c - a)
}

/// How many times longer `now` is than `still` in the direction that it is pulled least; 0 for one with no width.
pub fn least_stretch(still: &Triangle, now: &Triangle) -> f64 {
    let flat = across(still);
    if thin(still, flat) {
        return 0.0;
    }
    let [[base, side], [long, wide]] = [still, now].map(|[a, b, c]| [*b - *a, *c - *a]);
    let along = long / base.length();
    let skew = side.dot(base) / base.length_squared();
    let up = (wide - long * skew) * (base.length() / flat.length());
    let half = f64::midpoint(along.length_squared(), up.length_squared());
    let most = (half + (along.length_squared() - half).hypot(along.dot(up))).sqrt();
    if most > 0.0 {
        along.cross(up).length() / most
    } else {
        0.0
    }
}

fn narrower(of: &Triangle, across: DVec3, share: f64) -> bool {
    let sides = edges(of).map(|(from, to)| from.distance_squared(to));
    let long = sides.into_iter().fold(0.0, f64::max);
    across.length_squared() <= share * long * long
}

/// Whether a triangle, whose `across` is given, has no width that 64 bits can tell, whichever corner comes first.
pub fn thin(of: &Triangle, across: DVec3) -> bool {
    narrower(of, across, FLAT)
}

fn straight_over(point: DVec3, of: &Triangle, across: DVec3) -> Option<Share> {
    if thin(of, across) {
        return None;
    }
    let [a, b, c] = *of;
    let size = across.length_squared();
    let to = point - a;
    let second = to.cross(c - a).dot(across) / size;
    let third = (b - a).cross(to).dot(across) / size;
    (second >= 0.0 && third >= 0.0 && second + third <= 1.0).then_some([second, third])
}

/// How far along a line the place nearest to a point is, from 0 to 1.
pub fn along(p: DVec3, from: DVec3, to: DVec3) -> f64 {
    let way = to - from;
    let long = way.length_squared();
    if long <= f64::MIN_POSITIVE {
        return 0.0;
    }
    ((p - from).dot(way) / long).clamp(0.0, 1.0)
}

/// The place of a triangle nearest to a point, and the square of the way there.
pub fn nearest(p: DVec3, of: &Triangle) -> (Share, f64) {
    let far = |share| p.distance_squared(over(of, share));
    let up = across(of);
    let mut best = ([0.0, 0.0], f64::INFINITY);
    if let Some(share) = straight_over(p, of, up) {
        best = (share, far(share));
        if !narrower(of, up, SLIVER) {
            return best;
        }
    }
    for (i, (from, to)) in edges(of).into_iter().enumerate() {
        let share = on_edge(i, along(p, from, to));
        let squared = far(share);
        if squared < best.1 {
            best = (share, squared);
        }
    }
    best
}

fn through(from: DVec3, to: DVec3, of: &Triangle, across: DVec3) -> Option<(f64, Share)> {
    let [a, ..] = *of;
    let (before, after) = (across.dot(from - a), across.dot(to - a));
    let one_side = (before > 0.0 && after > 0.0) || (before < 0.0 && after < 0.0);
    let steep = before - after;
    if one_side || steep.abs() <= 0.0 {
        return None;
    }
    let part = (before / steep).clamp(0.0, 1.0);
    let share = straight_over(from.lerp(to, part), of, across)?;
    Some((part, share))
}

fn lines(one: (DVec3, DVec3), other: (DVec3, DVec3)) -> (f64, f64) {
    let (d, e) = (one.1 - one.0, other.1 - other.0);
    let up = d.cross(e);
    let spread = up.length_squared();
    let first = if spread > f64::MIN_POSITIVE {
        ((other.0 - one.0).cross(e).dot(up) / spread).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let second = along(one.0 + d * first, other.0, other.1);
    (along(other.0 + e * second, one.0, one.1), second)
}

/// The nearest places of two triangles; one that passes through the other is nothing away from it.
pub fn between(one: &Triangle, other: &Triangle) -> Between {
    let (up, over_there) = (across(one), across(other));
    let met = |shares| Between {
        shares,
        squared: 0.0,
    };
    for (i, (from, to)) in edges(one).into_iter().enumerate() {
        if let Some((part, share)) = through(from, to, other, over_there) {
            return met([on_edge(i, part), share]);
        }
    }
    for (i, (from, to)) in edges(other).into_iter().enumerate() {
        if let Some((part, share)) = through(from, to, one, up) {
            return met([share, on_edge(i, part)]);
        }
    }
    let mut best = Between {
        shares: [[0.0, 0.0]; 2],
        squared: f64::INFINITY,
    };
    let mut offer = |shares: [Share; 2], squared: f64| {
        if squared < best.squared {
            best = Between { shares, squared };
        }
    };
    let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    for (corner, share) in one.iter().zip(corners) {
        let (there, squared) = nearest(*corner, other);
        offer([share, there], squared);
    }
    for (corner, share) in other.iter().zip(corners) {
        let (there, squared) = nearest(*corner, one);
        offer([there, share], squared);
    }
    for (i, side) in edges(one).into_iter().enumerate() {
        for (j, edge) in edges(other).into_iter().enumerate() {
            let (s, t) = lines(side, edge);
            let (from, to) = (side.0.lerp(side.1, s), edge.0.lerp(edge.1, t));
            offer([on_edge(i, s), on_edge(j, t)], from.distance_squared(to));
        }
    }
    best
}

fn past(one: &Triangle, other: &Triangle) -> f64 {
    let [a, ..] = *one;
    let up = across(one);
    if narrower(one, up, SLIVER) {
        return 0.0;
    }
    let up = up.normalize_or_zero();
    let span = |of: &Triangle| {
        let [p, q, r] = of.map(|corner| up.dot(corner - a));
        (p.min(q).min(r), p.max(q).max(r))
    };
    let ((low, high), (bottom, top)) = (span(one), span(other));
    (bottom - high).max(low - top)
}

/// Less than, or as much as, what is between two triangles, found sooner than that: how far one is past the other's plane.
pub fn at_least(one: &Triangle, other: &Triangle) -> f64 {
    past(one, other).max(past(other, one))
}

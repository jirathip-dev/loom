use super::lines::{along, cut, nearest_in, nearest_on, nearest_two, within};
use super::{LIP, STILL, Spot, TOUCH};
use crate::shape::{Face, Hull};
use glam::Vec3;

type Line = (Vec3, Vec3, f32);

fn between(p: Vec3, q: Vec3, own: f32, other: f32, aside: Vec3) -> Spot {
    let far = p.distance(q);
    let normal = if far > 1e-6 { (q - p) / far } else { aside };
    let gap = far - own - other;
    Spot::here(p + normal * (own + gap * 0.5), normal, gap)
}

pub fn both(one: Line, other: Line, margin: f32) -> Vec<Spot> {
    let (way, back) = (one.1 - one.0, other.1 - other.0);
    let aside = way
        .cross(back)
        .try_normalize()
        .or_else(|| way.any_orthogonal_vector().try_normalize())
        .unwrap_or(Vec3::Y);
    let near = |spot: &Spot| spot.gap <= margin;
    let (long, wide) = (way.length_squared(), back.length_squared());
    let beside = way.cross(back).length_squared() < 1e-3 * long * wide;
    if beside && long > 1e-9 && wide > 1e-9 {
        let ends = [other.0, other.1].map(|end| along(one.0, one.1, end));
        if (ends[0] - ends[1]).abs() * long.sqrt() > 0.1 * one.2 {
            let spots = ends.map(|share| {
                let here = one.0 + way * share;
                let there = nearest_on(other.0, other.1, here);
                between(here, there, one.2, other.2, aside)
            });
            return spots.into_iter().filter(near).collect();
        }
    }
    let (here, there) = nearest_two((one.0, one.1), (other.0, other.1));
    Some(between(here, there, one.2, other.2, aside))
        .into_iter()
        .filter(near)
        .collect()
}

fn height(face: &Face, at: Vec3) -> f32 {
    face.corners
        .first()
        .map_or(f32::NEG_INFINITY, |corner| (at - *corner).dot(face.normal))
}

fn closest((a, b): (Vec3, Vec3), hull: &Hull) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(f32, Vec3, Vec3)> = None;
    let mut offer = |p: Vec3, q: Vec3| {
        let far = p.distance_squared(q);
        if best.is_none_or(|(least, ..)| far < least) {
            best = Some((far, p, q));
        }
    };
    let ends = if a == b {
        [Some(a), None]
    } else {
        [Some(a), Some(b)]
    };
    for end in ends.into_iter().flatten() {
        for face in hull.faces.iter().filter(|face| height(face, end) > 0.0) {
            offer(end, nearest_in(face, end));
        }
    }
    if a != b {
        for edge in &hull.edges {
            let (p, q) = nearest_two((a, b), *edge);
            offer(p, q);
        }
    }
    best.map(|(_, p, q)| (p, q))
}

fn over(at: Vec3, face: &Face, radius: f32, gap: f32) -> Spot {
    let at = at - face.normal * (radius + gap * 0.5);
    Spot::here(at, -face.normal, gap)
}

fn sliding<'a>(
    (at, radius): (Vec3, f32),
    hull: &'a Hull,
    spot: &Spot,
    by: Vec3,
) -> Option<&'a Face> {
    let long = by.length();
    let lip = LIP.min(radius * 0.25);
    if long < STILL || spot.gap > lip {
        return None;
    }
    let into = |face: &&Face| by.dot(face.normal) / long;
    let edge = -by.dot(spot.normal) / long;
    let level = |face: &&Face| height(face, at) - radius > -lip;
    let along = hull.faces.iter().filter(level);
    along
        .filter(|face| into(face) < edge)
        .min_by(|x, y| into(x).max(0.0).total_cmp(&into(y).max(0.0)))
}

fn lying((a, b, radius): Line, face: &Face, margin: f32) -> Option<Vec<Spot>> {
    let (start, end) = cut(a, b, within(face))?;
    let long = a.distance(b);
    if (end - start) * long < 0.1 * radius {
        return None;
    }
    let ends = [start, end].map(|s| {
        let p = a + (b - a) * s;
        let gap = height(face, p) - radius;
        over(p, face, radius, gap)
    });
    Some(ends.into_iter().filter(|spot| spot.gap <= margin).collect())
}

/// A bare point that touches a hull is met by a face: so near, the way between the two is mostly rounding.
pub fn on_hull((a, b, radius): Line, hull: &Hull, margin: f32, by: Vec3) -> Vec<Spot> {
    let planes = hull
        .faces
        .iter()
        .filter_map(|face| Some((*face.corners.first()?, face.normal)));
    let bare = radius <= 0.0 && a == b;
    let on_it = || hull.faces.iter().all(|face| height(face, a) <= TOUCH);
    let inside = cut(a, b, planes).is_some() || (bare && on_it());
    let mut slid = None;
    let spot = if inside {
        let shallow = |face: &Face| height(face, a).min(height(face, b));
        let out = hull
            .faces
            .iter()
            .max_by(|x, y| shallow(x).total_cmp(&shallow(y)));
        let Some(face) = out else { return Vec::new() };
        let deep = if height(face, a) < height(face, b) {
            a
        } else {
            b
        };
        let gap = shallow(face) - radius;
        over(deep, face, radius, gap)
    } else {
        let Some((p, q)) = closest((a, b), hull) else {
            return Vec::new();
        };
        let spot = between(p, q, radius, 0.0, (hull.centre - p).normalize_or(Vec3::Y));
        slid = sliding((p, radius), hull, &spot, by);
        slid.map_or(spot, |face| over(p, face, radius, height(face, p) - radius))
    };
    if spot.gap > margin {
        return Vec::new();
    }
    let flat = |face: &&Face| face.normal.dot(-spot.normal) > 0.98;
    let under = slid.or_else(|| hull.faces.iter().find(flat));
    under
        .filter(|_| a != b)
        .and_then(|face| lying((a, b, radius), face, margin))
        .unwrap_or_else(|| vec![spot])
}

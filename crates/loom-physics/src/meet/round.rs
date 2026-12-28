use super::lines::{along, cut, nearest_in, nearest_two, within};
use super::{LIP, STILL, Spot, TOUCH};
use crate::rod::Rod;
use crate::shape::{Face, Hull};
use glam::Vec3;

const HALVINGS: u8 = 16;
const STEEP: f32 = 0.5;
const HAIR: f32 = 1e-5;

fn nearest_ball(rod: &Rod, out: impl Fn(Vec3) -> Vec3) -> f32 {
    let way = rod.to - rod.from;
    let rises = |share: f32| out(rod.at(share)).dot(way) > rod.more;
    if rises(0.0) {
        return 0.0;
    }
    if !rises(1.0) {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(low, high);
        if rises(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    f32::midpoint(low, high)
}

fn balls(one: &Rod, other: &Rod) -> [(Vec3, f32); 2] {
    if one.is_even() && other.is_even() {
        let (here, there) = nearest_two((one.from, one.to), (other.from, other.to));
        return [(here, one.radius), (there, other.radius)];
    }
    let own = if other.is_ball() {
        one.under(other.from)
    } else if one.is_ball() {
        0.0
    } else {
        nearest_ball(one, |at| {
            (at - other.at(other.under(at))).normalize_or_zero()
        })
    };
    let next = other.under(one.at(own));
    [(one, own), (other, next)].map(|(rod, share)| (rod.at(share), rod.thick(share)))
}

/// How far apart the middle lines of two rods are where their outsides are nearest, less what each is thicker there than at its start.
pub fn rods_apart(one: &Rod, other: &Rod) -> f32 {
    let [(here, own), (there, next)] = balls(one, other);
    there.distance(here) - (own - one.radius) - (next - other.radius)
}

fn between(p: Vec3, q: Vec3, own: f32, other: f32, aside: Vec3) -> Spot {
    let far = p.distance(q);
    let normal = if far > 1e-6 { (q - p) / far } else { aside };
    let gap = far - own - other;
    Spot::here(p + normal * (own + gap * 0.5), normal, gap)
}

pub fn both(one: &Rod, other: &Rod, margin: f32) -> Vec<Spot> {
    let (way, back) = (one.to - one.from, other.to - other.from);
    let aside = way
        .cross(back)
        .try_normalize()
        .or_else(|| way.any_orthogonal_vector().try_normalize())
        .unwrap_or(Vec3::Y);
    let near = |spot: &Spot| spot.gap <= margin;
    let (long, wide) = (way.length_squared(), back.length_squared());
    let leans = (one.leans().abs() + other.leans().abs()).min(STEEP);
    let beside = way.cross(back).length_squared() < (1e-3 + leans * leans) * long * wide;
    let mut spots = Vec::new();
    if beside && long > 1e-9 && wide > 1e-9 {
        let ends = [other.from, other.to].map(|end| along(one.from, one.to, end));
        if (ends[0] - ends[1]).abs() * long.sqrt() > 0.1 * one.radius {
            spots.extend(ends.map(|share| {
                let here = one.at(share);
                let next = other.under(here);
                let thick = [one.thick(share), other.thick(next)];
                between(here, other.at(next), thick[0], thick[1], aside)
            }));
        }
    }
    if spots.is_empty() || !(one.is_even() && other.is_even()) {
        let [(here, own), (there, next)] = balls(one, other);
        spots.push(between(here, there, own, next, aside));
    }
    spots.into_iter().filter(near).collect()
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

fn lying(rod: &Rod, face: &Face, margin: f32) -> Option<Vec<Spot>> {
    let (start, end) = cut(rod.from, rod.to, within(face))?;
    let long = rod.from.distance(rod.to);
    if (end - start) * long < 0.1 * rod.thickest() {
        return None;
    }
    let ends = [start, end].map(|s| {
        let (p, radius) = (rod.at(s), rod.thick(s));
        let gap = height(face, p) - radius;
        over(p, face, radius, gap)
    });
    Some(ends.into_iter().filter(|spot| spot.gap <= margin).collect())
}

fn beside(rod: &Rod, hull: &Hull) -> Option<(Vec3, f32, Vec3)> {
    if rod.is_even() {
        let (p, q) = closest((rod.from, rod.to), hull)?;
        return Some((p, rod.radius, q));
    }
    let share = nearest_ball(rod, |at| {
        let off = closest((at, at), hull).map(|(p, q)| p - q);
        let top = || {
            let faces = hull.faces.iter();
            faces.max_by(|x, y| height(x, at).total_cmp(&height(y, at)))
        };
        off.and_then(Vec3::try_normalize)
            .or_else(|| Some(top()?.normal))
            .unwrap_or(Vec3::Y)
    });
    let at = rod.at(share);
    let near = closest((at, at), hull).or_else(|| closest((rod.from, rod.to), hull));
    near.map(|(p, q)| (p, rod.thick(share), q))
}

/// A bare point that touches a hull is met by a face: so near, the way between the two is mostly rounding.
pub fn on_hull(rod: &Rod, hull: &Hull, margin: f32, by: Vec3) -> Vec<Spot> {
    let (a, b) = (rod.from, rod.to);
    let planes = hull
        .faces
        .iter()
        .filter_map(|face| Some((*face.corners.first()?, face.normal)));
    let bare = rod.radius <= 0.0 && a == b;
    let on_it = || hull.faces.iter().all(|face| height(face, a) <= TOUCH);
    let inside = cut(a, b, planes).is_some() || (bare && on_it());
    let mut slid = None;
    let spot = if inside {
        let shallow = |face: &Face| height(face, a).min(height(face, b) - rod.more);
        let out = hull
            .faces
            .iter()
            .max_by(|x, y| shallow(x).total_cmp(&shallow(y)));
        let Some(face) = out else { return Vec::new() };
        let (deep, radius) = if height(face, a) < height(face, b) - rod.more {
            (a, rod.radius)
        } else {
            (b, rod.thick(1.0))
        };
        over(deep, face, radius, shallow(face) - rod.radius)
    } else {
        let Some((p, radius, q)) = beside(rod, hull) else {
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
    let lying = under
        .filter(|_| a != b)
        .and_then(|face| lying(rod, face, margin));
    let Some(mut spots) = lying else {
        return vec![spot];
    };
    let nearer = |own: &Spot| own.gap > spot.gap + HAIR;
    if !rod.is_even() && spots.iter().all(nearer) {
        spots.push(spot);
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::{both, on_hull};
    use crate::meet::Spot;
    use crate::rod::Rod;
    use crate::shape::{Placed, Shape};
    use glam::{Quat, Vec3};

    const BALLS: u16 = 2000;
    const HALF: Vec3 = Vec3::new(0.03, 0.02, 0.05);

    fn balls(rod: &Rod) -> impl Iterator<Item = (Vec3, f32)> {
        let shares = (0..=BALLS).map(|i| f32::from(i) / f32::from(BALLS));
        shares.map(|share| (rod.at(share), rod.thick(share)))
    }

    fn tapers() -> impl Iterator<Item = (Rod, Vec3)> {
        (0_u8..60).map(f32::from).map(|i| {
            let spin =
                |by: f32| Quat::from_rotation_y(i * by) * Quat::from_rotation_z(i * by * 0.7);
            let way = spin(0.9) * Vec3::X;
            let half = spin(1.7) * Vec3::Y * (0.05 + 0.002 * i);
            let radius = 0.002 + 0.0007 * i;
            let more = if i % 2.0 < 1.0 { 0.04 } else { 0.001 - radius };
            let at = way * (0.14 + 0.001 * i);
            let rod = Rod {
                from: at - half,
                to: at + half,
                radius,
                more,
            };
            (rod, spin(2.3) * Vec3::Z)
        })
    }

    fn least(spots: &[Spot]) -> f32 {
        spots.iter().map(|spot| spot.gap).fold(f32::MAX, f32::min)
    }

    fn is(found: f32, looked: f32, which: &str) {
        assert!(
            (found - looked).abs() < 2e-5,
            "{which}: {found}, not {looked}"
        );
    }

    #[test]
    fn a_taper_is_met_as_all_the_balls_along_it() {
        let block = Placed::new(Shape::Block { half: HALF }, Vec3::ZERO, Quat::IDENTITY);
        let Placed::Hull(hull) = &block else {
            panic!("a block is a hull");
        };
        for (rod, way) in tapers() {
            let which = format!("{rod:?}");
            let on = |at: Vec3| (at - at.clamp(-HALF, HALF)).length();
            let looked = balls(&rod).map(|(at, thick)| on(at) - thick);
            let found = on_hull(&rod, hull, f32::MAX, Vec3::ZERO);
            is(least(&found), looked.fold(f32::MAX, f32::min), &which);
            let lines = [
                Rod::even(way * 0.05, way * -0.05, 0.01),
                Rod::even(way * 0.02, way * 0.02, 0.015),
                Rod {
                    from: way * 0.05,
                    to: way * -0.05,
                    radius: 0.02,
                    more: -0.018,
                },
            ];
            for line in lines {
                let looked = balls(&rod).map(|(at, thick)| line.off(at) - thick);
                let looked = looked.fold(f32::MAX, f32::min);
                for pair in [[&rod, &line], [&line, &rod]] {
                    let found = both(pair[0], pair[1], f32::MAX);
                    is(least(&found), looked, &format!("{which} {line:?}"));
                }
            }
        }
    }

    #[test]
    fn how_far_off_a_taper_is_goes_by_its_nearest_ball() {
        for (rod, way) in tapers() {
            for far in [0.0, 0.05, 0.3] {
                let at = way * far;
                let looked = balls(&rod).map(|(on, thick)| on.distance(at) - thick);
                let looked = looked.fold(f32::MAX, f32::min);
                is(rod.off(at), looked, &format!("{rod:?} from {at}"));
            }
        }
        let steep = |more: f32| Rod {
            from: Vec3::ZERO,
            to: Vec3::Y * 0.01,
            radius: 0.05,
            more,
        };
        is(
            steep(0.04).off(Vec3::Y * -1.0),
            0.92,
            "one ball in the other",
        );
        is(steep(-0.04).off(Vec3::Y), 0.95, "one ball in the other");
    }

    #[test]
    fn a_taper_that_lies_on_a_face_touches_it_at_both_ends() {
        let block = Placed::new(
            Shape::Block { half: Vec3::ONE },
            Vec3::NEG_Y,
            Quat::IDENTITY,
        );
        let Placed::Hull(hull) = &block else {
            panic!("a block is a hull");
        };
        let rod = Rod {
            from: Vec3::new(0.0, 0.05, 0.0),
            to: Vec3::new(0.3, 0.005, 0.0),
            radius: 0.05,
            more: -0.045,
        };
        let spots = on_hull(&rod, hull, 0.02, Vec3::ZERO);
        assert_eq!(spots.len(), 2);
        assert!(spots.iter().all(|spot| spot.gap.abs() < 1e-6), "{spots:?}");
    }
}

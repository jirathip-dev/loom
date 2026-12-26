use super::lines::{cut, nearest_two, within};
use super::{LIP, STILL, Spot, TURNED};
use crate::shape::{Face, Hull};
use glam::Vec3;

const FLUSH: f32 = 0.002;

fn apart(a: &Hull, b: &Hull, way: Vec3) -> f32 {
    b.support(-way).dot(way) - a.support(way).dot(way)
}

fn flattest<'a>(a: &'a Hull, b: &Hull) -> Option<(f32, &'a Face)> {
    let mut best: Option<(f32, &Face)> = None;
    for face in &a.faces {
        let gap = apart(a, b, face.normal);
        if best.is_none_or(|(most, _)| gap > most) {
            best = Some((gap, face));
        }
    }
    best
}

fn crossed(a: &Hull, b: &Hull) -> Option<(f32, Vec3)> {
    let mut best: Option<(f32, Vec3)> = None;
    for one in &a.ways {
        for other in &b.ways {
            let way = one.cross(*other);
            if way.length_squared() < 1e-3 {
                continue;
            }
            let way = way.normalize();
            let way = if way.dot(b.centre - a.centre) < 0.0 {
                -way
            } else {
                way
            };
            let gap = apart(a, b, way);
            if best.is_none_or(|(most, _)| gap > most) {
                best = Some((gap, way));
            }
        }
    }
    best
}

fn outermost(hull: &Hull, way: Vec3) -> Option<(Vec3, Vec3)> {
    let far = |edge: &(Vec3, Vec3)| (edge.0 + edge.1).dot(way);
    hull.edges
        .iter()
        .max_by(|x, y| far(x).total_cmp(&far(y)))
        .copied()
}

fn trimmed(corners: &[Vec3], (on, normal): (Vec3, Vec3)) -> Vec<Vec3> {
    let mut kept = Vec::with_capacity(corners.len() + 1);
    let next = corners.iter().cycle().skip(1);
    for (from, to) in corners.iter().zip(next) {
        let (a, b) = ((*from - on).dot(normal), (*to - on).dot(normal));
        if a <= 0.0 {
            kept.push(*from);
        }
        if (a > 0.0) != (b > 0.0) {
            kept.push(*from + (*to - *from) * (a / (a - b)));
        }
    }
    kept
}

fn facing(hull: &Hull, face: &Face) -> Vec<Vec3> {
    if let Some(tube) = &hull.tube
        && tube.lies_on(face.normal)
    {
        let [a, b] = tube.rim(hull.centre, -face.normal);
        return cut(a, b, within(face)).map_or(Vec::new(), |(start, end)| {
            [start, end].map(|s| a + (b - a) * s).to_vec()
        });
    }
    let turned = |other: &Face| other.normal.dot(face.normal);
    let Some(incident) = hull
        .faces
        .iter()
        .min_by(|x, y| turned(x).total_cmp(&turned(y)))
    else {
        return Vec::new();
    };
    within(face).fold(incident.corners.clone(), |kept, plane| {
        trimmed(&kept, plane)
    })
}

fn against(hull: &Hull, face: &Face, other: &Hull) -> Vec<Spot> {
    let normal = face.normal;
    let level = hull.support(normal).dot(normal);
    let spot = |at: Vec3| {
        let gap = at.dot(normal) - level;
        Spot::here(at - normal * (gap * 0.5), normal, gap)
    };
    facing(other, face).into_iter().map(spot).collect()
}

#[derive(Clone, Copy)]
enum Side<'a> {
    First(&'a Face),
    Second(&'a Face),
    Edges,
}

/// The way along which two hulls are furthest apart, from the first to the second, and whose side it is.
#[derive(Clone, Copy)]
pub struct Lead<'a> {
    pub gap: f32,
    pub normal: Vec3,
    side: Side<'a>,
}

impl<'a> Lead<'a> {
    const fn first(gap: f32, face: &'a Face) -> Self {
        Self {
            gap,
            normal: face.normal,
            side: Side::First(face),
        }
    }

    fn second(gap: f32, face: &'a Face) -> Self {
        Self {
            gap,
            normal: -face.normal,
            side: Side::Second(face),
        }
    }

    fn spots(&self, a: &Hull, b: &Hull) -> Vec<Spot> {
        match self.side {
            Side::First(face) => against(a, face, b),
            Side::Second(face) => {
                let spots = against(b, face, a);
                spots.into_iter().map(Spot::turned).collect()
            }
            Side::Edges => {
                let ends = outermost(a, self.normal).zip(outermost(b, -self.normal));
                let spot = ends.map(|(one, two)| {
                    let (p, q) = nearest_two(one, two);
                    Spot::here((p + q) * 0.5, self.normal, self.gap)
                });
                spot.into_iter().collect()
            }
        }
    }

    fn corner(&self, a: &Hull, b: &Hull) -> Spot {
        let at = match self.side {
            Side::Second(_) => a.support(self.normal) + self.normal * (self.gap * 0.5),
            _ => b.support(-self.normal) - self.normal * (self.gap * 0.5),
        };
        Spot::here(at, self.normal, self.gap)
    }
}

/// None if a hull has no faces; past `margin` the first way found will do.
pub fn widest<'a>(a: &'a Hull, b: &'a Hull, margin: f32) -> Option<Lead<'a>> {
    let ((own, face), (other, back)) = (flattest(a, b)?, flattest(b, a)?);
    let round_first = a.tube.is_some() && b.tube.is_none();
    let turn = if round_first { -FLUSH } else { FLUSH };
    let lead = if other > own + turn {
        Lead::second(other, back)
    } else {
        Lead::first(own, face)
    };
    if own.max(other) > margin {
        return Some(lead);
    }
    let edges = crossed(a, b).filter(|(gap, _)| *gap > own.max(other) + FLUSH);
    Some(edges.map_or(lead, |(gap, normal)| Lead {
        gap,
        normal,
        side: Side::Edges,
    }))
}

fn shallow<'a>(
    a: &'a Hull,
    b: &'a Hull,
    looks: impl Fn(Vec3) -> bool,
) -> impl Iterator<Item = Lead<'a>> {
    let own = a.faces.iter().map(move |face| (face, a, b, true));
    let others = b.faces.iter().map(move |face| (face, b, a, false));
    let each = own.chain(others);
    let each = each.filter(move |(face, ..)| looks(face.normal));
    each.filter_map(|(face, hull, other, first)| {
        let gap = apart(hull, other, face.normal);
        let lead = if first { Lead::first } else { Lead::second };
        (gap > -LIP).then(|| lead(gap, face))
    })
}

fn sliding(a: &Hull, b: &Hull, lead: &Lead, by: Vec3) -> Option<Vec<Spot>> {
    let long = by.length();
    if long < STILL {
        let mut thin = shallow(a, b, |normal| normal.dot(lead.normal).abs() < 0.7);
        return (lead.gap <= 0.0 && thin.next().is_some()).then(Vec::new);
    }
    let into = |side: &Lead| by.dot(side.normal).abs();
    if -by.dot(lead.normal) <= TURNED {
        return None;
    }
    let along = shallow(a, b, |_| true).min_by(|x, y| {
        let deeper = y.gap.total_cmp(&x.gap);
        into(x).total_cmp(&into(y)).then(deeper)
    })?;
    if into(&along) > into(lead) - TURNED {
        return None;
    }
    let on = by * (LIP * 2.0 / long);
    let (spots, back) = if matches!(along.side, Side::Second(_)) {
        (along.spots(&a.moved(-on), b), on)
    } else {
        (along.spots(a, &b.moved(on)), Vec3::ZERO)
    };
    let seen = |spot: Spot| Spot {
        at: spot.at + back,
        ..spot.after(Vec3::ZERO, on)
    };
    let hits = spots.is_empty() && -by.dot(along.normal) > LIP;
    (!hits).then(|| spots.into_iter().map(seen).collect())
}

pub fn meet(a: &Hull, b: &Hull, margin: f32, by: Vec3) -> Vec<Spot> {
    let Some(lead) = widest(a, b, margin).filter(|lead| lead.gap <= margin) else {
        return Vec::new();
    };
    let slid = (lead.gap.abs() < LIP).then(|| sliding(a, b, &lead, by));
    let mut spots = slid.flatten().unwrap_or_else(|| {
        let spots = lead.spots(a, b);
        if spots.is_empty() {
            vec![lead.corner(a, b)]
        } else {
            spots
        }
    });
    spots.retain(|spot| spot.gap <= margin);
    spots
}

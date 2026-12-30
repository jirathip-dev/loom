use super::around::View;
use super::fall::Air;
use super::liquid::{Under, root};
use super::one::{One, spread};
use super::trail::{Deed, Trail};
use glam::{DVec3, Vec2, Vec3};
use std::cmp::Ordering;
use std::f32::consts::TAU;

const TOUCH: f32 = 0.9;
const LAPS: f32 = 0.1;
const EVEN: f32 = 1e-3;
const EASE: f32 = 0.5;
const ALIKE: f32 = -0.3;
const PARTS: f32 = 0.9;

struct Cells {
    size: f64,
    all: Vec<(DVec3, usize)>,
}

impl Cells {
    fn new(each: &[One], liquid: &Under) -> Self {
        let lying = each.iter().enumerate();
        let lying = lying.filter(|(_, one)| one.bed.is_some());
        let wide = lying.clone().map(|(_, one)| liquid.lies(one.radius)[0]);
        let size = f64::from(wide.fold(f32::MIN_POSITIVE, f32::max) * 2.0);
        let mut all: Vec<_> = lying.map(|(at, one)| (cell(one.at(), size), at)).collect();
        all.sort_by(|a, b| order(a.0, b.0).then(a.1.cmp(&b.1)));
        Self { size, all }
    }

    fn near(&self, at: DVec3) -> Vec<usize> {
        let own = cell(at, self.size);
        let ways = [-1.0, 0.0, 1.0];
        let columns = ways.into_iter().flat_map(|x| ways.map(|y| [x, y]));
        let mut near = Vec::new();
        for [x, y] in columns {
            let end = |z: f64| own + DVec3::new(x, y, z);
            let (low, high) = (end(-1.0), end(1.0));
            let from = self
                .all
                .partition_point(|(cell, _)| order(*cell, low).is_lt());
            let rest = self.all.iter().skip(from);
            let column = rest.take_while(|(cell, _)| order(*cell, high).is_le());
            near.extend(column.map(|(_, at)| *at));
        }
        near.sort_unstable();
        near
    }
}

fn cell(at: DVec3, size: f64) -> DVec3 {
    (at / size).floor() + DVec3::ZERO
}

fn order(one: DVec3, other: DVec3) -> Ordering {
    let x = one.x.total_cmp(&other.x);
    let y = one.y.total_cmp(&other.y);
    x.then(y).then(one.z.total_cmp(&other.z))
}

struct Pair {
    apart: Vec3,
    laps: f32,
}

fn reach(one: &One, other: &One, view: &View, air: &Air) -> bool {
    let Some((bed, over)) = one.bed.zip(other.bed) else {
        return false;
    };
    let from = one.at() + air.middle(view, one, &bed).as_dvec3();
    let to = other.at() + air.middle(view, other, &over).as_dvec3();
    if view.is_open(from, to) {
        return true;
    }
    let way = over.out - bed.out * bed.out.dot(over.out);
    let gap = (to - from).as_vec3();
    let round = way * (gap.dot(over.out) / way.dot(over.out));
    let edge = from + round.as_dvec3();
    let near = round.dot(way) > 0.0 && round.length() < gap.length() * 2.0;
    near && view.is_open(from, edge) && view.is_open(edge, to)
}

fn meet(one: &One, other: &One, air: &Air) -> Option<Pair> {
    let liquid = &air.liquid;
    let outs = one.bed.zip(other.bed)?;
    let near = liquid.lies(one.radius)[0] + liquid.lies(other.radius)[0];
    let apart = (one.at() - other.at()).as_vec3();
    let laps = near * TOUCH - apart.length();
    let touch = laps > 0.0 && outs.0.out.dot(outs.1.out) > ALIKE;
    touch.then_some(Pair { apart, laps })
}

fn join(large: &mut One, small: &mut One, apart: Vec3) -> Vec3 {
    let part = small.radius / large.radius;
    let part = part * part * part;
    let share = part / (1.0 + part);
    large.radius *= root(1.0 + part, 3.0);
    large.velocity += (small.velocity + small.ride - large.ride - large.velocity) * share;
    large.since = 0.0;
    small.radius = 0.0;
    -apart * share
}

/// Brings together the drops that touch, and gives how far each is pushed aside by those that can take in no more.
pub fn gather(
    each: &mut [One],
    (view, left): (&View, f32),
    (air, trail): (&Air, &mut Trail),
    looks: bool,
) -> Vec<Vec3> {
    let mut aside = vec![Vec3::ZERO; each.len()];
    let goes = |one: &One| !one.lies() || one.ride != Vec3::ZERO;
    let seeks = |one: &One| one.bed.is_some() && (goes(one) || (looks && one.asks));
    let seek: Vec<bool> = each.iter().map(seeks).collect();
    if !seek.contains(&true) {
        return aside;
    }
    let cells = Cells::new(each, &air.liquid);
    for one in each.iter_mut().zip(&seek).filter(|(_, seeks)| **seeks) {
        one.0.asks = false;
    }
    for (at, _) in seek.iter().enumerate().filter(|(_, seeks)| **seeks) {
        let near = each.get(at).map(|one| cells.near(one.at()));
        for other in near.into_iter().flatten() {
            if other > at || seek.get(other) == Some(&false) {
                let joined = touch(each, [at, other], (view, air), &mut aside);
                if let Some([small, large]) = joined {
                    trail.tell(small, left, Deed::Joins(large));
                }
            }
        }
    }
    aside
}

fn touch(
    each: &mut [One],
    pair: [usize; 2],
    (view, air): (&View, &Air),
    aside: &mut [Vec3],
) -> Option<[u32; 2]> {
    let [at, other] = pair;
    let liquid = &air.liquid;
    let Ok([one, two]) = each.get_disjoint_mut([at, other]) else {
        return None;
    };
    let gone = one.radius <= 0.0 || two.radius <= 0.0;
    if gone {
        return None;
    }
    let (Some(met), Ok([push, back])) = (meet(one, two, air), aside.get_disjoint_mut(pair)) else {
        return None;
    };
    if !reach(one, two, view, air) {
        (one.asks, two.asks) = (true, true);
        return None;
    }
    let part = (two.radius / one.radius).min(one.radius / two.radius);
    let both = one.radius.max(two.radius) * root(1.0 + part * part * part, 3.0);
    if !liquid.is_full(both) {
        if two.radius > one.radius {
            *back += join(two, one, -met.apart);
            return Some([one.name, two.name]);
        }
        *push += join(one, two, met.apart);
        return Some([two.name, one.name]);
    }
    if !liquid.is_full(both * PARTS) {
        (one.asks, two.asks) = (true, true);
    }
    let near = met.laps + met.apart.length();
    let over = met.laps - near * LAPS;
    if over <= near * EVEN {
        return None;
    }
    let out = one.bed.map_or(Vec3::Y, |bed| bed.out);
    let way = (met.apart - out * met.apart.dot(out)).normalize_or_zero();
    let way = if way == Vec3::ZERO {
        let turn = Vec2::from_angle(spread(one.name)[0] * TAU);
        let side = out.any_orthonormal_vector();
        side * turn.x + out.cross(side) * turn.y
    } else {
        way
    };
    let part = two.radius / one.radius;
    let share = part * part * part / (1.0 + part * part * part);
    *push += way * (over * EASE * share);
    *back -= way * (over * EASE * (1.0 - share));
    two.since = 0.0;
    None
}

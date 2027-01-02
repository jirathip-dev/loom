use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    boxes::{Bounds, Tree},
    list::List,
};

const ROOM: f64 = 1e-3;

/// What filling asks of the places it is given by number.
pub trait Flat {
    fn turn(&self, places: [usize; 3]) -> i32;
    fn at(&self, place: usize) -> [f64; 2];
}

struct Grid<'a>(&'a List<[i32; 2]>);

/// Twice the area of a triangle on the grid, above zero if it turns left.
pub fn bend<T: Into<i128>>(places: [[T; 2]; 3]) -> i128 {
    let [a, b, c] = places.map(|place| place.map(Into::into));
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub fn sign(n: i128) -> i32 {
    i32::from(n > 0) - i32::from(n < 0)
}

impl Flat for Grid<'_> {
    fn turn(&self, places: [usize; 3]) -> i32 {
        sign(bend(places.map(|place| self.0[place])))
    }

    fn at(&self, place: usize) -> [f64; 2] {
        self.0[place].map(f64::from)
    }
}

/// Whether an outline neither crosses nor touches itself, nor turns back along itself.
pub fn simple(ring: &List<[i32; 2]>) -> bool {
    let places: List<usize> = (0..ring.len()).collect();
    let edges: Vec<[usize; 2]> = places.pairs().map(|(&a, &b)| [a, b]).collect();
    apart(&Grid(ring), &edges)
}

fn apart(flat: &impl Flat, edges: &[[usize; 2]]) -> bool {
    let around = |edge: &[usize; 2]| {
        let [one, other] = edge.map(|end| flat.at(end)).map(|[x, y]| [x, y, 0.0]);
        Bounds::tight([&one, &other])
    };
    let edges = List::from(edges.to_vec());
    let tree = Tree::new(edges.iter().map(around));
    edges.iter().enumerate().all(|(at, &edge)| {
        let mut alone = true;
        tree.find(&around(&edge), |other| {
            alone &= other >= at || !meet(flat, edge, edges[other]);
        });
        alone
    })
}

fn meet(flat: &impl Flat, [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
    let same_way = |from: usize, one: usize, other: usize| {
        let [start, one_end, other_end] = [from, one, other].map(|place| flat.at(place));
        let along = |axis: fn([f64; 2]) -> f64| {
            (axis(one_end) - axis(start)) * (axis(other_end) - axis(start))
        };
        flat.turn([from, one, other]) == 0
            && along(|place| place[0]) + along(|place| place[1]) > 0.0
    };
    if a == c {
        same_way(a, b, d)
    } else if a == d {
        same_way(a, b, c)
    } else if b == c {
        same_way(b, a, d)
    } else if b == d {
        same_way(b, a, c)
    } else {
        astride(flat, [a, b], [c, d])
    }
}

fn astride(flat: &impl Flat, [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
    flat.turn([a, b, c]) * flat.turn([a, b, d]) <= 0
        && flat.turn([c, d, a]) * flat.turn([c, d, b]) <= 0
}

/// A simple outline that goes round counter-clockwise, in few parts without a dent.
pub fn parts(ring: &List<[i32; 2]>) -> Vec<Vec<[i32; 2]>> {
    let flat = Grid(ring);
    let mut triangles = Vec::new();
    ears(&flat, &(0..ring.len()).collect(), &mut triangles);
    let mut parts: List<List<usize>> = triangles
        .into_iter()
        .map(|part| List::from(Vec::from(part)))
        .collect();
    let mut owner: BTreeMap<[usize; 2], usize> = BTreeMap::new();
    for (at, part) in parts.iter().enumerate() {
        owner.extend(part.pairs().map(|(&a, &b)| ([a, b], at)));
    }
    let inner: BTreeSet<[usize; 2]> = owner.keys().map(|&[a, b]| [a.min(b), a.max(b)]).collect();
    for [a, b] in inner {
        let (Some(&one), Some(&two)) = (owner.get(&[a, b]), owner.get(&[b, a])) else {
            continue;
        };
        let from = |part: &List<usize>, first: usize| {
            let mut part = part.clone();
            let at = part.iter().position(|&place| place == first).unwrap_or(0);
            part.all.rotate_left(at);
            part
        };
        let (left, right) = (from(&parts[one], b), from(&parts[two], a));
        let before = |part: &List<usize>| part[part.len() - 2];
        if flat.turn([before(&left), a, right[1]]) <= 0
            || flat.turn([before(&right), b, left[1]]) <= 0
        {
            continue;
        }
        owner.extend(right.pairs().map(|(&a, &b)| ([a, b], one)));
        parts[one] = left
            .iter()
            .take(left.len() - 1)
            .chain(right.iter().take(right.len() - 1))
            .copied()
            .collect();
        parts[two].all.clear();
    }
    parts
        .iter()
        .filter(|part| !part.all.is_empty())
        .map(|part| part.iter().map(|&place| ring[place]).collect())
        .collect()
}

/// Lays triangles over what is to the left of the edges. The number of them that had to be forced, and one more if the edges meet.
pub fn region(flat: &impl Flat, edges: &[[usize; 2]], out: &mut Vec<[usize; 3]>) -> usize {
    let crossed = usize::from(!apart(flat, edges));
    let mut rings = rings(flat, edges);
    while let Some(at) = rings
        .iter()
        .position(|ring| area(flat, ring).is_sign_negative())
    {
        let hole = rings.swap_remove(at);
        let Some([number, place, start]) = bridge(flat, &rings, &hole) else {
            rings.push(hole);
            break;
        };
        let Some(ring) = rings.get_mut(number) else {
            break;
        };
        let way: Vec<usize> = hole
            .iter()
            .cycle()
            .skip(start)
            .take(hole.len() + 1)
            .chain([&ring[place]])
            .copied()
            .collect();
        ring.all.splice((place + 1)..=place, way);
    }
    let forced: usize = rings.iter().map(|ring| ears(flat, ring, out)).sum();
    crossed + forced
}

fn area(flat: &impl Flat, ring: &List<usize>) -> f64 {
    let Some([left, _]) = ring.all.first().map(|&place| flat.at(place)) else {
        return 0.0;
    };
    ring.pairs()
        .map(|(&a, &b)| (flat.at(a), flat.at(b)))
        .map(|(a, b)| (a[0] - left) * b[1] - a[1] * (b[0] - left))
        .sum()
}

fn rings(flat: &impl Flat, edges: &[[usize; 2]]) -> Vec<List<usize>> {
    let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &[a, b] in edges {
        next.entry(a).or_default().push(b);
    }
    let mut out = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let Some(first) = next.get_mut(&start).and_then(Vec::pop) else {
            break;
        };
        let mut ring = List::from(vec![start]);
        let (mut from, mut here) = (start, first);
        while here != start
            || next.get(&here).is_some_and(|ways| {
                ways.iter()
                    .any(|&way| sooner(flat, [from, here], way, first))
            })
        {
            ring.all.push(here);
            let Some(ways) = next.get_mut(&here) else {
                break;
            };
            let best = ways.iter().copied().enumerate().reduce(|best, way| {
                if sooner(flat, [from, here], way.1, best.1) {
                    way
                } else {
                    best
                }
            });
            let Some((at, way)) = best else { break };
            ways.swap_remove(at);
            (from, here) = (here, way);
        }
        out.push(ring);
        next.retain(|_, ways| !ways.is_empty());
    }
    out
}

fn sooner(flat: &impl Flat, [from, here]: [usize; 2], a: usize, b: usize) -> bool {
    let side = |place: usize| flat.turn([here, from, place]);
    match side(a).cmp(&side(b)) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => flat.turn([here, a, b]).is_negative(),
    }
}

fn within(flat: &impl Flat, ring: &List<usize>, at: usize, place: usize) -> bool {
    let (last, here, next) = (
        ring[(at + ring.len() - 1) % ring.len()],
        ring[at],
        ring[(at + 1) % ring.len()],
    );
    let (one, other) = (
        flat.turn([last, here, place]).is_positive(),
        flat.turn([here, next, place]).is_positive(),
    );
    match flat.turn([last, here, next]) {
        1 => one && other,
        -1 => one || other,
        _ => other,
    }
}

fn blocked(flat: &impl Flat, a: usize, b: usize, ring: &List<usize>) -> bool {
    let around = |ends: [usize; 2]| {
        let [one, other] = ends.map(|end| flat.at(end)).map(|[x, y]| [x, y, 0.0]);
        Bounds::around([&one, &other])
    };
    let near = around([a, b]);
    ring.pairs().any(|(&c, &d)| {
        ![c, d].iter().any(|end| [a, b].contains(end))
            && near.meets(&around([c, d]))
            && astride(flat, [a, b], [c, d])
    })
}

fn bridge(flat: &impl Flat, rings: &[List<usize>], hole: &List<usize>) -> Option<[usize; 3]> {
    let mut order: Vec<(usize, usize)> = hole.iter().copied().enumerate().collect();
    order.sort_by(|a, b| flat.at(a.1)[0].total_cmp(&flat.at(b.1)[0]));
    for (start, here) in order {
        let [x, y] = flat.at(here);
        let far = |place: usize| {
            let [to_x, to_y] = flat.at(place);
            (to_x - x).powi(2) + (to_y - y).powi(2)
        };
        let mut near: Vec<(f64, usize, usize)> = Vec::new();
        for (number, ring) in rings.iter().enumerate() {
            near.extend(
                ring.iter()
                    .enumerate()
                    .map(|(at, &place)| (far(place), number, at)),
            );
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        for (_, number, at) in near {
            let Some(ring) = rings.get(number) else {
                continue;
            };
            let there = ring[at];
            if there != here
                && within(flat, hole, start, there)
                && within(flat, ring, at, here)
                && !rings
                    .iter()
                    .chain([hole])
                    .any(|ring| blocked(flat, here, there, ring))
            {
                return Some([number, at, start]);
            }
        }
    }
    None
}

fn ears(flat: &impl Flat, ring: &List<usize>, out: &mut Vec<[usize; 3]>) -> usize {
    let all = ring.len();
    let mut before: List<usize> = (0..all).map(|at| (at + all - 1) % all).collect();
    let mut after: List<usize> = (0..all).map(|at| (at + 1) % all).collect();
    let mut gone: List<bool> = vec![false; all].into();
    let triangle = |before: &List<usize>, at: usize, after: &List<usize>| {
        [ring[before[at]], ring[at], ring[after[at]]]
    };
    let dents: Vec<usize> = (0..all)
        .filter(|&at| flat.turn(triangle(&before, at, &after)) <= 0)
        .collect();
    let (mut left, mut at, mut idle, mut forced) = (all, 0, 0, 0);
    while left > 2 {
        let corners = triangle(&before, at, &after);
        let force = idle == left;
        if force
            || ear(
                flat,
                corners,
                dents
                    .iter()
                    .filter(|dent| !gone[**dent])
                    .map(|&dent| ring[dent]),
            )
        {
            forced += usize::from(force);
            out.extend((corners[0] != corners[2]).then_some(corners));
            gone[at] = true;
            let (last, next) = (before[at], after[at]);
            (after[last], before[next]) = (next, last);
            left -= 1;
            idle = 0;
            at = after[next];
        } else {
            idle += 1;
            at = after[at];
        }
    }
    forced
}

fn ear(flat: &impl Flat, corners: [usize; 3], mut dents: impl Iterator<Item = usize>) -> bool {
    let [a, b, c] = corners;
    if a == c || flat.turn(corners) <= 0 {
        return false;
    }
    let places = corners.map(|place| flat.at(place));
    let least =
        |axis: fn(&[f64; 2]) -> f64| places.iter().map(axis).fold(f64::INFINITY, f64::min) - ROOM;
    let most = |axis: fn(&[f64; 2]) -> f64| {
        places.iter().map(axis).fold(f64::NEG_INFINITY, f64::max) + ROOM
    };
    let (across, upward) = (
        least(|place| place[0])..=most(|place| place[0]),
        least(|place| place[1])..=most(|place| place[1]),
    );
    !dents.any(|dent| {
        let place = flat.at(dent);
        !corners.contains(&dent)
            && across.contains(&place[0])
            && upward.contains(&place[1])
            && [[a, b], [b, c], [c, a]]
                .iter()
                .all(|&[from, to]| flat.turn([from, to, dent]) >= 0)
    })
}

#[cfg(test)]
mod tests;

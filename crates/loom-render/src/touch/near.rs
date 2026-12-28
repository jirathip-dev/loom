use super::tree::{Node, Tree, apart, around, off};
use super::triangle::{Between, Share, Triangle, across, at_least, between, edges, nearest, over};
use super::unsure;
use crate::Bounds;
use glam::DVec3;

/// A thing's surface in one pose, as the searches see it.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub tree: &'a Tree,
    pub triangles: &'a [Triangle],
    pub boxes: &'a [Bounds],
    /// Whether what is straight under any triangle of it, its edges too, is inside it, whichever way that faces.
    pub ground: bool,
}

/// A triangle of a body and a place on it.
#[derive(Clone, Copy, Debug)]
pub struct On {
    pub triangle: usize,
    pub share: Share,
}

/// The nearest places of two bodies and how far apart they are.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub on: [On; 2],
    pub apart: f64,
}

/// Parts of a body still to look at, the last one first, and the square of the least way to each.
pub type Open = Vec<(f64, usize)>;

const HALF_BIT: f64 = 5.9e-8;

fn wide(of: &Bounds) -> f32 {
    of.min.distance_squared(of.max)
}

fn ordered(from: DVec3, to: DVec3) -> (DVec3, DVec3, i32) {
    if from.x < to.x {
        (from, to, 1)
    } else {
        (to, from, -1)
    }
}

fn beside(low: DVec3, high: DVec3, p: DVec3) -> f64 {
    (high.x - low.x) * (p.z - low.z) - (high.z - low.z) * (p.x - low.x)
}

fn turns(of: &Triangle, p: DVec3) -> i32 {
    let mut sum = 0;
    for (from, to) in edges(of) {
        let (low, high, way) = ordered(from, to);
        if low.x <= p.x && p.x < high.x && beside(low, high, p) < 0.0 {
            sum += way;
        }
    }
    sum
}

fn shades(of: &Triangle, p: DVec3) -> bool {
    let on_edge = |(from, to): (DVec3, DVec3)| {
        let (low, high, _) = ordered(from, to);
        let along = low.x <= p.x && p.x <= high.x;
        let across = low.z.min(high.z) <= p.z && p.z <= low.z.max(high.z);
        along && across && beside(low, high, p).abs() <= 0.0
    };
    across(of).y.abs() > 0.0 && (turns(of, p) != 0 || edges(of).into_iter().any(on_edge))
}

/// Whether a triangle that is over or under `p` is over it.
pub fn hides(of: &Triangle, p: DVec3) -> bool {
    let [a, b, c] = *of;
    let (low, high) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
    let up = across(of);
    let rise = (up.x * (p.x - a.x) + up.z * (p.z - a.z)) / up.y;
    let here = a.y - rise;
    let here = if here.is_nan() { high } else { here };
    here.clamp(low, high) > p.y
}

impl Body<'_> {
    pub fn whole(&self) -> Option<&Bounds> {
        self.boxes.first()
    }

    /// The box of all that is inside it.
    pub fn holds(&self) -> Option<Bounds> {
        let whole = *self.whole()?;
        let min = if self.ground {
            whole.min.with_y(f32::NEG_INFINITY)
        } else {
            whole.min
        };
        Some(Bounds { min, ..whole })
    }

    pub fn at(&self, on: On) -> Option<DVec3> {
        self.triangles.get(on.triangle).map(|of| over(of, on.share))
    }

    /// Every triangle whose own box meets the one from `low` to `high`.
    pub fn within(&self, low: DVec3, high: DVec3) -> Vec<usize> {
        let (mut found, mut open) = (Vec::new(), vec![0]);
        while let Some(at) = open.pop() {
            let meets = self.boxes.get(at).is_some_and(|own| {
                own.min.as_dvec3().cmple(high).all() && low.cmple(own.max.as_dvec3()).all()
            });
            match self.tree.node(at).filter(|_| meets) {
                Some(Node::Split([a, b])) => open.extend([b, a]),
                Some(Node::Leaf(triangle)) => found.push(triangle),
                None => {}
            }
        }
        found
    }

    /// Whether some of it is nearer to `piece` than `far`.
    pub fn comes_within(&self, far: f64, piece: &Triangle) -> bool {
        let (own, least) = (around(piece), far * far);
        let mut open = vec![0];
        while let Some(at) = open.pop() {
            let near = self.boxes.get(at);
            let near = near.is_some_and(|near| apart(near, &own) < least);
            match self.tree.node(at).filter(|_| near) {
                Some(Node::Split(parts)) => open.extend(parts),
                Some(Node::Leaf(triangle)) => {
                    let of = self.triangles.get(triangle);
                    if of.is_some_and(|of| between(of, piece).squared < least) {
                        return true;
                    }
                }
                None => {}
            }
        }
        false
    }

    fn counts(&self, of: &Triangle, p: DVec3) -> i32 {
        if self.ground {
            i32::from(shades(of, p))
        } else {
            turns(of, p)
        }
    }

    /// Whether `p` is inside: how often the surface goes round it, counted on the line straight up, or for ground whether that line meets any of it.
    pub fn around(&self, p: DVec3, open: &mut Open) -> bool {
        let mut sum = 0;
        open.clear();
        open.push((0.0, 0));
        while let Some((_, at)) = open.pop() {
            let holds = self.boxes.get(at).is_some_and(|own| {
                let (min, max) = (own.min.as_dvec3(), own.max.as_dvec3());
                min.x <= p.x && p.x <= max.x && min.z <= p.z && p.z <= max.z && p.y <= max.y
            });
            match self.tree.node(at).filter(|_| holds) {
                Some(Node::Split(parts)) => open.extend(parts.map(|part| (0.0, part))),
                Some(Node::Leaf(triangle)) => {
                    let of = self.triangles.get(triangle);
                    let turned = of.map_or(0, |of| self.counts(of, p));
                    if turned != 0 && of.is_some_and(|of| hides(of, p)) {
                        sum += turned;
                    }
                }
                None => {}
            }
        }
        sum != 0
    }

    fn on(&self, triangle: usize, p: DVec3) -> Option<(On, f64)> {
        let (share, squared) = nearest(p, self.triangles.get(triangle)?);
        Some((On { triangle, share }, squared))
    }

    /// A place no more than `slack` further from `p` than the nearest one, and how far it is, the sooner the nearer `guess` is to it.
    pub fn nearest(
        &self,
        p: DVec3,
        slack: f64,
        guess: usize,
        open: &mut Open,
    ) -> Option<(On, f64)> {
        let below = |squared: f64| {
            let near = (squared.sqrt() - slack).max(0.0);
            near * near
        };
        let mut best = self.on(guess, p);
        let mut most = best.map_or(f64::INFINITY, |(_, squared)| below(squared));
        open.clear();
        open.push((0.0, 0));
        while let Some((least, at)) = open.pop() {
            if least >= most {
                continue;
            }
            match self.tree.node(at) {
                Some(Node::Leaf(triangle)) => {
                    let found = self.on(triangle, p);
                    if let Some((_, squared)) = found.filter(|(_, squared)| *squared < most) {
                        (best, most) = (found, below(squared));
                    }
                }
                Some(Node::Split(parts)) => {
                    let far = |part| self.boxes.get(part).map_or(0.0, |own| off(own, p));
                    let [a, b] = parts.map(|part| (far(part), part));
                    open.extend(if a.0 < b.0 { [b, a] } else { [a, b] });
                }
                None => {}
            }
        }
        best.map(|(on, squared)| (on, squared.sqrt()))
    }

    fn split(&self, at: usize) -> Option<[usize; 2]> {
        match self.tree.node(at)? {
            Node::Split(parts) => Some(parts),
            Node::Leaf(_) => None,
        }
    }

    fn leaf(&self, at: usize) -> Option<usize> {
        match self.tree.node(at)? {
            Node::Leaf(triangle) => Some(triangle),
            Node::Split(_) => None,
        }
    }
}

type Parts = [usize; 2];

fn smaller(bodies: &[Body<'_>; 2], [i, j]: Parts) -> Option<[Parts; 2]> {
    let [one, other] = bodies;
    let (first, second) = (one.split(i), other.split(j));
    let size = |body: &Body<'_>, at: usize| body.boxes.get(at).map_or(0.0, wide);
    match (first, second) {
        (Some(parts), None) => Some(parts.map(|part| [part, j])),
        (Some(parts), Some(_)) if size(one, i) >= size(other, j) => {
            Some(parts.map(|part| [part, j]))
        }
        (_, Some(parts)) => Some(parts.map(|part| [i, part])),
        (None, None) => None,
    }
}

fn meet([one, other]: &[Body<'_>; 2], [i, j]: Parts, below: f64) -> Option<Near> {
    let (a, b) = one.triangles.get(i).zip(other.triangles.get(j))?;
    if at_least(a, b) >= below {
        return None;
    }
    let Between { shares, squared } = between(a, b);
    let [first, second] = shares;
    let on = [(i, first), (j, second)].map(|(triangle, share)| On { triangle, share });
    let apart = squared.sqrt();
    (apart < below).then_some(Near { on, apart })
}

/// The nearest places of two bodies no further apart than `reach`, and what an `f32` cannot tell from it that way, at most `slack` further apart than the nearest two are. `guess` is a place on each that may be near, which makes it sooner.
pub fn closest(
    bodies: [Body<'_>; 2],
    reach: f64,
    slack: f64,
    guess: Option<[On; 2]>,
) -> Option<Near> {
    let [one, other] = &bodies;
    let least = |[i, j]: Parts| {
        let boxes = one.boxes.get(i).zip(other.boxes.get(j));
        boxes.map(|(a, b)| apart(a, b))
    };
    let held = |near: &Near| {
        let [on, there] = near.on;
        let ends = one.at(on).zip(other.at(there));
        near.apart <= reach + ends.map_or(0.0, |(from, to)| HALF_BIT * unsure(from, to))
    };
    let widest = |body: &Body<'_>| {
        let whole = body.whole().copied();
        whole.map_or(0.0, |of| {
            let far = of.min.abs().max(of.max.abs()).as_dvec3();
            HALF_BIT * far.max(DVec3::ONE).element_sum()
        })
    };
    let furthest = reach + widest(one).max(widest(other));
    let mut best = guess.and_then(|on| meet(&bodies, on.map(|on| on.triangle), f64::INFINITY));
    let spare = |best: &Near| if held(best) { slack } else { 0.0 };
    let mut open = vec![(least([0, 0])?, [0, 0])];
    while let Some((low, parts)) = open.pop() {
        let far = low.sqrt();
        if far > furthest || best.is_some_and(|best| far + spare(&best) >= best.apart) {
            continue;
        }
        if let Some(halves) = smaller(&bodies, parts) {
            let [a, b] = halves.map(|half| (least(half).unwrap_or(0.0), half));
            open.extend(if a.0 < b.0 { [b, a] } else { [a, b] });
            continue;
        }
        let [i, j] = parts;
        let Some((i, j)) = one.leaf(i).zip(other.leaf(j)) else {
            continue;
        };
        let below = best.map_or(f64::INFINITY, |best| best.apart - spare(&best));
        best = meet(&bodies, [i, j], below).or(best);
    }
    best.filter(held)
}

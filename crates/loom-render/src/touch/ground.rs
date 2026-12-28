use super::near::{Body, Open, hides};
use super::noise;
use super::tree::{Node, around, off};
use super::triangle::{Triangle, across, edges, over};
use crate::Bounds;
use glam::{DVec2, DVec3};

fn cut(shape: &[DVec3], side: DVec3) -> Vec<DVec3> {
    let mut kept = Vec::with_capacity(shape.len() + 1);
    let next = shape.iter().cycle().skip(1);
    for (from, to) in shape.iter().zip(next) {
        let (here, there) = (side.dot(*from), side.dot(*to));
        if here >= 0.0 {
            kept.push(*from);
        }
        if (here < 0.0) != (there < 0.0) {
            kept.push(from.lerp(*to, here / (here - there)));
        }
    }
    kept
}

fn under(piece: &Triangle, roof: &Triangle, least: f64) -> Option<DVec3> {
    let up = across(roof);
    if up.y.abs() <= 0.0 {
        return None;
    }
    let unsure = piece.iter().chain(roof).map(|at| noise(*at));
    let unsure = unsure.fold(0.0, f64::max);
    let mut shape = vec![DVec3::X, DVec3::Y, DVec3::Z];
    for (from, to) in edges(roof) {
        let way = (to - from) * up.y.signum();
        let side = piece.map(|p| way.z * (p.x - from.x) - way.x * (p.z - from.z));
        let spare = DVec3::splat(unsure * way.x.hypot(way.z));
        shape = cut(&shape, DVec3::from(side) + spare);
    }
    let [a, ..] = *roof;
    let drop = DVec3::from(piece.map(|p| up.dot(a - p) / up.y));
    let low = |of: &DVec3| drop.dot(*of);
    let deepest = shape.iter().copied();
    let deepest = deepest.max_by(|one, other| low(one).total_cmp(&low(other)))?;
    let count: f64 = shape.iter().map(|_| 1.0).sum();
    let centre = shape.iter().sum::<DVec3>() / count;
    let (most, there) = (low(&deepest), low(&centre));
    let part = most / (most - there.min(0.0));
    (most > least).then(|| deepest.lerp(centre, part * 0.5))
}

fn off_side((from, to): (DVec3, DVec3), p: DVec3) -> Option<f64> {
    let flat = |of: DVec3| DVec2::new(of.x, of.z);
    let (along, off) = (flat(to - from), flat(p - from));
    let share = (off.dot(along) / along.length_squared()).clamp(0.0, 1.0);
    let share = if share.is_nan() { 0.0 } else { share };
    let high = from.y + (to.y - from.y) * share;
    (high >= p.y).then(|| off.distance(along * share))
}

impl Body<'_> {
    /// How far `p`, a place that is not inside, is from all that is inside this ground, whose sides go straight down from its open edges, if that is less than `most`; `most` for any other body.
    pub fn off_sides(&self, p: DVec3, most: f64) -> f64 {
        let (mut least, mut open) = (most, vec![0]);
        while let Some(at) = open.pop().filter(|_| self.ground) {
            let near = self.boxes.get(at).is_some_and(|own| {
                let own = Bounds {
                    min: own.min.with_y(f32::NEG_INFINITY),
                    ..*own
                };
                off(&own, p) < least * least
            });
            match self.tree.node(at).filter(|_| near) {
                Some(Node::Split(parts)) => open.extend(parts),
                Some(Node::Leaf(triangle)) => {
                    let of = self.triangles.get(triangle);
                    let roof = of.filter(|of| across(of).y.abs() > 0.0);
                    let sides = roof.into_iter().flat_map(edges);
                    let sides = sides.filter_map(|side| off_side(side, p));
                    least = sides.fold(least, f64::min);
                }
                None => {}
            }
        }
        least
    }

    fn roofs<T>(
        &self,
        own: &Bounds,
        open: &mut Open,
        each: impl Fn(&Triangle) -> Option<T>,
    ) -> Option<T> {
        open.clear();
        open.push((0.0, 0));
        while let Some((_, at)) = open.pop() {
            let over = self.boxes.get(at).is_some_and(|roof| {
                roof.min.x <= own.max.x
                    && own.min.x <= roof.max.x
                    && roof.min.z <= own.max.z
                    && own.min.z <= roof.max.z
                    && roof.max.y > own.min.y
            });
            match self.tree.node(at).filter(|_| over) {
                Some(Node::Split(parts)) => open.extend(parts.map(|part| (0.0, part))),
                Some(Node::Leaf(triangle)) => {
                    let found = self.triangles.get(triangle).and_then(&each);
                    if found.is_some() {
                        return found;
                    }
                }
                None => {}
            }
        }
        None
    }

    /// Whether some of this ground may hang over some of `own`; if not, nothing there is inside it.
    pub fn hangs(&self, own: &Bounds, open: &mut Open) -> bool {
        self.roofs(own, open, |_| Some(())).is_some()
    }

    /// How much each corner of `piece` counts at a place of it that is more than `least` straight under this ground, if there is one. That place is inside, though the last bits of 64 may put it beside the edge it is under. Ground ends at open edges, so a piece may be under its middle though all its corners are out and it goes through no triangle.
    pub fn beneath(&self, piece: &Triangle, least: f64, open: &mut Open) -> Option<DVec3> {
        let near = around(piece);
        let own = Bounds {
            min: near.min.map(f32::next_down),
            max: near.max.map(f32::next_up),
        };
        self.roofs(&own, open, |roof| {
            let share = under(piece, roof, least)?;
            let at = over(piece, [share.y, share.z]);
            hides(roof, at).then_some(share)
        })
    }
}

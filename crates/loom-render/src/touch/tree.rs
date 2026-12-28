use super::triangle::Triangle;
use crate::Bounds;
use glam::{DVec3, Vec3};

/// One part of a tree: two smaller parts, or one triangle.
#[derive(Clone, Copy, Debug)]
pub enum Node {
    Split([usize; 2]),
    Leaf(usize),
}

/// The triangles of a thing at rest, near ones together. It keeps its form as the thing bends, and only its boxes are made again.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
}

pub fn joined(one: Bounds, other: Bounds) -> Bounds {
    Bounds {
        min: one.min.min(other.min),
        max: one.max.max(other.max),
    }
}

pub fn around(of: &Triangle) -> Bounds {
    let [a, b, c] = of.map(DVec3::as_vec3);
    Bounds {
        min: a.min(b).min(c),
        max: a.max(b).max(c),
    }
}

/// The square of the least way between two boxes.
pub fn apart(one: &Bounds, other: &Bounds) -> f64 {
    let [one, other] = [one, other].map(|of| (of.min.as_dvec3(), of.max.as_dvec3()));
    let off = (one.0 - other.1).max(other.0 - one.1);
    off.max(DVec3::ZERO).length_squared()
}

/// The square of the least way from a box to a point.
pub fn off(of: &Bounds, p: DVec3) -> f64 {
    let off = (of.min.as_dvec3() - p).max(p - of.max.as_dvec3());
    off.max(DVec3::ZERO).length_squared()
}

pub fn middle(of: &Bounds) -> DVec3 {
    (of.min.as_dvec3() + of.max.as_dvec3()) * 0.5
}

impl Tree {
    pub fn new(triangles: &[Triangle]) -> Self {
        let mut order: Vec<(usize, DVec3)> = triangles
            .iter()
            .map(|of| middle(&around(of)))
            .enumerate()
            .collect();
        let mut tree = Self::default();
        tree.grow(&mut order);
        tree
    }

    fn grow(&mut self, part: &mut [(usize, DVec3)]) {
        if let [(only, _)] = part {
            self.nodes.push(Node::Leaf(*only));
            return;
        }
        let Some((_, first)) = part.first().copied() else {
            return;
        };
        let (low, high) = part.iter().fold((first, first), |(low, high), (_, at)| {
            (low.min(*at), high.max(*at))
        });
        let axis = (high - low).max_position();
        let key = |at: DVec3| at.to_array().into_iter().nth(axis).unwrap_or_default();
        part.sort_unstable_by(|a, b| key(a.1).total_cmp(&key(b.1)).then(a.0.cmp(&b.0)));
        let (near, far) = part.split_at_mut(part.len() / 2);
        let own = self.nodes.len();
        self.nodes.push(Node::Leaf(0));
        self.grow(near);
        let second = self.nodes.len();
        self.grow(far);
        if let Some(node) = self.nodes.get_mut(own) {
            *node = Node::Split([own + 1, second]);
        }
    }

    pub fn node(&self, at: usize) -> Option<Node> {
        self.nodes.get(at).copied()
    }

    /// A box a node around `triangles`, which are the tree's own, bent.
    pub fn boxes(&self, triangles: &[Triangle]) -> Vec<Bounds> {
        let none = Bounds {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
        };
        let mut boxes = vec![none; self.nodes.len()];
        for (at, node) in self.nodes.iter().enumerate().rev() {
            let own = match node {
                Node::Leaf(triangle) => triangles.get(*triangle).map(around),
                Node::Split([a, b]) => boxes
                    .get(*a)
                    .zip(boxes.get(*b))
                    .map(|(a, b)| joined(*a, *b)),
            };
            if let Some((slot, own)) = boxes.get_mut(at).zip(own) {
                *slot = own;
            }
        }
        boxes
    }
}

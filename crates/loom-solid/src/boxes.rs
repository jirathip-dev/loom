use crate::{
    axis::{Axis, each},
    list::List,
    number,
};

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub low: [f64; 3],
    pub high: [f64; 3],
}

impl Bounds {
    pub const NONE: Self = Self {
        low: [f64::INFINITY; 3],
        high: [f64::NEG_INFINITY; 3],
    };

    pub fn tight<'a>(places: impl IntoIterator<Item = &'a [f64; 3]>) -> Self {
        places.into_iter().fold(Self::NONE, |all, place| {
            all.with(&Self {
                low: *place,
                high: *place,
            })
        })
    }

    /// The box round some places, grown by far more than they can be off.
    pub fn around<'a>(places: impl IntoIterator<Item = &'a [f64; 3]>) -> Self {
        let tight = Self::tight(places);
        Self {
            low: tight.low.map(|x| x - 1e-3),
            high: tight.high.map(|x| x + 1e-3),
        }
    }

    pub fn with(&self, other: &Self) -> Self {
        Self {
            low: each(|axis| axis.of(&self.low).min(axis.of(&other.low))),
            high: each(|axis| axis.of(&self.high).max(axis.of(&other.high))),
        }
    }

    pub fn size(&self) -> [f64; 3] {
        each(|axis| axis.of(&self.high) - axis.of(&self.low))
    }

    pub fn meets(&self, other: &Self) -> bool {
        let meets = |axis: Axis| {
            axis.of(&self.low) <= axis.of(&other.high) && axis.of(&other.low) <= axis.of(&self.high)
        };
        meets(Axis::X) && meets(Axis::Y) && meets(Axis::Z)
    }
}

/// Boxes in a tree, the first child of a node right behind it.
#[derive(Default)]
pub struct Tree(List<Node>);

struct Node {
    around: Bounds,
    next: usize,
    leaf: bool,
}

impl Tree {
    pub fn new(boxes: impl IntoIterator<Item = Bounds>) -> Self {
        let mut all: Vec<(usize, Bounds)> = boxes.into_iter().enumerate().collect();
        let mut tree = Self::default();
        tree.0.all.reserve(2 * all.len());
        tree.grow(&mut all);
        tree
    }

    fn grow(&mut self, boxes: &mut [(usize, Bounds)]) {
        let around = boxes.iter().fold(Bounds::NONE, |all, one| all.with(&one.1));
        match boxes {
            [] => {}
            [(thing, _)] => self.0.all.push(Node {
                around,
                next: *thing,
                leaf: true,
            }),
            _ => {
                let axis = Axis::longest(&around.size());
                let middle = |one: &(usize, Bounds)| axis.of(&one.1.low) + axis.of(&one.1.high);
                let half = boxes.len() / 2;
                boxes.select_nth_unstable_by(half, |a, b| {
                    middle(a).total_cmp(&middle(b)).then(a.0.cmp(&b.0))
                });
                let here = self.0.len();
                self.0.all.push(Node {
                    around,
                    next: 0,
                    leaf: false,
                });
                let (first, second) = boxes.split_at_mut(half);
                self.grow(first);
                self.0[here].next = self.0.len();
                self.grow(second);
            }
        }
    }

    /// Hands out the number of each box that meets this one.
    pub fn find(&self, near: &Bounds, mut each: impl FnMut(usize)) {
        let mut open = Vec::with_capacity(number::index(usize::BITS));
        open.extend((!self.0.all.is_empty()).then_some(0));
        while let Some(at) = open.pop() {
            let node = &self.0[at];
            if !node.around.meets(near) {
                continue;
            }
            if node.leaf {
                each(node.next);
            } else {
                open.extend([node.next, at + 1]);
            }
        }
    }
}

#[cfg(test)]
mod tests;

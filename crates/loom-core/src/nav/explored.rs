use serde::{Deserialize, Serialize};

use super::{AreaShape, CellPos, NavGrid, index_in};

/// What the viewers know of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Seen {
    Never,
    Before,
    Now,
}

/// Where a viewer stands and how far it sees, in cells.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewer {
    pub cell: CellPos,
    pub radius: f32,
}

/// One grid's memory of what was seen, a bit a cell, so equal knowledge saves and hashes equal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explored {
    origin: CellPos,
    width: u32,
    height: u32,
    now: Vec<u64>,
    ever: Vec<u64>,
}

impl Explored {
    /// Nothing seen yet, over the cells `grid` covers.
    #[must_use]
    pub fn over(grid: &NavGrid) -> Self {
        let words = grid.costs.len().div_ceil(64);
        Self {
            origin: grid.origin,
            width: grid.width,
            height: grid.height,
            now: vec![0; words],
            ever: vec![0; words],
        }
    }

    /// What is known of `cell`; a cell off the grid is never seen.
    #[must_use]
    pub fn seen(&self, cell: CellPos) -> Seen {
        let Some((word, bit)) = self.slot(cell) else {
            return Seen::Never;
        };
        let set = |words: &[u64]| words.get(word).is_some_and(|bits| bits & bit != 0);
        if set(&self.now) {
            Seen::Now
        } else if set(&self.ever) {
            Seen::Before
        } else {
            Seen::Never
        }
    }

    /// Replaces what is seen now by what `viewers` see through `sight`, with the walls beside it.
    pub fn look(&mut self, sight: &NavGrid, viewers: &[Viewer]) {
        self.now.fill(0);
        for viewer in viewers {
            let shape = AreaShape::Circle {
                centre: viewer.cell,
                radius: viewer.radius,
            };
            for cell in sight.area(&shape, Some(viewer.cell)) {
                self.mark(cell);
                for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))) {
                    let beside = CellPos::new(cell.x.saturating_add(dx), cell.z.saturating_add(dz));
                    if !sight.cost(beside).walkable() && shape.contains(beside) {
                        self.mark(beside);
                    }
                }
            }
        }
    }

    fn slot(&self, cell: CellPos) -> Option<(usize, u64)> {
        let index = index_in(self.origin, self.width, self.height, cell)?;
        Some((index / 64, 1 << (index % 64)))
    }

    fn mark(&mut self, cell: CellPos) {
        if let Some((word, bit)) = self.slot(cell) {
            for words in [&mut self.now, &mut self.ever] {
                if let Some(bits) = words.get_mut(word) {
                    *bits |= bit;
                }
            }
        }
    }
}

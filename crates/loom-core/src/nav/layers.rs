use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{CellPos, NavGrid, Reach, TileCost, octile, search};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
/// Position of a layer in the order the layers were added.
pub struct LayerId(pub u16);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
/// Number of a link, never reused within one [`LayeredNav`].
pub struct LinkId(pub u32);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
/// A cell on one layer, ordered by layer and then by cell.
pub struct LayerCell {
    pub layer: LayerId,
    pub cell: CellPos,
}

impl LayerCell {
    #[must_use]
    pub const fn new(layer: LayerId, cell: CellPos) -> Self {
        Self { layer, cell }
    }
}

/// A stair, ladder or drop: a step between two cells at its own price, at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavLink {
    pub from: LayerCell,
    pub to: LayerCell,
    pub price: u32,
    pub two_way: bool,
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Layer {
    grid: NavGrid,
    height: f32,
}

/// Navigation grids stacked at heights and joined by links, searched as one graph.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayeredNav {
    layers: Vec<Layer>,
    links: BTreeMap<LinkId, NavLink>,
    next_link: u32,
}

type Exits = BTreeMap<LayerCell, Vec<(LayerCell, u32)>>;

impl LayeredNav {
    /// Adds a layer at a world height; `None` for a non-finite height or a differing cell size.
    pub fn add_layer(&mut self, grid: NavGrid, height: f32) -> Option<LayerId> {
        let id = LayerId(u16::try_from(self.layers.len()).ok()?);
        let fits = self
            .layers
            .first()
            .is_none_or(|first| first.grid.cell_size().to_bits() == grid.cell_size().to_bits());
        if !fits || !height.is_finite() {
            return None;
        }
        self.layers.push(Layer { grid, height });
        Some(id)
    }

    #[must_use]
    pub fn layer(&self, id: LayerId) -> Option<&NavGrid> {
        self.layers.get(usize::from(id.0)).map(|layer| &layer.grid)
    }

    /// Sets the movement cost of `at` if it lies inside an existing layer.
    pub fn set_cost(&mut self, at: LayerCell, cost: TileCost) {
        self.fill_rect(at.layer, at.cell, at.cell, cost);
    }

    /// [`NavGrid::fill_rect`] on one layer; nothing happens if there is no such layer.
    pub fn fill_rect(&mut self, id: LayerId, min: CellPos, max: CellPos, cost: TileCost) {
        if let Some(layer) = self.layers.get_mut(usize::from(id.0)) {
            layer.grid.fill_rect(min, max, cost);
        }
    }

    /// Adds a link; `None` if it names a missing layer or the ids are spent.
    pub fn add_link(&mut self, link: NavLink) -> Option<LinkId> {
        self.layer(link.from.layer)?;
        self.layer(link.to.layer)?;
        let id = LinkId(self.next_link);
        self.next_link = self.next_link.checked_add(1)?;
        self.links.insert(id, link);
        Some(id)
    }

    pub fn remove_link(&mut self, id: LinkId) -> Option<NavLink> {
        self.links.remove(&id)
    }

    /// Opens or closes a link; false if there is no such link.
    pub fn set_open(&mut self, id: LinkId, open: bool) -> bool {
        self.links.get_mut(&id).is_some_and(|link| {
            link.open = open;
            true
        })
    }

    /// Every link in id order.
    pub fn links(&self) -> impl ExactSizeIterator<Item = (LinkId, &NavLink)> + '_ {
        self.links.iter().map(|(&id, link)| (id, link))
    }

    /// Whether `at` is a walkable cell of an existing layer.
    #[must_use]
    pub fn walkable(&self, at: LayerCell) -> bool {
        self.layer(at.layer)
            .is_some_and(|grid| grid.cost(at.cell).walkable())
    }

    /// A lowest-cost path over cells and open links; on one unlinked layer, the grid's own path.
    #[must_use]
    pub fn find_path(&self, start: LayerCell, goal: LayerCell) -> Option<Vec<LayerCell>> {
        if !self.walkable(start) || !self.walkable(goal) {
            return None;
        }
        let floor = self
            .layers
            .iter()
            .map(|layer| layer.grid.cheapest_walkable())
            .min()
            .unwrap_or(1);
        let exits = self.exits();
        let guided = exits.iter().all(|(from, exits)| {
            exits
                .iter()
                .all(|(to, price)| *price >= octile(from.cell, to.cell, floor))
        });
        search::cheapest(
            start,
            goal,
            |at| {
                if guided {
                    octile(at.cell, goal.cell, floor)
                } else {
                    0
                }
            },
            |at| self.steps(&exits, at),
        )
    }

    /// Floods across layers through cells costing at most `budget`.
    #[must_use]
    pub fn reachable(&self, start: LayerCell, budget: u32) -> Reach<LayerCell> {
        if !self.walkable(start) {
            return Reach::default();
        }
        let exits = self.exits();
        Reach::flood(start, budget, |at| self.steps(&exits, at))
    }

    /// One layer's own sight, or a flat line clear of the walls of every layer from one height to the other.
    #[must_use]
    pub fn visible(&self, from: LayerCell, to: LayerCell) -> bool {
        let (Some(a), Some(b)) = (self.height(from.layer), self.height(to.layer)) else {
            return false;
        };
        if from.layer == to.layer {
            return self
                .layer(from.layer)
                .is_some_and(|grid| grid.visible(from.cell, to.cell));
        }
        if !self.walkable(from) || !self.walkable(to) {
            return false;
        }
        self.layers
            .iter()
            .filter(|layer| layer.height >= a.min(b) && layer.height <= a.max(b))
            .all(|layer| !walled(&layer.grid, from.cell, to.cell))
    }

    /// Cells in order within `radius` cells of `centre` in space, to `f32` rounding; `in_sight` keeps the visible ones.
    #[must_use]
    pub fn sphere(&self, centre: LayerCell, radius: f32, in_sight: bool) -> Vec<LayerCell> {
        let Some(height) = self.height(centre.layer) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        if !radius.is_finite() {
            return found;
        }
        for (id, layer) in (0..=u16::MAX).map(LayerId).zip(&self.layers) {
            let (rise, radius) = least_rise_and_most_radius(height, layer, f64::from(radius));
            if radius < rise {
                continue;
            }
            found.extend(
                layer
                    .grid
                    .disc(centre.cell, radius * radius - rise * rise)
                    .into_iter()
                    .map(|cell| LayerCell::new(id, cell))
                    .filter(|&at| !in_sight || self.visible(centre, at)),
            );
        }
        found
    }

    fn height(&self, id: LayerId) -> Option<f32> {
        self.layers.get(usize::from(id.0)).map(|layer| layer.height)
    }

    fn exits(&self) -> Exits {
        let mut exits = Exits::new();
        for link in self.links.values() {
            if !link.open || !self.walkable(link.from) || !self.walkable(link.to) {
                continue;
            }
            let price = link.price.max(1);
            exits.entry(link.from).or_default().push((link.to, price));
            if link.two_way {
                exits.entry(link.to).or_default().push((link.from, price));
            }
        }
        exits
    }

    fn steps(&self, exits: &Exits, at: LayerCell) -> Vec<(LayerCell, u32)> {
        let mut out: Vec<_> = self
            .layer(at.layer)
            .into_iter()
            .flat_map(|grid| grid.steps(at.cell))
            .map(|(cell, price)| (LayerCell::new(at.layer, cell), price))
            .collect();
        out.extend(exits.get(&at).into_iter().flatten());
        out
    }
}

fn least_rise_and_most_radius(height: f32, layer: &Layer, radius: f64) -> (f64, f64) {
    let [from, to, size, rounding] =
        [height, layer.height, layer.grid.cell_size(), f32::EPSILON].map(f64::from);
    let rise = (to - from).abs() / size;
    if rise == 0.0 {
        return (rise, radius);
    }
    let doubt = rounding * (rise + (from.abs() + to.abs()) / size);
    ((rise - doubt).max(0.0), radius * (1.0 + rounding))
}

fn walled(grid: &NavGrid, from: CellPos, to: CellPos) -> bool {
    let (from, to) = (from.min(to), from.max(to));
    let [from_x, from_z, to_x, to_z, left, low] =
        [from.x, from.z, to.x, to.z, grid.origin.x, grid.origin.z].map(i128::from);
    let (dx, dz) = (to_x - from_x, to_z - from_z);
    let slack = dx + dz.abs();
    let scale = (dx * 2).max(1);
    let bottom = low.max(from_z.min(to_z));
    let top = (low + i128::from(grid.height) - 1).min(from_z.max(to_z));
    (left.max(from_x)..=to_x.min(left + i128::from(grid.width) - 1)).any(|x| {
        let middle = (x - from_x) * dz * 2;
        let first = from_z - (slack - middle).div_euclid(scale);
        let last = from_z + (middle + slack).div_euclid(scale);
        (first.max(bottom)..=last.min(top)).any(|z| {
            i32::try_from(x)
                .ok()
                .zip(i32::try_from(z).ok())
                .is_some_and(|(x, z)| !grid.cost(CellPos::new(x, z)).walkable())
        })
    })
}

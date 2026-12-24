mod arc;
mod area;
mod explored;
mod layers;
#[cfg(kani)]
mod proofs;

pub use arc::{Arc, ArcHit, Struck};
pub use area::AreaShape;
pub use explored::{Explored, Seen, Viewer};
pub use layers::{LayerCell, LayerId, LayeredNav, LinkId, NavLink};

use std::cmp::Ordering;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::ids::id_type;
pub use crate::search::Reach;
use crate::search::shortest_path;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
/// Discrete grid coordinate for deterministic pathfinding.
pub struct CellPos {
    pub x: i32,
    pub z: i32,
}

impl CellPos {
    #[must_use]
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    const fn offset(self, dx: i32, dz: i32) -> Self {
        Self::new(self.x.saturating_add(dx), self.z.saturating_add(dz))
    }
}

id_type! {
    /// Caller-chosen price of a cardinal step onto a cell, 1.4 times it diagonal; zero is impassable.
    pub struct TileCost(pub u16);
}

impl TileCost {
    pub const IMPASSABLE: Self = Self(0);

    #[must_use]
    pub const fn walkable(self) -> bool {
        self.0 > 0
    }
}

const STEPS: [(i32, i32, u32); 8] = [
    (1, 0, 10),
    (-1, 0, 10),
    (0, 1, 10),
    (0, -1, 10),
    (1, 1, 14),
    (1, -1, 14),
    (-1, 1, 14),
    (-1, -1, 14),
];

/// Weighted 2D grid with deterministic 8-way A* pathfinding and string-pulled world routes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavGrid {
    origin: CellPos,
    width: u32,
    height: u32,
    pub(crate) cell_size: f32,
    costs: Vec<TileCost>,
}

impl NavGrid {
    /// Creates a grid filled with `fill` covering `width` by `height` cells from `origin`.
    #[must_use]
    pub fn new(origin: CellPos, width: u32, height: u32, cell_size: f32, fill: TileCost) -> Self {
        let len = usize::try_from(u64::from(width).saturating_mul(u64::from(height))).unwrap_or(0);
        Self {
            origin,
            width,
            height,
            cell_size: if cell_size.is_finite() && cell_size > 0.0 {
                cell_size
            } else {
                1.0
            },
            costs: vec![fill; len],
        }
    }

    pub(crate) fn index(&self, cell: CellPos) -> Option<usize> {
        index_in(self.origin, self.width, self.height, cell)
    }

    /// Reads the movement cost of `cell`, or [`TileCost::IMPASSABLE`] outside the grid.
    #[must_use]
    pub fn cost(&self, cell: CellPos) -> TileCost {
        self.index(cell)
            .and_then(|i| self.costs.get(i).copied())
            .unwrap_or(TileCost::IMPASSABLE)
    }

    /// Sets the movement cost of `cell` if it lies inside the grid.
    pub fn set_cost(&mut self, cell: CellPos, cost: TileCost) {
        if let Some(slot) = self.index(cell).and_then(|i| self.costs.get_mut(i)) {
            *slot = cost;
        }
    }

    /// Marks every cell inside an axis-aligned inclusive rectangle with `cost`.
    pub fn fill_rect(&mut self, min: CellPos, max: CellPos, cost: TileCost) {
        for z in min.z.min(max.z)..=min.z.max(max.z) {
            for x in min.x.min(max.x)..=min.x.max(max.x) {
                self.set_cost(CellPos::new(x, z), cost);
            }
        }
    }

    #[must_use]
    /// Converts a world XZ point to its enclosing grid cell.
    pub fn world_to_cell(&self, pos: Vec2) -> CellPos {
        if !pos.is_finite() {
            return self.origin;
        }
        cell_holding(pos, self.cell_size)
    }

    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "grid coordinates remain well below 2^24 where f32 is exact"
    )]
    #[must_use]
    /// Centre of `cell` in world XZ coordinates.
    pub fn cell_to_world(&self, cell: CellPos) -> Vec2 {
        Vec2::new(
            (cell.x as f32 + 0.5) * self.cell_size,
            (cell.z as f32 + 0.5) * self.cell_size,
        )
    }

    /// Finds a lowest-cost cell path from `start` to `goal`, deterministic on equal-cost ties.
    #[must_use]
    pub fn find_path(&self, start: CellPos, goal: CellPos) -> Option<Vec<CellPos>> {
        if !self.cost(start).walkable() || !self.cost(goal).walkable() {
            return None;
        }
        let floor = self.cheapest_walkable();
        let estimate = |cell| octile(cell, goal, floor);
        shortest_path(start, goal, estimate, |cell| self.steps(cell)).map(|(path, _)| path)
    }

    /// Floods once through cells costing at most `budget`. A blocked start reaches nothing.
    #[must_use]
    pub fn reachable(&self, start: CellPos, budget: u32) -> Reach {
        if !self.cost(start).walkable() {
            return Reach::default();
        }
        Reach::flood(start, budget, |cell| self.steps(cell))
    }

    /// Finds a string-pulled world XZ route between `from` and `to`.
    #[must_use]
    pub fn find_world_path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let [from_cell, to_cell] = [from, to].map(|end| self.world_to_cell(end));
        let start = self.nearest_walkable(from_cell)?;
        let goal = self.nearest_walkable(to_cell)?;
        let cells = self.find_path(start, goal)?;
        let exact = |end: Vec2, cell| {
            (end.is_finite() && self.cost(cell).walkable()).then(|| self.waypoint(end, cell))
        };
        let (first, last) = (exact(from, from_cell), exact(to, to_cell));
        if start == goal {
            let only = last.or(first).map(|end| end.world);
            return Some(vec![only.unwrap_or_else(|| self.cell_to_world(goal))]);
        }
        let centres = cells
            .into_iter()
            .map(|cell| self.waypoint(self.cell_to_world(cell), cell));
        let line: Vec<_> = first.into_iter().chain(centres).chain(last).collect();
        Some(self.pull_string(&line))
    }

    /// Returns `cell` if walkable, or the closest walkable cell within a 3-cell radius.
    #[must_use]
    pub fn nearest_walkable(&self, cell: CellPos) -> Option<CellPos> {
        (0..=3_i32).find_map(|radius| {
            (-radius..=radius)
                .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
                .filter(|(dx, dz)| dx.abs().max(dz.abs()) == radius)
                .map(|(dx, dz)| (dx * dx + dz * dz, cell.offset(dx, dz)))
                .filter(|&(_, probe)| self.cost(probe).walkable())
                .min()
                .map(|(_, probe)| probe)
        })
    }

    fn cheapest_walkable(&self) -> u16 {
        self.costs
            .iter()
            .map(|c| c.0)
            .filter(|&c| c > 0)
            .min()
            .unwrap_or(1)
    }

    fn steps(&self, at: CellPos) -> impl Iterator<Item = (CellPos, u32)> + '_ {
        STEPS.into_iter().filter_map(move |(dx, dz, scale)| {
            let next = at.offset(dx, dz);
            let cost = self.cost(next);
            (cost.walkable() && self.corner_open(at, next))
                .then(|| (next, (u32::from(cost.0) * scale / 10).max(1)))
        })
    }

    fn corner_open(&self, from: CellPos, to: CellPos) -> bool {
        self.cost(CellPos::new(to.x, from.z)).walkable()
            && self.cost(CellPos::new(from.x, to.z)).walkable()
    }

    fn waypoint(&self, world: Vec2, cell: CellPos) -> Waypoint {
        let at = if world == self.cell_to_world(cell) {
            centre(cell)
        } else {
            [world.x, world.y].map(|axis| f64::from(axis) / f64::from(self.cell_size))
        };
        let cost = self.cost(cell).0;
        Waypoint { world, at, cost }
    }

    fn pull_string(&self, line: &[Waypoint]) -> Vec<Vec2> {
        let mut rest = line;
        let mut out = Vec::new();
        while let Some((anchor, ahead)) = rest.split_first() {
            out.push(anchor.world);
            let clear =
                |next: &&Waypoint| self.ray_clear(anchor.at, next.at, anchor.cost.max(next.cost));
            let hidden = ahead.iter().skip(1).take_while(clear).count();
            rest = ahead.get(hidden..).unwrap_or_default();
        }
        out.dedup();
        out
    }

    /// Traces cell centres through nonzero cells, checking both sides of corner crossings.
    #[must_use]
    pub fn visible(&self, from: CellPos, to: CellPos) -> bool {
        self.cost(from).walkable()
            && self.cost(to).walkable()
            && self.ray_clear(centre(from), centre(to), u16::MAX)
    }

    fn ray_clear(&self, from: Point, to: Point, dearest: u16) -> bool {
        let (Some(mut at), Some(end)) = (cell_at(from), cell_at(to)) else {
            return false;
        };
        loop {
            let cost = self.cost(at);
            if !cost.walkable() || cost.0 > dearest {
                return false;
            }
            if at == end {
                return true;
            }
            let (next_x, hit_x) = axis_step(from[0], to[0], at.x, end.x);
            let (next_z, hit_z) = axis_step(from[1], to[1], at.z, end.z);
            at = if (hit_x - hit_z).abs() <= 1e-9 {
                let next = CellPos::new(next_x, next_z);
                if !self.corner_open(at, next) {
                    return false;
                }
                next
            } else if hit_x < hit_z {
                CellPos::new(next_x, at.z)
            } else {
                CellPos::new(at.x, next_z)
            };
        }
    }
}

type Point = [f64; 2];

struct Waypoint {
    world: Vec2,
    at: Point,
    cost: u16,
}

fn centre(cell: CellPos) -> Point {
    [cell.x, cell.z].map(|axis| f64::from(axis) + 0.5)
}

fn cell_at([x, z]: Point) -> Option<CellPos> {
    Some(CellPos::new(floor_cell_axis(x)?, floor_cell_axis(z)?))
}

fn axis_step(from: f64, to: f64, cell: i32, end: i32) -> (i32, f64) {
    let (next, edge) = match cell.cmp(&end) {
        Ordering::Less => (cell + 1, f64::from(cell) + 1.0),
        Ordering::Equal => return (cell, f64::INFINITY),
        Ordering::Greater => (cell - 1, f64::from(cell)),
    };
    (next, (edge - from) / (to - from))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "flooring finite world coordinates to grid indices saturates safely"
)]
fn cell_holding(pos: Vec2, cell_size: f32) -> CellPos {
    CellPos::new(
        (pos.x / cell_size).floor() as i32,
        (pos.y / cell_size).floor() as i32,
    )
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "bounds-checked finite grid coordinate fits in i32"
)]
fn floor_cell_axis(v: f64) -> Option<i32> {
    let f = v.floor();
    if f.is_finite() && f >= f64::from(i32::MIN) && f <= f64::from(i32::MAX) {
        Some(f as i32)
    } else {
        None
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "rounding to f32 is the point; an overflow becomes infinite"
)]
const fn narrow(v: f64) -> f32 {
    v as f32
}

pub(crate) fn octile(a: CellPos, b: CellPos, cheapest: u16) -> u32 {
    let dx = a.x.abs_diff(b.x);
    let dz = a.z.abs_diff(b.z);
    let diag = dx.min(dz);
    let straight = dx.max(dz) - diag;
    let cheapest = u32::from(cheapest);
    let diag_step = (cheapest.saturating_mul(14) / 10).max(1);
    let straight_step = cheapest.max(1);
    diag.saturating_mul(diag_step)
        .saturating_add(straight.saturating_mul(straight_step))
}

fn index_in(origin: CellPos, width: u32, height: u32, cell: CellPos) -> Option<usize> {
    let dx = u32::try_from(i64::from(cell.x) - i64::from(origin.x)).ok()?;
    let dz = u32::try_from(i64::from(cell.z) - i64::from(origin.z)).ok()?;
    if dx >= width || dz >= height {
        return None;
    }
    usize::try_from(u64::from(dz) * u64::from(width) + u64::from(dx)).ok()
}

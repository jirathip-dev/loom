mod reach;

pub use reach::Reach;

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec2;
use serde::{Deserialize, Serialize};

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
}

/// Caller-chosen price of a cardinal step onto a cell, 1.4 times it diagonal; zero is impassable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TileCost(pub u16);

impl TileCost {
    pub const IMPASSABLE: Self = Self(0);

    #[must_use]
    pub const fn walkable(self) -> bool {
        self.0 > 0
    }
}

const CARDINAL: [(i32, i32, u32); 4] = [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10)];
const DIAGONAL: [(i32, i32, u32); 4] = [(1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)];

/// Weighted 2D grid with deterministic 8-way A* pathfinding and string-pulled world routes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavGrid {
    origin: CellPos,
    width: u32,
    height: u32,
    cell_size: f32,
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

    #[must_use]
    pub const fn origin(&self) -> CellPos {
        self.origin
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub const fn cell_size(&self) -> f32 {
        self.cell_size
    }

    pub(crate) fn index(&self, cell: CellPos) -> Option<usize> {
        let dx = u32::try_from(cell.x.checked_sub(self.origin.x)?).ok()?;
        let dz = u32::try_from(cell.z.checked_sub(self.origin.z)?).ok()?;
        if dx >= self.width || dz >= self.height {
            return None;
        }
        usize::try_from(u64::from(dz) * u64::from(self.width) + u64::from(dx)).ok()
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
        let x0 = min.x.min(max.x);
        let x1 = min.x.max(max.x);
        let z0 = min.z.min(max.z);
        let z1 = min.z.max(max.z);
        for z in z0..=z1 {
            for x in x0..=x1 {
                self.set_cost(CellPos::new(x, z), cost);
            }
        }
    }

    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "flooring finite world coordinates to grid indices saturates safely"
    )]
    #[must_use]
    /// Converts a world XZ point to its enclosing grid cell.
    pub fn world_to_cell(&self, pos: Vec2) -> CellPos {
        if !pos.is_finite() {
            return self.origin;
        }
        CellPos::new(
            (pos.x / self.cell_size).floor() as i32,
            (pos.y / self.cell_size).floor() as i32,
        )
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
        if start == goal {
            return Some(vec![start]);
        }
        let mut open = BTreeSet::new();
        let mut g_score = BTreeMap::new();
        let mut came_from = BTreeMap::new();
        let floor = self.cheapest_walkable();
        let h0 = octile(start, goal, floor);
        g_score.insert(start, 0_u32);
        open.insert((h0, h0, start));

        while let Some((_, _, current)) = open.pop_first() {
            if current == goal {
                return Some(reconstruct(&came_from, goal));
            }
            let base_g = g_score.get(&current).copied().unwrap_or(u32::MAX);
            for (next, step) in self.steps(current) {
                let tentative = base_g.saturating_add(step);
                if g_score.get(&next).is_none_or(|&seen| tentative < seen) {
                    came_from.insert(next, current);
                    g_score.insert(next, tentative);
                    let h = octile(next, goal, floor);
                    open.insert((tentative.saturating_add(h), h, next));
                }
            }
        }
        None
    }

    /// Finds a string-pulled world XZ route between `from` and `to`.
    #[must_use]
    pub fn find_world_path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let from_cell = self.world_to_cell(from);
        let to_cell = self.world_to_cell(to);
        let start = self.nearest_walkable(from_cell)?;
        let goal = self.nearest_walkable(to_cell)?;
        let cells = self.find_path(start, goal)?;
        let thinned = self.smooth_cells(&cells);
        let mut points: Vec<Vec2> = thinned.into_iter().map(|c| self.cell_to_world(c)).collect();
        let from_exact = from.is_finite() && self.cost(from_cell).walkable();
        let to_exact = to.is_finite() && self.cost(to_cell).walkable();
        if points.len() == 1 {
            if let Some(only) = points.first_mut() {
                if to_exact {
                    *only = to;
                } else if from_exact {
                    *only = from;
                }
            }
            return Some(points);
        }
        if points.len() == 2 && from_exact && to_exact && self.world_line_clear(from, to) {
            return Some(vec![from, to]);
        }
        self.apply_world_ends(&mut points, from, from_exact, to, to_exact);
        Some(points)
    }

    fn apply_world_ends(
        &self,
        points: &mut Vec<Vec2>,
        from: Vec2,
        from_exact: bool,
        to: Vec2,
        to_exact: bool,
    ) {
        if from_exact && let Some(&second) = points.get(1) {
            if self.world_line_clear(from, second) {
                if let Some(first) = points.first_mut() {
                    *first = from;
                }
            } else if points.first().copied() != Some(from) {
                points.insert(0, from);
            }
        }
        if to_exact && let Some(&before_last) = points.get(points.len().saturating_sub(2)) {
            if self.world_line_clear(before_last, to) {
                if let Some(last) = points.last_mut() {
                    *last = to;
                }
            } else if points.last().copied() != Some(to) {
                points.push(to);
            }
        }
    }

    /// Returns `cell` if walkable, or the closest walkable cell within a 3-cell radius.
    #[must_use]
    pub fn nearest_walkable(&self, cell: CellPos) -> Option<CellPos> {
        if self.cost(cell).walkable() {
            return Some(cell);
        }
        for radius in 1..=3_i32 {
            let mut best: Option<(i32, CellPos)> = None;
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs() != radius && dz.abs() != radius {
                        continue;
                    }
                    let probe = CellPos::new(cell.x.saturating_add(dx), cell.z.saturating_add(dz));
                    if self.cost(probe).walkable() {
                        let d2 = dx * dx + dz * dz;
                        if best.is_none_or(|(bd, bp)| (d2, probe) < (bd, bp)) {
                            best = Some((d2, probe));
                        }
                    }
                }
            }
            if let Some((_, found)) = best {
                return Some(found);
            }
        }
        None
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
        self.neighbours(at).into_iter().map(|(cell, scale)| {
            let cost = u32::from(self.cost(cell).0) * scale / 10;
            (cell, cost.max(1))
        })
    }

    fn neighbours(&self, at: CellPos) -> Vec<(CellPos, u32)> {
        let mut out = Vec::with_capacity(8);
        for (dx, dz, scale) in CARDINAL {
            let next = CellPos::new(at.x.saturating_add(dx), at.z.saturating_add(dz));
            if self.cost(next).walkable() {
                out.push((next, scale));
            }
        }
        for (dx, dz, scale) in DIAGONAL {
            let next = CellPos::new(at.x.saturating_add(dx), at.z.saturating_add(dz));
            let side_a = CellPos::new(at.x.saturating_add(dx), at.z);
            let side_b = CellPos::new(at.x, at.z.saturating_add(dz));
            if self.cost(next).walkable()
                && self.cost(side_a).walkable()
                && self.cost(side_b).walkable()
            {
                out.push((next, scale));
            }
        }
        out
    }

    fn smooth_cells(&self, path: &[CellPos]) -> Vec<CellPos> {
        if path.len() <= 2 {
            return path.to_vec();
        }
        let mut out = Vec::new();
        let mut anchor = 0_usize;
        if let Some(&first) = path.first() {
            out.push(first);
        }
        while anchor + 1 < path.len() {
            let mut farthest = anchor + 1;
            for probe in (anchor + 2)..path.len() {
                let (Some(&a), Some(&b)) = (path.get(anchor), path.get(probe)) else {
                    break;
                };
                if self.line_clear(a, b) {
                    farthest = probe;
                } else {
                    break;
                }
            }
            if let Some(&next) = path.get(farthest) {
                out.push(next);
            }
            anchor = farthest;
        }
        out
    }

    fn line_clear(&self, a: CellPos, b: CellPos) -> bool {
        let dx = (b.x - a.x).abs();
        let dz = (b.z - a.z).abs();
        let sx = if a.x < b.x { 1 } else { -1 };
        let sz = if a.z < b.z { 1 } else { -1 };
        let mut err = dx - dz;
        let mut cur = a;
        let max_cost = self.cost(a).0.max(self.cost(b).0);
        loop {
            let c = self.cost(cur);
            if !c.walkable() || c.0 > max_cost {
                return false;
            }
            if cur == b {
                return true;
            }
            let e2 = err * 2;
            let step_x = e2 > -dz;
            let step_z = e2 < dx;
            if step_x && step_z {
                let side_a = CellPos::new(cur.x + sx, cur.z);
                let side_b = CellPos::new(cur.x, cur.z + sz);
                if !self.cost(side_a).walkable() || !self.cost(side_b).walkable() {
                    return false;
                }
            }
            if step_x {
                err -= dz;
                cur.x += sx;
            }
            if step_z {
                err += dx;
                cur.z += sz;
            }
        }
    }

    /// Traces cell centres through nonzero cells, checking both sides of corner crossings.
    #[must_use]
    pub fn visible(&self, from: CellPos, to: CellPos) -> bool {
        if !self.cost(from).walkable() || !self.cost(to).walkable() {
            return false;
        }
        WorldRay::new(
            f64::from(from.x) + 0.5,
            f64::from(from.z) + 0.5,
            f64::from(to.x) + 0.5,
            f64::from(to.z) + 0.5,
        )
        .is_some_and(|ray| self.clear_ray(ray, u16::MAX))
    }

    fn world_line_clear(&self, a: Vec2, b: Vec2) -> bool {
        if !a.is_finite() || !b.is_finite() {
            return false;
        }
        let cs = f64::from(self.cell_size);
        let ray = WorldRay::new(
            f64::from(a.x) / cs,
            f64::from(a.y) / cs,
            f64::from(b.x) / cs,
            f64::from(b.y) / cs,
        );
        let Some((cx, cz, end)) = ray else {
            return false;
        };
        let max_cost = self
            .cost(CellPos::new(cx, cz))
            .0
            .max(self.cost(CellPos::new(end.end_x, end.end_z)).0);
        self.clear_ray((cx, cz, end), max_cost)
    }

    fn clear_ray(&self, (mut cx, mut cz, ray): (i32, i32, WorldRay), max_cost: u16) -> bool {
        loop {
            let c = self.cost(CellPos::new(cx, cz));
            if !c.walkable() || c.0 > max_cost {
                return false;
            }
            if cx == ray.end_x && cz == ray.end_z {
                return true;
            }
            let (advance_x, advance_z) = ray.next_step(cx, cz);
            if advance_x && advance_z {
                let side_a = CellPos::new(cx + ray.step_x, cz);
                let side_b = CellPos::new(cx, cz + ray.step_z);
                if !self.cost(side_a).walkable() || !self.cost(side_b).walkable() {
                    return false;
                }
            }
            if advance_x {
                cx += ray.step_x;
            }
            if advance_z {
                cz += ray.step_z;
            }
        }
    }
}

struct WorldRay {
    ax: f64,
    az: f64,
    dx: f64,
    dz: f64,
    end_x: i32,
    end_z: i32,
    step_x: i32,
    step_z: i32,
}

impl WorldRay {
    fn new(ax: f64, az: f64, bx: f64, bz: f64) -> Option<(i32, i32, Self)> {
        let start_x = floor_cell_axis(ax)?;
        let start_z = floor_cell_axis(az)?;
        let end_x = floor_cell_axis(bx)?;
        let end_z = floor_cell_axis(bz)?;
        Some((
            start_x,
            start_z,
            Self {
                ax,
                az,
                dx: bx - ax,
                dz: bz - az,
                end_x,
                end_z,
                step_x: step_dir(start_x, end_x),
                step_z: step_dir(start_z, end_z),
            },
        ))
    }

    fn next_step(&self, cx: i32, cz: i32) -> (bool, bool) {
        let can_x = cx != self.end_x;
        let can_z = cz != self.end_z;
        if !can_x || !can_z {
            return (can_x, can_z);
        }
        let tx = axis_hit_t(self.ax, self.dx, cx, self.step_x);
        let tz = axis_hit_t(self.az, self.dz, cz, self.step_z);
        if (tx - tz).abs() <= 1e-9 {
            (true, true)
        } else if tx < tz {
            (true, false)
        } else {
            (false, true)
        }
    }
}

const fn step_dir(start: i32, end: i32) -> i32 {
    if end > start {
        1
    } else if end < start {
        -1
    } else {
        0
    }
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

fn axis_hit_t(origin: f64, delta: f64, cell: i32, step: i32) -> f64 {
    let boundary = if step > 0 {
        f64::from(cell) + 1.0
    } else {
        f64::from(cell)
    };
    (boundary - origin) / delta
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

fn reconstruct(came_from: &BTreeMap<CellPos, CellPos>, mut current: CellPos) -> Vec<CellPos> {
    let mut path = vec![current];
    while let Some(&prev) = came_from.get(&current) {
        current = prev;
        path.push(current);
    }
    path.reverse();
    path
}

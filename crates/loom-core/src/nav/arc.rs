#[cfg(kani)]
mod proofs;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::{CellPos, cell_holding, floor_cell_axis, narrow};

const MAX_SEGMENTS: u32 = 65_536;
const FINE_SAMPLES: f64 = 4096.0;
const REFINEMENTS: u32 = 40;

/// A ballistic flight with y up: a start, a launch velocity, and a downward pull; a negative one is 0.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    pub from: Vec3,
    pub velocity: Vec3,
    pub gravity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Struck {
    Ground,
    Blocker,
}

/// The first thing an [`Arc`] meets; `cell` is the blocker's, or the one that holds `at` on ground.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArcHit {
    pub at: Vec3,
    pub time: f32,
    pub cell: CellPos,
    pub struck: Struck,
}

impl Arc {
    /// The arc that is at `to` after `time` seconds; `None` for untimed input or a non-finite launch.
    #[must_use]
    pub fn landing(from: Vec3, to: Vec3, time: f32, gravity: f32) -> Option<Self> {
        if time <= 0.0 {
            return None;
        }
        let gravity = pull(gravity);
        let velocity = (to - from) / time + Vec3::Y * (gravity * time * 0.5);
        Self {
            from,
            velocity,
            gravity,
        }
        .clean()
    }

    /// Where the arc is after `time` seconds.
    #[must_use]
    pub fn at(&self, time: f32) -> Vec3 {
        rounded(self.exact(f64::from(time)))
    }

    /// First hit within `time` seconds and 65,536 cells and samples, or `None` for a clear flight or bad input.
    pub fn first_hit(
        &self,
        time: f32,
        cell_size: f32,
        ground: impl Fn(Vec2) -> f32,
        blocker: impl Fn(CellPos) -> Option<f32>,
    ) -> Option<ArcHit> {
        let arc = self.clean()?;
        if !time.is_finite() || time < 0.0 || !cell_size.is_finite() || cell_size <= 0.0 {
            return None;
        }
        Flight {
            arc,
            end: f64::from(time),
            size: f64::from(cell_size),
            ground,
            blocker,
        }
        .first_hit()
    }

    fn clean(self) -> Option<Self> {
        (self.from.is_finite() && self.velocity.is_finite() && self.gravity.is_finite())
            .then_some(self)
    }

    fn exact(&self, t: f64) -> (f64, f64, f64) {
        let along = |from: f32, velocity: f32| f64::from(from) + f64::from(velocity) * t;
        (
            along(self.from.x, self.velocity.x),
            along(self.from.y, self.velocity.y) - f64::from(pull(self.gravity)) * 0.5 * t * t,
            along(self.from.z, self.velocity.z),
        )
    }
}

struct Flight<G, B> {
    arc: Arc,
    end: f64,
    size: f64,
    ground: G,
    blocker: B,
}

impl<G: Fn(Vec2) -> f32, B: Fn(CellPos) -> Option<f32>> Flight<G, B> {
    fn first_hit(&self) -> Option<ArcHit> {
        let [from_x, from_z, vx, vz] = [
            self.arc.from.x,
            self.arc.from.z,
            self.arc.velocity.x,
            self.arc.velocity.z,
        ]
        .map(f64::from);
        let mut cell = CellPos::new(
            floor_cell_axis(from_x / self.size)?,
            floor_cell_axis(from_z / self.size)?,
        );
        if let Some(struck) = self.struck(0.0, cell) {
            return self.hit(0.0, cell, struck);
        }
        let mut t = 0.0_f64;
        for _ in 0..MAX_SEGMENTS {
            let cross_x = self.crossing(from_x, vx, cell.x);
            let cross_z = self.crossing(from_z, vz, cell.z);
            let crossing = cross_x.min(cross_z).max(t);
            let next = crossing.min(t + self.until_next_sample(t)).min(self.end);
            if let Some(struck) = self.struck(next, cell) {
                return self.refine(t, next, cell, struck);
            }
            t = next;
            if t >= self.end {
                return None;
            }
            if crossing > t {
                continue;
            }
            let corner = (cross_x - cross_z).abs() <= 1e-9;
            let step = |moves: bool, v: f64| match (moves, v > 0.0) {
                (false, _) => 0,
                (true, true) => 1,
                (true, false) => -1,
            };
            let step_x = step(corner || cross_x < cross_z, vx);
            let step_z = step(corner || cross_z < cross_x, vz);
            let side_x = CellPos::new(cell.x.checked_add(step_x)?, cell.z);
            let side_z = CellPos::new(cell.x, cell.z.checked_add(step_z)?);
            cell = CellPos::new(side_x.x, side_z.z);
            for entered in [side_x, side_z, cell] {
                if let Some(struck) = self.struck(t, entered) {
                    return self.hit(t, entered, struck);
                }
            }
        }
        None
    }

    fn until_next_sample(&self, t: f64) -> f64 {
        let [vx, vy, vz, gravity] = [
            self.arc.velocity.x,
            self.arc.velocity.y,
            self.arc.velocity.z,
            pull(self.arc.gravity),
        ]
        .map(f64::from);
        let falling = vy - gravity * t;
        let speed2 = vx * vx + falling * falling + vz * vz;
        let half_cell = self.size / (speed2.sqrt() + (speed2 + gravity * self.size).sqrt());
        half_cell.max(t / FINE_SAMPLES)
    }

    fn crossing(&self, from: f64, velocity: f64, cell: i32) -> f64 {
        if velocity == 0.0 {
            return f64::INFINITY;
        }
        let edge = f64::from(cell) + if velocity > 0.0 { 1.0 } else { 0.0 };
        (edge * self.size - from) / velocity
    }

    fn struck(&self, t: f64, cell: CellPos) -> Option<Struck> {
        let (x, y, z) = self.arc.exact(t);
        if (self.blocker)(cell).is_some_and(|top| y < f64::from(top)) {
            Some(Struck::Blocker)
        } else if y < f64::from((self.ground)(Vec2::new(narrow(x), narrow(z)))) {
            Some(Struck::Ground)
        } else {
            None
        }
    }

    fn refine(&self, clear: f64, hit: f64, cell: CellPos, struck: Struck) -> Option<ArcHit> {
        let (mut clear, mut hit, mut struck) = (clear, hit, struck);
        for _ in 0..REFINEMENTS {
            let middle = f64::midpoint(clear, hit);
            if let Some(earlier) = self.struck(middle, cell) {
                (hit, struck) = (middle, earlier);
            } else {
                clear = middle;
            }
        }
        self.hit(hit, cell, struck)
    }

    fn hit(&self, t: f64, cell: CellPos, struck: Struck) -> Option<ArcHit> {
        let at = rounded(self.arc.exact(t));
        let cell = match struck {
            Struck::Ground => cell_holding(Vec2::new(at.x, at.z), narrow(self.size)),
            Struck::Blocker => cell,
        };
        let struck = self.struck(t, cell).unwrap_or(struck);
        at.is_finite().then_some(ArcHit {
            at,
            time: narrow(t),
            cell,
            struck,
        })
    }
}

const fn pull(gravity: f32) -> f32 {
    gravity.clamp(0.0, f32::INFINITY)
}

const fn rounded((x, y, z): (f64, f64, f64)) -> Vec3 {
    Vec3::new(narrow(x), narrow(y), narrow(z))
}

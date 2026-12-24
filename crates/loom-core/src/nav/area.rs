#[cfg(kani)]
mod proofs;

use std::f32::consts::TAU;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::{CellPos, NavGrid, floor_cell_axis};

/// A flat shape over cell centres, with lengths in cells; one with a non-finite part is empty.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum AreaShape {
    Circle {
        centre: CellPos,
        radius: f32,
    },
    Ring {
        centre: CellPos,
        inner: f32,
        outer: f32,
    },
    Cone {
        apex: CellPos,
        toward: Vec2,
        angle: f32,
        range: f32,
    },
    Line {
        from: CellPos,
        to: CellPos,
        width: f32,
    },
}

const EDGE: f64 = 1e-6;

impl AreaShape {
    /// Whether the centre of `cell` lies in the shape, its edge included.
    #[must_use]
    pub fn contains(&self, cell: CellPos) -> bool {
        self.prepare().is_some_and(|shape| shape.contains(cell))
    }

    fn prepare(&self) -> Option<Prepared> {
        let size = |v: f32| (v.is_finite() && v >= 0.0).then_some(f64::from(v));
        let squared = |v: f32| size(v).map(|v| v * v);
        Some(match *self {
            Self::Circle { centre, radius } => Prepared::disc(centre, squared(radius)?),
            Self::Ring {
                centre,
                inner,
                outer,
            } => Prepared::Ring {
                centre: point(centre),
                inner2: squared(inner)?,
                outer2: squared(outer)?,
            },
            Self::Cone {
                apex,
                toward,
                angle,
                range,
            } => {
                size(angle)?;
                let (x, z) = (f64::from(toward.x), f64::from(toward.y));
                let length = (x * x + z * z).sqrt();
                if !length.is_finite() || length <= 0.0 {
                    return None;
                }
                let half = Vec2::from_angle(angle.min(TAU) * 0.5);
                Prepared::Cone {
                    apex: point(apex),
                    toward: Point(x / length, z / length),
                    half: Point(f64::from(half.x), f64::from(half.y)),
                    range: size(range)?,
                }
            }
            Self::Line { from, to, width } => Prepared::Line {
                from: point(from),
                to: point(to),
                half: size(width)?.max(1.0) * 0.5,
            },
        })
    }
}

enum Prepared {
    Ring {
        centre: Point,
        inner2: f64,
        outer2: f64,
    },
    Cone {
        apex: Point,
        toward: Point,
        half: Point,
        range: f64,
    },
    Line {
        from: Point,
        to: Point,
        half: f64,
    },
}

impl Prepared {
    fn disc(centre: CellPos, squared_radius: f64) -> Self {
        Self::Ring {
            centre: point(centre),
            inner2: 0.0,
            outer2: squared_radius,
        }
    }

    fn contains(&self, cell: CellPos) -> bool {
        let at = point(cell);
        match *self {
            Self::Ring {
                centre,
                inner2,
                outer2,
            } => (inner2..=outer2).contains(&at.minus(centre).square()),
            Self::Cone {
                apex,
                toward,
                half: Point(cos, sin),
                range,
            } => {
                let away = at.minus(apex);
                let edge = EDGE * away.square().sqrt();
                let (ahead, aside) = (away.dot(toward), away.cross(toward).abs());
                away.square() <= range * range
                    && ahead >= cos * away.square().sqrt() - edge
                    && ahead * sin - aside * cos >= -edge
            }
            Self::Line { from, to, half } => {
                let (along, away) = (to.minus(from), at.minus(from));
                let length2 = along.square();
                if length2 == 0.0 {
                    return away.square() <= half * half;
                }
                let run = away.dot(along);
                let off = away.cross(along);
                run >= 0.0 && run <= length2 && off * off <= half * half * length2
            }
        }
    }

    fn bounds(&self) -> (CellPos, CellPos) {
        let (a, b, reach) = match *self {
            Self::Ring { centre, outer2, .. } => (centre, centre, outer2.sqrt()),
            Self::Cone { apex, range, .. } => (apex, apex, range),
            Self::Line { from, to, half } => (from, to, half),
        };
        let low = CellPos::new(axis(a.0.min(b.0) - reach), axis(a.1.min(b.1) - reach));
        let high = CellPos::new(axis(a.0.max(b.0) + reach), axis(a.1.max(b.1) + reach));
        (low, high)
    }
}

#[derive(Clone, Copy)]
struct Point(f64, f64);

impl Point {
    fn minus(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1)
    }

    fn dot(self, other: Self) -> f64 {
        self.0 * other.0 + self.1 * other.1
    }

    fn cross(self, other: Self) -> f64 {
        self.0 * other.1 - self.1 * other.0
    }

    fn square(self) -> f64 {
        self.dot(self)
    }
}

fn point(cell: CellPos) -> Point {
    Point(f64::from(cell.x), f64::from(cell.z))
}

fn axis(v: f64) -> i32 {
    floor_cell_axis(v.clamp(f64::from(i32::MIN), f64::from(i32::MAX))).unwrap_or(0)
}

impl NavGrid {
    /// Cells of this grid in `shape`, walls included, in cell order; `seen_from` keeps the visible ones.
    #[must_use]
    pub fn area(&self, shape: &AreaShape, seen_from: Option<CellPos>) -> Vec<CellPos> {
        shape
            .prepare()
            .into_iter()
            .flat_map(|shape| self.covered(&shape))
            .filter(|&cell| seen_from.is_none_or(|eye| self.visible(eye, cell)))
            .collect()
    }

    pub(super) fn disc(&self, centre: CellPos, squared_radius: f64) -> Vec<CellPos> {
        self.covered(&Prepared::disc(centre, squared_radius))
    }

    fn covered(&self, shape: &Prepared) -> Vec<CellPos> {
        let (Some(right), Some(top)) = (self.width.checked_sub(1), self.height.checked_sub(1))
        else {
            return Vec::new();
        };
        let (low, high) = shape.bounds();
        let xs =
            low.x.max(self.origin.x)..=high.x.min(self.origin.x.saturating_add_unsigned(right));
        let zs = low.z.max(self.origin.z)..=high.z.min(self.origin.z.saturating_add_unsigned(top));
        xs.flat_map(|x| zs.clone().map(move |z| CellPos::new(x, z)))
            .filter(|&cell| shape.contains(cell))
            .collect()
    }
}

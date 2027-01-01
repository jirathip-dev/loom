use super::Soft;
use super::form::{self, Bead, Cell, corners};
use crate::world::index;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// A place in a soft piece that goes where the piece goes, such as a corner of the mesh it is drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bound {
    pub(crate) nodes: [u32; 8],
    pub(crate) shares: [f32; 8],
}

/// What of a soft piece is pushed: a place in it, and from there to its outside, which does not turn as a round thing rolls.
#[derive(Clone, Copy, Debug, Default)]
pub struct Grip {
    pub on: Bound,
    pub roll: Vec3,
}

impl From<Bound> for Grip {
    fn from(on: Bound) -> Self {
        let roll = Vec3::ZERO;
        Self { on, roll }
    }
}

impl Bound {
    pub(crate) fn blend(&self, all: &[Vec3]) -> Vec3 {
        let each = self.nodes.iter().zip(self.shares);
        each.map(|(node, share)| pick(all, *node) * share).sum()
    }
}

pub fn pick(all: &[Vec3], node: u32) -> Vec3 {
    all.get(index(node)).copied().unwrap_or(Vec3::ZERO)
}

impl Soft {
    pub(super) fn bead_at(&self, place: form::Place) -> Bead {
        let rest = place.core + place.out * place.radius;
        Bead {
            on: self.bound(rest),
            core: self.bound(place.core),
            rest,
            radius: place.radius,
        }
    }

    pub(super) fn bead_in(&self, cell: &Cell, place: form::Place) -> Bead {
        let rest = place.core + place.out * place.radius;
        Bead {
            on: self.bound_in(cell, rest),
            core: self.bound_in(cell, place.core),
            rest,
            radius: place.radius,
        }
    }

    pub(super) fn bound_in(&self, cell: &Cell, at: Vec3) -> Bound {
        let from = cell.nodes.first();
        let from = from.map_or(Vec3::ZERO, |node| pick(&self.rest, *node));
        shared(cell, (at - from) / self.grain)
    }

    /// Finds the place `at` of its own space, at rest, in it. Do it once for each corner of a mesh; one a little outside is bound to what is nearest.
    #[must_use]
    pub fn bind(&self, at: Vec3) -> Bound {
        self.bound(at - self.origin)
    }

    pub(super) fn bound(&self, at: Vec3) -> Bound {
        if let Some(row) = &self.row {
            let turns = vec![Quat::IDENTITY; row.turns.len()];
            return row.bound(at, (&self.rest, &turns));
        }
        if let Some(web) = &self.web {
            return web.bound(at, &self.rest);
        }
        let near = |cell: &&Cell| {
            let from = cell
                .nodes
                .first()
                .map_or(Vec3::ZERO, |n| pick(&self.rest, *n));
            let within = at.clamp(from, from + self.grain);
            within.distance_squared(at)
        };
        let nearest = self
            .cells
            .iter()
            .min_by(|one, other| near(one).total_cmp(&near(other)));
        nearest.map_or_else(Bound::default, |cell| self.bound_in(cell, at))
    }

    /// Where a bound place is now.
    #[must_use]
    pub fn at(&self, bound: &Bound) -> Vec3 {
        bound.blend(&self.at)
    }

    pub(crate) fn under(&self, at: Vec3) -> Bound {
        if let Some(row) = &self.row {
            return row.bound(at, (&self.at, &row.turns));
        }
        if let Some(web) = &self.web {
            return web.bound(at, &self.at);
        }
        let within = |cell: &Cell| {
            let own = cell.nodes.map(|node| pick(&self.at, node));
            let middle = own.iter().sum::<Vec3>() * 0.125;
            let mut form = [Vec3::ZERO; 3];
            for (at, corner) in own.iter().zip(corners()) {
                let way = corner - 0.5;
                for (axis, way) in form.iter_mut().zip(way.to_array()) {
                    *axis += *at * (way * 0.5);
                }
            }
            let form = Mat3::from_cols(form[0], form[1], form[2]);
            let off = form.inverse() * (at - middle);
            let flat = !off.is_finite();
            0.5 + if flat { Vec3::ZERO } else { off }
        };
        let out = |cell: &Cell| {
            let at = within(cell);
            at.distance_squared(at.clamp(Vec3::ZERO, Vec3::ONE))
        };
        let nearest = self
            .cells
            .iter()
            .min_by(|one, other| out(one).total_cmp(&out(other)));
        nearest.map_or_else(Bound::default, |cell| {
            shared(cell, within(cell).clamp(Vec3::ZERO, Vec3::ONE))
        })
    }
}

fn shared(cell: &Cell, at: Vec3) -> Bound {
    let mut shares = [0.0; 8];
    for (share, corner) in shares.iter_mut().zip(corners()) {
        let each = Vec3::ONE - corner + (corner * 2.0 - 1.0) * at;
        *share = each.x * each.y * each.z;
    }
    Bound {
        nodes: cell.nodes,
        shares,
    }
}

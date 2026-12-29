use super::Cell;
use crate::inertia::rounded;
use crate::world::index;
use glam::Vec3;

/// How far each corner of a soft piece goes for a push on each other, looked at one part of a step ahead.
#[derive(Clone, Debug, Default)]
pub struct Give {
    made: Option<([u32; 3], usize)>,
    rows: Vec<Vec<f32>>,
}

/// What a `Give` is made from: the length of a part of a step, how much a cell resists, and what holds a corner to its pose.
#[derive(Clone, Copy, Debug)]
pub struct Made {
    pub h: f32,
    pub most: f32,
    pub held: f32,
}

fn inverse(mut rows: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    for at in 0..rows.len() {
        let mut lead = rows.get_mut(at).map_or_else(Vec::new, std::mem::take);
        let Some(pivot) = lead.get_mut(at).map(|own| std::mem::replace(own, 1.0)) else {
            continue;
        };
        for own in &mut lead {
            *own /= pivot;
        }
        for row in &mut rows {
            let Some(by) = row.get_mut(at).map(std::mem::take) else {
                continue;
            };
            for (own, lead) in row.iter_mut().zip(&lead) {
                *own -= by * lead;
            }
        }
        if let Some(own) = rows.get_mut(at) {
            *own = lead;
        }
    }
    rows
}

impl Give {
    /// Makes it anew if it was made for something else.
    pub fn fit(&mut self, masses: &[f32], cells: &[Cell], made: Made) {
        let key = [made.h, made.most, made.held].map(f32::to_bits);
        let key = (key, masses.len());
        if self.made == Some(key) {
            return;
        }
        let mut rows = vec![vec![0.0_f64; masses.len()]; masses.len()];
        let mut add = |at: u32, other: u32, by: f32| {
            let row = rows.get_mut(index(at));
            if let Some(own) = row.and_then(|row| row.get_mut(index(other))) {
                *own += f64::from(by);
            }
        };
        for (at, mass) in (0_u32..).zip(masses) {
            add(at, at, *mass);
        }
        let ahead = made.h * made.h;
        for cell in cells {
            let stiff = cell.full * made.most * ahead;
            for at in cell.nodes {
                add(at, at, stiff + cell.full * made.held * ahead);
                for other in cell.nodes {
                    add(at, other, -stiff * 0.125);
                }
            }
        }
        let rows = inverse(rows).into_iter();
        self.rows = rows
            .map(|row| row.into_iter().map(rounded).collect())
            .collect();
        self.made = Some(key);
    }

    pub fn row(&self, at: u32) -> &[f32] {
        self.rows.get(index(at)).map_or(&[], Vec::as_slice)
    }

    /// What pushes on every corner do to every corner.
    pub fn spread(&self, pushes: impl Iterator<Item = Vec3>) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; self.rows.len()];
        for (row, push) in self.rows.iter().zip(pushes) {
            for (own, share) in out.iter_mut().zip(row) {
                *own += push * *share;
            }
        }
        out
    }
}

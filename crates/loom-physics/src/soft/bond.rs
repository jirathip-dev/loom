use super::row::Row;
use super::stretch::Firm;
use super::{Bound, Soft, pick};
use crate::turn::Turn;
use crate::world::index;
use glam::{Quat, Vec3};
use std::collections::BTreeMap;

const CELL: f32 = 0.25;

/// Something that a soft piece holds still in itself: how far some of its places, each counted by its share, are from where they belong, all ways or only along one.
#[derive(Clone, Copy, Debug)]
pub struct Bond {
    pub nodes: [u32; 8],
    pub shares: [f32; 8],
    pub way: Option<Vec3>,
    /// What resists that, in newtons a metre; without end for what cannot give at all.
    pub firm: f32,
    /// How far it is by now from what it was, in metres.
    pub gap: Vec3,
}

impl Bond {
    fn sum(&self, at: &[Vec3]) -> Vec3 {
        let each = self.nodes.iter().zip(self.shares);
        each.map(|(node, share)| pick(at, *node) * share).sum()
    }

    fn strain(&mut self, now: &[Vec3], form: &[Vec3]) {
        let [now, was] = [now, form].map(|at| self.sum(at));
        self.gap = now - now.normalize_or_zero() * was.length();
    }

    fn between(ends: [u32; 2], at: &[Vec3], firm: f32) -> Option<Self> {
        let [one, other] = ends;
        let way = (pick(at, one) - pick(at, other)).try_normalize()?;
        Some(Self {
            nodes: [one, other, 0, 0, 0, 0, 0, 0],
            shares: [1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            way: Some(way),
            firm,
            gap: Vec3::ZERO,
        })
    }

    pub fn each(&self) -> impl Iterator<Item = (usize, f32)> {
        let each = self.nodes.map(index).into_iter().zip(self.shares);
        each.filter(|own| own.1 != 0.0)
    }
}

impl Row {
    fn bonds(&self, at: &[Vec3], firmness: f32) -> Vec<Bond> {
        let mut bonds = Vec::new();
        let middles: Vec<Vec3> = Self::middles(at).collect();
        for place in (0..).step_by(super::POINTS).take(middles.len()) {
            let pairs = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];
            let pairs = pairs.map(|pair| pair.map(|own| place + own));
            let ties = pairs.into_iter();
            bonds.extend(ties.filter_map(|pair| Bond::between(pair, at, f32::INFINITY)));
        }
        let turns = self.turned(at);
        for (one, link) in self.links.iter().enumerate() {
            let place = |own: usize| {
                let turn = turns.get(own).copied().unwrap_or(Quat::IDENTITY);
                Some((*middles.get(own)?, turn))
            };
            let (Some(first), Some(next)) = (place(one), place(one + 1)) else {
                continue;
            };
            let [near, far] = [(first, link.arms[0]), (next, link.arms[1])];
            let [near, far] = [near, far].map(|((at, turn), arm)| at + turn.turns(arm));
            let (joined, lies) = (near.midpoint(far), first.1 * link.lies);
            let mut bond = |off: Vec3, way: Option<Vec3>, firm: f32| {
                let at = joined + off;
                let arms = [first, next].map(|(middle, turn)| turn.inverse().turns(at - middle));
                let on = self.shared((one, one + 1), 0.5, arms);
                let mut shares = on.shares.map(|share| share * 2.0);
                for share in shares.iter_mut().skip(super::POINTS) {
                    *share = -*share;
                }
                let nodes = on.nodes;
                bonds.push(Bond {
                    nodes,
                    shares,
                    way,
                    firm,
                    gap: Vec3::ZERO,
                });
            };
            bond(Vec3::ZERO, None, f32::INFINITY);
            let far = self.size;
            let by = link.bends * (firmness / (far * far));
            bond(lies.turns(Vec3::Y) * far, Some(lies.turns(Vec3::Z)), by.x);
            bond(lies.turns(Vec3::Z) * far, Some(lies.turns(Vec3::X)), by.y);
            bond(lies.turns(Vec3::X) * far, Some(lies.turns(Vec3::Y)), by.z);
        }
        bonds
    }
}

impl Soft {
    pub(crate) fn bonds(&self) -> Vec<Bond> {
        let at = &self.at;
        if let Some(row) = self.row() {
            return row.bonds(at, self.firmness);
        }
        let Some(web) = self.web() else {
            return self.cell_bonds();
        };
        let ties = web.ties.iter();
        let ties = ties.filter_map(|tie| Bond::between(tie.ends, at, tie.firm * self.firmness));
        let folds = web.folds.iter().flat_map(|fold| {
            fold.shares.map(|shares| {
                let mut bond = Bond {
                    nodes: [0; 8],
                    shares: [0.0; 8],
                    way: None,
                    firm: fold.firm,
                    gap: Vec3::ZERO,
                };
                let each = bond.nodes.iter_mut().zip(&mut bond.shares);
                for (to, (node, share)) in each.zip(fold.nodes.iter().zip(shares)) {
                    (*to.0, *to.1) = (*node, share);
                }
                bond
            })
        });
        ties.chain(folds).collect()
    }

    pub(crate) fn drawn_bonds(&self, form: &[Vec3]) -> Vec<Bond> {
        let mut bonds = self.bonds();
        if self.web.is_some() {
            for bond in &mut bonds {
                bond.strain(&self.at, form);
            }
        }
        bonds
    }

    fn cell_bonds(&self) -> Vec<Bond> {
        let firm = Firm::new(self.firmness, self.grain).most() * CELL;
        let mut each: BTreeMap<[u32; 2], f32> = BTreeMap::new();
        for cell in &self.cells {
            let nodes = cell.nodes.iter().enumerate();
            for (one, first) in nodes {
                for (other, next) in cell.nodes.iter().enumerate().skip(one + 1) {
                    let apart = (one ^ other).count_ones();
                    if apart != 2 {
                        let ends = [*first.min(next), *first.max(next)];
                        *each.entry(ends).or_default() += firm * cell.full;
                    }
                }
            }
        }
        let each = each.into_iter();
        each.filter_map(|(ends, firm)| Bond::between(ends, &self.at, firm))
            .collect()
    }

    pub(crate) fn marks(&self) -> Vec<(Bound, f32)> {
        if let Some(web) = self.web() {
            let nodes = (0..).zip(&web.held).map(|(node, _)| {
                let mut on = Bound::default();
                (on.nodes[0], on.shares[0]) = (node, 1.0);
                (on, self.thin * 0.5)
            });
            return nodes.collect();
        }
        let Some(row) = self.row() else {
            return self.beads.iter().map(|bead| (bead.on, 0.0)).collect();
        };
        let each = row.rims.iter().flat_map(|[middle, wide, _]| {
            let mut across = *wide;
            for (share, middle) in across.shares.iter_mut().zip(middle.shares) {
                *share = 2.0 * middle - *share;
            }
            [*wide, across]
        });
        each.map(|on| (on, 0.0)).collect()
    }

    pub(crate) const fn is_thin(&self) -> bool {
        self.row.is_some() || self.web.is_some()
    }

    pub(crate) fn stiffen(&mut self, speeds: &mut [Vec3]) {
        let Some(row) = &mut self.row else {
            return;
        };
        row.face(&self.at);
        let each = self.at.chunks_mut(super::POINTS);
        let each = each.zip(speeds.chunks_mut(super::POINTS)).zip(&row.turns);
        for ((at, speeds), turn) in each {
            let middle = at.iter().sum::<Vec3>() * 0.25;
            for (at, own) in at.iter_mut().zip(row.points(middle, *turn)) {
                *at = own;
            }
            let goes = speeds.iter().sum::<Vec3>() * 0.25;
            let arms = at.iter().map(|at| *at - middle);
            let spins = arms
                .clone()
                .zip(&*speeds)
                .map(|(arm, speed)| arm.cross(*speed));
            let spin = spins.sum::<Vec3>() * (1.5 * 0.25 / (3.0 * row.size * row.size));
            for (speed, arm) in speeds.iter_mut().zip(arms) {
                *speed = goes + spin.cross(arm);
            }
        }
    }
}

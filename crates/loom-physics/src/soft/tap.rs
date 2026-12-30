use super::{Bound, POINTS, Soft};
use crate::shape::at_most;
use crate::solve::FASTEST;
use crate::world::{index, number};
use glam::Vec3;

impl Soft {
    pub(crate) fn is_fast(&self, node: usize) -> bool {
        let pinned = self.web().is_some_and(|web| web.holds(number(node)));
        pinned || (self.row().is_some() && self.holds(node / POINTS))
    }

    fn loose(&self, on: &Bound) -> impl Iterator<Item = (usize, f32, f32)> {
        let each = on.nodes.map(index).into_iter().zip(on.shares);
        each.filter_map(|(node, share)| {
            let mass = self.masses().get(node).filter(|_| !self.is_fast(node))?;
            Some((node, share, *mass))
        })
    }

    pub(crate) fn sets_off(&self, on: &Bound) -> f32 {
        let each = self.loose(on);
        each.map(|(_, share, mass)| share * share / mass).sum()
    }

    pub(crate) fn tap(&mut self, on: &Bound, push: Vec3) {
        let each: Vec<_> = self.loose(on).collect();
        for (node, share, mass) in each {
            if let Some(speed) = self.speeds.get_mut(node) {
                *speed = at_most(*speed + push * (share / mass), FASTEST);
            }
        }
    }
}

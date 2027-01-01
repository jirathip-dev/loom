use super::met::{Met, SPOTS};
use super::tile::{Near, Sheet, Tile, mixed};
use super::view::{Ball, View};
use super::web::{nearest, shares};
use crate::meet::{STEPS, Spot};
use crate::world::index;
use glam::Vec3;
use std::collections::BTreeSet;

const LAYER: f32 = 0.005;
const APART: f32 = 1.5;
const EDGE: f32 = -0.05;

struct Layer<'a, 'b> {
    sheet: &'b Sheet<'a>,
    from: &'b Sheet<'a>,
    radius: f32,
    own: bool,
}

impl Layer<'_, '_> {
    fn close(&self, node: u32, tile: &Tile) -> bool {
        if !self.own {
            return false;
        }
        let pick = |node: u32| self.sheet.rest.get(index(node)).copied();
        let at = pick(node).unwrap_or_default();
        let near = |tile: &Tile| {
            let corners = tile.nodes.map(|node| pick(node).unwrap_or_default());
            let there = mixed(corners, nearest(corners, at));
            there.distance(at) < self.radius * APART
        };
        if !near(tile) {
            return false;
        }
        let mut seen: BTreeSet<u32> = self.sheet.round(node).iter().copied().collect();
        let mut row: Vec<u32> = seen.iter().copied().collect();
        while let Some(own) = row.pop() {
            let Some(own) = self.sheet.tiles.get(index(own)) else {
                continue;
            };
            if own.bead == tile.bead {
                return true;
            }
            if near(own) {
                let beside = own.nodes.iter().flat_map(|node| self.sheet.round(*node));
                row.extend(beside.filter(|next| seen.insert(**next)));
            }
        }
        false
    }

    fn snagged(&self, (node, ball): (u32, &Ball), (bead, view): (u32, &View)) -> bool {
        let first = self.sheet.web.first_face();
        let tile = bead.checked_sub(first).map(index);
        let Some(tile) = tile.and_then(|at| self.sheet.tiles.get(at)) else {
            return false;
        };
        let off = |at: Vec3| (at - tile.corners[0]).dot(tile.way);
        let own = off(ball.at);
        let each = self.sheet.beside(node).iter();
        let each = each.filter(|next| !tile.nodes.contains(next));
        let mut each = each.filter_map(|next| view.balls.get(index(*next)));
        each.any(|next| {
            let there = off(next.at);
            let through = ball.at.lerp(next.at, own / (own - there));
            let all = shares(tile.corners, through);
            own * there < 0.0 && all.iter().all(|share| *share > 0.0)
        })
    }

    fn on(&self, (node, ball): (u32, &Ball)) -> [Option<(u32, Near)>; 2] {
        let by = ball.goes[0].by;
        let far = by.abs() * STEPS + self.radius + LAYER;
        let mut best = [None, None];
        for tile in self.sheet.tiles_near([ball.at - far, ball.at + far]) {
            if self.own && tile.nodes.contains(&node) {
                continue;
            }
            if self.from.was_one(&[node], self.sheet, &tile.nodes) {
                continue;
            }
            let way = tile.way;
            let above = (ball.at - tile.corners[0]).dot(way) >= 0.0;
            let out = if above { -way } else { way };
            let near = tile.under((ball.at, by, 0.0), out);
            let near = near.filter(|near| {
                let margin = self.radius + LAYER + (-near.by.dot(out)).max(0.0) * STEPS;
                near.gap <= margin && near.shares.iter().all(|share| *share >= EDGE)
            });
            let Some(near) = near.filter(|_| !self.close(node, tile)) else {
                continue;
            };
            let [over, under] = &mut best;
            let own: &mut Option<(u32, Near)> = if above { over } else { under };
            if own.as_ref().is_none_or(|(_, known)| near.gap < known.gap) {
                *own = Some((tile.bead, near));
            }
        }
        best
    }
}

fn laid<'a>(
    places: (&View<'a>, &Sheet<'a>),
    sheet: &Sheet<'a>,
    (own, turned): (bool, bool),
) -> Vec<Met> {
    let (view, own_sheet) = places;
    let layer = Layer {
        sheet,
        from: own_sheet,
        radius: own_sheet.web.radius + sheet.web.radius,
        own,
    };
    let count = own_sheet.web.held.len();
    let nodes = (0_u32..).zip(view.balls.iter().take(count));
    let mut met = Vec::new();
    for (node, ball) in nodes {
        for (tile, near) in layer.on((node, ball)).into_iter().flatten() {
            let mut gap = near.gap - layer.radius;
            if gap < 0.0 && own && layer.snagged((node, ball), (tile, view)) {
                gap = 0.0;
            }
            let at = ball.at + near.out * (near.gap * 0.5);
            let spot = Spot {
                apart: near.gap,
                ..Spot::here(at, -near.out, gap)
            };
            let (beads, spot, by) = if turned {
                ([tile, node], spot.turned(), near.by)
            } else {
                ([node, tile], spot, -near.by)
            };
            let [bead, beside] = beads;
            met.push(Met {
                bead,
                over: beside * SPOTS,
                beside,
                spot,
                by,
            });
        }
    }
    met
}

/// Where two cloths meet, the first of them being the one that pushes along the way of each spot.
pub fn on_cloth(one: (&View, &Sheet), other: (&View, &Sheet)) -> Vec<Met> {
    let mut met = laid(other, one.1, (false, false));
    met.extend(laid(one, other.1, (false, true)));
    met
}

/// Where a cloth meets itself.
pub fn on_itself(own: (&View, &Sheet)) -> Vec<Met> {
    laid(own, own.1, (true, false))
}

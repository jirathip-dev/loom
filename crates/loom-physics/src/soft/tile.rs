use super::Soft;
use super::view::{Ball, Going};
use super::web::{Fold, Web, nearest, shares};
use crate::meet::STEPS;
use crate::world::{index, number};
use glam::Vec3;
use std::cell::OnceCell;

/// The triangle of a cloth between three of its places: where they are, and how far each may go in a step.
#[derive(Clone, Copy, Debug)]
pub struct Tile {
    pub bead: u32,
    pub nodes: [u32; 3],
    pub corners: [Vec3; 3],
    pub goes: [Vec3; 3],
    /// The way straight out of it.
    pub way: Vec3,
}

pub fn mixed(of: [Vec3; 3], by: [f32; 3]) -> Vec3 {
    of.into_iter().zip(by).map(|(own, share)| own * share).sum()
}

/// The place of a triangle that something comes to: how much each corner counts there, the way to it, how far off it is and how it goes past.
pub struct Near {
    pub shares: [f32; 3],
    pub out: Vec3,
    pub gap: f32,
    pub by: Vec3,
}

impl Near {
    /// Whether it is on the triangle, or off it by no more than this share of it.
    pub fn on(&self, off: f32) -> bool {
        self.shares.iter().all(|share| *share > -off)
    }
}

impl Tile {
    fn bounds(&self) -> [Vec3; 2] {
        let [a, b, c] = self.corners;
        let far = self.goes.map(|by| by.abs() * STEPS);
        let far = far[0].max(far[1]).max(far[2]);
        [a.min(b).min(c) - far, a.max(b).max(c) + far]
    }

    /// How far its plane is from `at` along `way`.
    pub fn off(&self, at: Vec3, way: Vec3) -> f32 {
        (self.corners[0] - at).dot(way)
    }

    /// The way straight to its plane from `at`.
    pub fn side(&self, at: Vec3) -> Vec3 {
        self.way * self.off(at, self.way).signum()
    }

    /// Where something at `at` that goes `by` in a step comes to it if it goes `out` through it, and meets it from as far off as `wide`.
    pub fn under(&self, (at, by, wide): (Vec3, Vec3, f32), out: Vec3) -> Option<Near> {
        let off = |on: [f32; 3]| (mixed(self.corners, on) - at).dot(out);
        let here = shares(self.corners, at);
        let gap = off(here);
        let past = mixed(self.goes, here.map(|share| share.clamp(0.0, 1.0))) - by;
        let closes = -past.dot(out);
        let after = if gap > wide && closes > 0.0 {
            ((gap - wide) / closes).min(STEPS)
        } else {
            0.0
        };
        let (corners, goes) = (self.corners, self.goes);
        let mut then = corners;
        for (own, by) in then.iter_mut().zip(goes) {
            *own += by * after;
        }
        let shares = shares(then, at + by * after);
        let past = mixed(goes, shares) - by;
        Some(Near {
            shares,
            out,
            gap: off(shares),
            by: past,
        })
        .filter(|near| near.gap.is_finite())
    }
}

fn overlap([low, high]: [Vec3; 2], [from, to]: [Vec3; 2]) -> bool {
    low.cmple(to).all() && high.cmpge(from).all()
}

/// Things with a box each, in a row along the way in which they are spread most, to look only at those near a place.
pub struct Shelf {
    axis: usize,
    row: Vec<([Vec3; 2], u32)>,
    widest: f32,
}

fn along(at: Vec3, axis: usize) -> f32 {
    at.to_array().get(axis).copied().unwrap_or(0.0)
}

impl Shelf {
    pub fn new(boxes: impl Iterator<Item = ([Vec3; 2], u32)>) -> Self {
        let mut row: Vec<([Vec3; 2], u32)> = boxes.collect();
        let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let all = row.iter().fold(start, |[low, high], ([from, to], _)| {
            [low.min(*from), high.max(*to)]
        });
        let size = all[1] - all[0];
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        row.sort_by(|a, b| {
            let from = |own: &([Vec3; 2], u32)| along(own.0[0], axis);
            from(a).total_cmp(&from(b)).then(a.1.cmp(&b.1))
        });
        let wide = row.iter().map(|([low, high], _)| along(*high - *low, axis));
        let widest = wide.fold(0.0, f32::max);
        Self { axis, row, widest }
    }

    pub fn near(&self, bounds: [Vec3; 2]) -> impl Iterator<Item = u32> {
        let [low, high] = bounds.map(|at| along(at, self.axis));
        let from = |own: &([Vec3; 2], u32)| along(own.0[0], self.axis);
        let start = self
            .row
            .partition_point(|own| from(own) < low - self.widest);
        let near = self.row.iter().skip(start);
        let near = near.take_while(move |own| from(own) <= high);
        near.filter(move |(own, _)| overlap(*own, bounds))
            .map(|(_, at)| *at)
    }
}

/// How a cloth is met in one step: its triangles, and all of it by where it is.
pub struct Sheet<'a> {
    pub web: &'a Web,
    pub rest: &'a [Vec3],
    /// For each of its places that still lies in what it was torn from, where that was; none at all if none does.
    pub lips: Vec<Option<Vec3>>,
    /// The number it shares with what its lips lie in, and with nothing else; none if it was never torn.
    pub kin: Option<u32>,
    pub tiles: Vec<Tile>,
    balls: OnceCell<Shelf>,
    faces: OnceCell<Shelf>,
    beside: OnceCell<Vec<Vec<u32>>>,
    round: OnceCell<Vec<Vec<u32>>>,
}

/// Each place of a cloth, and then the line of each of its ties, as others are.
pub fn balls(soft: &Soft, web: &Web, goes: &[Vec3]) -> Vec<Ball> {
    let line = |ends: [u32; 2], asks: bool| {
        let [from, to] = ends.map(|node| {
            let node = index(node);
            let at = soft.at.get(node).copied().unwrap_or_default();
            (at, goes.get(node).copied().unwrap_or_default())
        });
        Ball {
            at: (from.0 + to.0) * 0.5,
            half: (to.0 - from.0) * 0.5,
            goes: [Going {
                by: (from.1 + to.1) * 0.5,
                swing: (to.1 - from.1) * 0.5,
            }; 2],
            radius: web.radius,
            more: 0.0,
            out: Vec3::ZERO,
            asks: [asks, false],
            tips: [false; 2],
        }
    };
    let nodes = (0..number(soft.at.len())).map(|node| line([node; 2], true));
    let lines = web.ties.iter().map(|tie| line(tie.ends, false));
    nodes.chain(lines).collect()
}

pub fn round(ball: &Ball) -> [Vec3; 2] {
    let far = (ball.far() + ball.swings()) * STEPS;
    let room = ball.room() + far;
    [ball.at - room, ball.at + room]
}

impl<'a> Sheet<'a> {
    pub fn new(web: &'a Web, (rest, at): (&'a [Vec3], &[Vec3]), goes: &[Vec3]) -> Self {
        let pick = |of: &[Vec3], node: u32| of.get(index(node)).copied().unwrap_or_default();
        let faces = (web.first_face()..).zip(&web.faces);
        let tiles = faces.map(|(bead, nodes)| {
            let corners = nodes.map(|node| pick(at, node));
            Tile {
                bead,
                nodes: *nodes,
                corners,
                goes: nodes.map(|node| pick(goes, node)),
                way: Fold::out(corners),
            }
        });
        Self {
            web,
            rest,
            lips: Vec::new(),
            kin: None,
            tiles: tiles.collect(),
            balls: OnceCell::new(),
            faces: OnceCell::new(),
            beside: OnceCell::new(),
            round: OnceCell::new(),
        }
    }

    /// Whether one of these places was the same as one of those of this sheet, or of another with its number, until it was torn there, and still lies in it. Two such lips are each on both sides of the other, and nothing tells which way they would push.
    pub fn was_one(&self, own: &[u32], other: &Self, those: &[u32]) -> bool {
        if self.kin.is_none() || self.kin != other.kin {
            return false;
        }
        let lip = |sheet: &Self, node: &u32| sheet.lips.get(index(*node)).copied().flatten();
        let mut own = own.iter().filter_map(|node| lip(self, node));
        own.any(|at| those.iter().any(|node| lip(other, node) == Some(at)))
    }

    /// Whether `at` is no further than `off` from the outside of one of its triangles.
    pub fn lies_by(&self, at: Vec3, off: f32) -> bool {
        let off = off + self.web.radius;
        let mut near = self.tiles_near([at - off, at + off]);
        near.any(|tile| {
            let there = mixed(tile.corners, nearest(tile.corners, at));
            there.distance(at) <= off
        })
    }

    /// The triangles that have a corner there, by their place among all.
    pub fn round(&self, node: u32) -> &[u32] {
        let all = self.round.get_or_init(|| {
            let mut all = vec![Vec::new(); self.web.held.len()];
            for (at, tile) in (0_u32..).zip(&self.tiles) {
                for node in tile.nodes {
                    if let Some(own) = all.get_mut(index(node)) {
                        own.push(at);
                    }
                }
            }
            all
        });
        all.get(index(node)).map_or(&[], Vec::as_slice)
    }

    /// The places that one of them is tied to.
    pub fn beside(&self, node: u32) -> &[u32] {
        let all = self.beside.get_or_init(|| {
            let mut all = vec![Vec::new(); self.web.held.len()];
            for [one, other] in self.web.ties.iter().map(|tie| tie.ends) {
                for (own, next) in [(one, other), (other, one)] {
                    if let Some(own) = all.get_mut(index(own)) {
                        own.push(next);
                    }
                }
            }
            all
        });
        all.get(index(node)).map_or(&[], Vec::as_slice)
    }

    /// The triangles that may come into a box in this step.
    pub fn tiles_near(&self, bounds: [Vec3; 2]) -> impl Iterator<Item = &Tile> {
        let row = self.faces.get_or_init(|| {
            let each = self.tiles.iter().enumerate();
            Shelf::new(each.map(|(at, tile)| (tile.bounds(), number(at))))
        });
        let near = row.near(bounds);
        near.filter_map(|at| self.tiles.get(index(at)))
    }

    pub fn balls_near<'b>(
        &'b self,
        balls: &'b [Ball],
        bounds: [Vec3; 2],
    ) -> impl Iterator<Item = (u32, &'b Ball)> {
        let row = self.balls.get_or_init(|| {
            let each = (0_u32..).zip(balls);
            Shelf::new(each.map(|(bead, ball)| (round(ball), bead)))
        });
        let near = row.near(bounds);
        near.filter_map(|bead| Some((bead, balls.get(index(bead))?)))
    }
}

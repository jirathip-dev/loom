use super::met::Moves;
use super::view::{Ball, Going, NEAR};
use crate::meet::{STEPS, Spot, TOUCH, meet};
use crate::rod::Rod;
use crate::shape::Placed;
use crate::world::{index, number};
use glam::Vec3;
use std::ops::Range;

/// How many numbers a sheet has for what is met between its edges: two for each way that it may go, one for the corners of what lies on it, one for each edge, and one for each end of a line on it.
pub const LAID: u32 = 9;
const CORNERS: u32 = 4;
const EDGES: u32 = 5;
const ENDS: u32 = 7;
const MOST: usize = 4;
const LOOKS: u8 = 8;
const TRIES: u8 = 16;
const ALIKE: f32 = 1e-4;
const WITHIN: f32 = 0.001;
const ASLANT: f32 = 0.2;

/// What lies between the two edges of a broad thing, from one place to the next, and how thick it is about there at either place.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    pub edges: [[Vec3; 2]; 2],
    pub thick: [f32; 2],
}

impl Sheet {
    fn across(&self, along: f32) -> [Vec3; 2] {
        self.edges.map(|[from, to]| from.lerp(to, along))
    }

    pub fn line(&self, aside: f32) -> Rod {
        let [one, other] = self.edges;
        let [radius, end] = self.thick;
        Rod {
            from: one[0].lerp(other[0], aside),
            to: one[1].lerp(other[1], aside),
            radius,
            more: end - radius,
        }
    }

    /// How far along it and how far across the place in it is that is nearest to `at`.
    pub fn under(&self, at: Vec3) -> [f32; 2] {
        let (mut along, mut aside) = (0.5, 0.5);
        for _ in 0..LOOKS {
            along = self.line(aside).under(at);
            aside = share(self.across(along), at);
        }
        [along, aside]
    }

    fn inward(&self, [along, aside]: [f32; 2], side: Vec3) -> Option<Vec3> {
        let line = self.line(aside);
        let way = line.to - line.from;
        let [one, other] = self.across(along);
        let out = (other - one).cross(way).try_normalize()?;
        let out = if out.dot(side) < 0.0 { -out } else { out };
        if line.is_even() {
            return Some(out);
        }
        let leans = line.leans();
        let rise = (1.0 - leans * leans).max(0.0).sqrt();
        (out * rise + way.normalize_or_zero() * leans).try_normalize()
    }

    /// How far along it the place in it is that is nearest to `at`, where that is, and how thick it is there.
    pub fn place(&self, at: Vec3) -> (f32, Vec3, f32) {
        let [along, aside] = self.under(at);
        let line = self.line(aside);
        (along, line.from.lerp(line.to, along), line.thick(along))
    }

    fn nearest(&self, solid: &Placed, mut aside: f32) -> Option<Near> {
        let mut found = None;
        for _ in 0..LOOKS {
            let line = self.line(aside);
            let spots = meet(solid, &Placed::Round(line), f32::INFINITY, Vec3::ZERO);
            let spot = spots.into_iter().min_by(|a, b| a.gap.total_cmp(&b.gap))?;
            let [there, here] = spot.ends();
            let across = self.across(line.under(here));
            let core = there - solid.round(there, spot.normal);
            let next = share(across, core);
            found = Some(Near {
                gap: spot.gap,
                normal: spot.normal,
                aside,
            });
            if (next - aside).abs() * across[0].distance(across[1]) < ALIKE {
                break;
            }
            aside = next;
        }
        found
    }

    fn on(&self, by: &Self, share: f32) -> Self {
        let mut on = *self;
        for (edge, by) in on.edges.iter_mut().zip(by.edges) {
            for (at, by) in edge.iter_mut().zip(by) {
                *at += by * share;
            }
        }
        on
    }
}

fn share([from, to]: [Vec3; 2], at: Vec3) -> f32 {
    let way = to - from;
    let share = (at - from).dot(way) / way.length_squared().max(f32::MIN_POSITIVE);
    share.clamp(0.0, 1.0)
}

/// A sheet as others meet it: its two edges, and where between them the lines lie by which it is always met.
#[derive(Clone, Debug)]
pub struct Broad {
    /// The number of the first line laid across it.
    pub bead: u32,
    /// The number of the first by which it is always met.
    pub own: u32,
    pub edges: [Ball; 2],
    pub lines: Vec<f32>,
}

/// Where a corner of a solid comes to lie on a sheet.
pub struct Corner {
    pub number: u32,
    pub spot: Spot,
    pub by: Vec3,
}

struct Near {
    gap: f32,
    normal: Vec3,
    aside: f32,
}

impl Broad {
    fn at(&self) -> Sheet {
        let edge = |ball: &Ball| [ball.at - ball.half, ball.at + ball.half];
        let [one, _] = &self.edges;
        Sheet {
            edges: self.edges.each_ref().map(edge),
            thick: [one.radius, one.radius + one.more],
        }
    }

    fn goes(&self, way: usize, moves: Moves) -> Sheet {
        let edge = |ball: &Ball| {
            let going = ball.goes.get(way).copied().unwrap_or_default();
            let ends = [-1.0, 1.0].map(|end| (ball.at + ball.half * end, end));
            ends.map(|(at, end)| going.at(end) - moves(at))
        };
        Sheet {
            edges: self.edges.each_ref().map(edge),
            thick: [0.0; 2],
        }
    }

    fn first(&self, solid: &Placed, by: &Sheet) -> Option<[f32; 3]> {
        let start = self.at();
        let [low, high] = solid.bounds();
        let [_, aside] = start.under((low + high) * 0.5);
        let mut share = 0.0_f32;
        let mut least: Option<[f32; 3]> = None;
        let mut aside = aside;
        for _ in 0..TRIES {
            let on = start.on(by, share);
            let near = on.nearest(solid, aside)?;
            aside = near.aside;
            if least.as_ref().is_none_or(|[gap, ..]| near.gap < *gap) {
                least = Some([near.gap, share, aside]);
            }
            let closing = by.edges.as_flattened().iter();
            let closing = closing.map(|by| -by.dot(near.normal));
            let closing = closing.fold(0.0, f32::max);
            if near.gap <= TOUCH || share >= STEPS || closing <= 0.0 {
                break;
            }
            share = (share + near.gap / closing).min(STEPS);
        }
        least
    }

    /// How near a ball or a line of another soft thing comes to it on any way that both may go, and how soon.
    pub fn comes(&self, ball: &Ball) -> Option<[f32; 2]> {
        let solid = ball.placed();
        let ways = ball
            .ways()
            .flat_map(|going| (0..self.ways()).map(move |way| (going, way)));
        let each = ways.filter_map(|(going, way)| {
            let moves = |at: Vec3| going.at(ball.along(at));
            self.first(&solid, &self.goes(way, &moves))
        });
        each.map(|[gap, share, _]| [gap.max(TOUCH), share])
            .min_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))
    }

    /// Its two edges, if it is not always met by them.
    pub fn brinks(&self) -> impl Iterator<Item = (u32, f32, Ball)> {
        let edges = [0.0, 1.0].into_iter().zip(self.bead + EDGES..);
        let edges = edges.filter(|_| self.lines.len() < 2);
        edges.map(|(aside, bead)| (bead, aside, self.laid(aside)))
    }

    /// How far across it one of its lines lies that is always the same.
    pub fn aside(&self, bead: u32) -> Option<f32> {
        if let Some(edge) = bead.checked_sub(self.bead + EDGES) {
            return [0.0, 1.0].get(index(edge)).copied();
        }
        self.lines.get(index(bead.checked_sub(self.own)?)).copied()
    }

    /// How far its outside is from `at`: less than nothing if that is in it.
    pub fn off(&self, at: Vec3) -> f32 {
        let (_, on, thick) = self.at().place(at);
        on.distance(at) - thick
    }

    /// The furthest that any of it may go.
    pub fn far(&self) -> f32 {
        let far = |ball: &Ball| {
            let ways = ball.ways();
            ways.map(|going| going.by.length() + going.swing.length())
                .fold(0.0, f32::max)
        };
        self.edges.iter().map(far).fold(0.0, f32::max)
    }

    fn laid(&self, aside: f32) -> Ball {
        let [one, other] = &self.edges;
        let mut goes = one.goes;
        for (own, other) in goes.iter_mut().zip(other.goes) {
            *own = Going {
                by: own.by.lerp(other.by, aside),
                swing: own.swing.lerp(other.swing, aside),
            };
        }
        Ball {
            at: one.at.lerp(other.at, aside),
            half: one.half.lerp(other.half, aside),
            goes,
            next: LAID,
            ..*one
        }
    }

    fn ways(&self) -> usize {
        let one = self.edges.iter().all(|ball| ball.goes[0] == ball.goes[1]);
        if one { 1 } else { 2 }
    }

    /// The lines by which a solid meets it that goes as `moves` says: where it comes first on each way, so that nothing is too small to be met.
    pub fn lines(&self, solid: &Placed, moves: Moves) -> Vec<(u32, f32, Ball)> {
        let [one, other] = &self.edges;
        let wide = one.at.distance(other.at);
        let mut taken = self.lines.clone();
        let mut laid = Vec::new();
        for (way, bead) in (0..self.ways()).zip(self.bead..) {
            let Some([.., aside]) = self.first(solid, &self.goes(way, moves)) else {
                continue;
            };
            let there = |own: &f32| (own - aside).abs() * wide < ALIKE;
            if !taken.iter().any(there) {
                taken.push(aside);
                laid.push((bead, aside, self.laid(aside)));
            }
        }
        if solid.points().len() > 1 {
            laid.extend(self.brinks());
        }
        laid
    }

    fn lands(
        &self,
        (at, thick): (Vec3, f32),
        (way, moves): (usize, Moves),
        side: &dyn Fn(Vec3) -> Vec3,
    ) -> Option<(Spot, Vec3)> {
        let sheet = self.at();
        let place = |to: Vec3| {
            let [along, aside] = sheet.under(to);
            let ball = self.laid(aside);
            let going = ball.goes.get(way).copied().unwrap_or_default();
            let end = along * 2.0 - 1.0;
            let on = ball.at + ball.half * end;
            let radius = sheet.line(aside).thick(along);
            let out = sheet.inward([along, aside], side(on))?;
            Some((on, radius, out, going.at(end) - moves(at)))
        };
        let gap = |on: Vec3, radius: f32, out: Vec3| (on - at).dot(out) - thick - radius;
        let (on, radius, out, by) = place(at)?;
        let closing = -by.dot(out);
        let until = if closing > 0.0 {
            gap(on, radius, out).max(0.0) / closing
        } else {
            0.0
        };
        let to = at - by * until.min(STEPS);
        let (on, radius, out, by) = place(to)?;
        let off = to - on;
        let over = off.distance(out * off.dot(out)) < WITHIN;
        let gap = gap(on, radius, out);
        let comes = gap + by.dot(out).min(0.0) * STEPS < NEAR;
        (over && comes).then(|| {
            let own = at + out * thick;
            let there = on - out * radius;
            let spot = Spot {
                until: [there - out * gap - own, Vec3::ZERO],
                ..Spot::here(there - out * (gap * 0.5), out, gap)
            };
            (spot, by)
        })
    }

    /// The corners of a solid, or the middles of its round ends, that come to lie on it, so that what is thin or turns does not tip through where no line is. `side` is the way from the solid to it, if that is known.
    pub fn corners(&self, solid: &Placed, moves: Moves, side: Option<Vec3>) -> Vec<Corner> {
        let [low, high] = solid.bounds();
        let middle = (low + high) * 0.5;
        let known = |on: Vec3| side.unwrap_or(on - middle);
        let mut found: Vec<Corner> = Vec::new();
        for (number, point) in (0_u32..).zip(solid.points()) {
            let each = 0..self.ways();
            let each = each.filter_map(|way| self.lands(point, (way, moves), &known));
            let each = each.filter(|(spot, _)| spot.gap > -2.0 * point.1 - NEAR);
            let fast = |(spot, by): &(Spot, Vec3)| -by.dot(spot.normal);
            let first = each.max_by(|a, b| fast(a).total_cmp(&fast(b)));
            found.extend(first.map(|(spot, by)| Corner { number, spot, by }));
        }
        found.sort_by(|a, b| a.spot.gap.total_cmp(&b.spot.gap));
        found.truncate(MOST);
        found
    }

    /// The number of what the corners of a solid are met by.
    pub const fn corner(&self) -> u32 {
        self.bead + CORNERS
    }

    /// Whether what comes from `way` to a line that lies so far `aside` in it has to come through the sheet itself.
    pub fn covers(&self, aside: f32, way: Vec3) -> bool {
        let [one, other] = &self.edges;
        let across = other.at - one.at;
        let turned = across + other.goes[1].by - one.goes[1].by;
        [across, turned].into_iter().all(|across| {
            let along = way.dot(across.normalize_or_zero());
            (along > ASLANT && aside < 1.0) || (along < -ASLANT && aside > 0.0)
        })
    }

    /// Whether a solid is narrower than the sheet.
    pub fn wider(&self, solid: &Placed) -> bool {
        let [one, other] = &self.edges;
        let across = other.at - one.at;
        let way = across.normalize_or_zero();
        solid.level(way) + solid.level(-way) < across.length()
    }

    /// The box that holds it.
    pub fn bounds(&self) -> [Vec3; 2] {
        let [one, other] = self.edges.each_ref().map(|ball| (ball.at, ball.room()));
        let low = (one.0 - one.1).min(other.0 - other.1);
        [low, (one.0 + one.1).max(other.0 + other.1)]
    }

    /// Whether it is no further than `off` from the box between two corners.
    pub fn near(&self, [low, high]: [Vec3; 2], off: f32) -> bool {
        let [from, to] = self.bounds();
        (from - off).cmple(high).all() && (to + off).cmpge(low).all()
    }

    /// The numbers of all lines laid across it.
    pub fn beads(&self) -> Range<u32> {
        self.bead..self.bead + LAID
    }

    /// The numbers of the lines by which it is always met.
    pub fn fixed(&self) -> Range<u32> {
        self.own..self.own + number(self.lines.len())
    }

    /// The lines by which a ball or a line of another soft thing meets it, on each way that both may go, and those under its ends, or at the edge that it goes out over, so that it does not tip through.
    pub fn for_ball(&self, ball: &Ball) -> Vec<(u32, Ball)> {
        let mut laid = Vec::new();
        for (way, going) in (0_u32..).zip(ball.ways()) {
            let moves = |at: Vec3| going.at(ball.along(at));
            let lines = self.lines(&ball.placed(), &moves).into_iter();
            laid.extend(lines.map(|(bead, _, line)| (bead + way * 2, line)));
        }
        let sheet = self.at();
        let ends = ball.ends().map(|(end, at)| (end, sheet.under(at)[1]));
        laid.extend(ends.map(|(end, aside)| (self.bead + ENDS + end, self.laid(aside))));
        laid
    }
}

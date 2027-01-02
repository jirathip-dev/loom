use super::{Bound, Row, Soft};
use crate::turn::Turn;
use crate::world::number;
use crate::{Part, Shape};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

const ROUND: u8 = 32;
const STEM: u8 = 12;
const QUARTERS: u8 = 63;
const OFF: f32 = 4e-4;
const MOST: f32 = 16.0;
const FINE: f32 = 0.5;
const TIP: f32 = 1e-4;
const THIN: f32 = 1.5e-3;

/// What of a soft piece can get wet: triangles that go where it goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    pub corners: Vec<Bound>,
    /// Each has its front outside.
    pub faces: Vec<[u32; 3]>,
    /// How far from its triangles its outside is to either side, if it is a sheet and not closed.
    pub thick: Option<f32>,
    /// Whether it is so thin that nothing worth telling is ever far in it.
    pub flat: bool,
}

/// All of a soft piece that its covers are made from: they are the same as long as this is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mould {
    rest: Vec<Vec3>,
    rough: bool,
    sizes: [f32; 2],
    parts: Vec<Part>,
    cells: Vec<[u32; 8]>,
    rims: Vec<[Bound; 3]>,
    faces: Vec<[u32; 3]>,
}

fn lay<T>(cover: (&mut Vec<T>, &mut Vec<[u32; 3]>), rows: Vec<Vec<T>>, closed: bool) {
    let (corners, faces) = cover;
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0) + usize::from(closed);
    let mut last: Vec<u32> = Vec::new();
    for row in rows {
        let first = corners.len();
        let count = row.len();
        corners.extend(row);
        let own: Vec<u32> = (0..wide).map(|at| number(first + at % count)).collect();
        let pairs = last.iter().zip(last.iter().skip(1));
        for ((a, b), (c, d)) in pairs.zip(own.iter().zip(own.iter().skip(1))) {
            let each = [([*a, *c, *b], a != b), ([*b, *c, *d], c != d)];
            faces.extend(each.into_iter().filter(|own| own.1).map(|own| own.0));
        }
        last = own;
    }
}

fn corners(radius: f32, off: f32, least: u8) -> u8 {
    let quarter = PI * 0.25 * (radius / off).sqrt();
    let enough = (1..QUARTERS).find(|count| f32::from(*count) >= quarter);
    least.max(enough.unwrap_or(QUARTERS) * 4)
}

fn round(count: u8) -> impl Iterator<Item = Vec2> {
    let each = (0..count).map(move |at| f32::from(at) / f32::from(count) * TAU);
    each.map(Vec2::from_angle)
}

fn along(from: Vec2, to: Vec2, grain: f32) -> Vec<Vec2> {
    let count = (from.distance(to) / (grain * FINE)).ceil().clamp(1.0, MOST);
    let each = (0_u8..=16).map(f32::from).take_while(|at| *at <= count);
    each.map(|at| from + (to - from) * (at / count)).collect()
}

fn dome(from: f32, high: f32, (radius, count): (f32, u8)) -> impl Iterator<Item = Vec2> {
    let each = (0..=count / 4).map(move |at| from + PI * f32::from(at) / f32::from(count / 2));
    each.map(move |turn| Vec2::from_angle(turn) * radius + Vec2::Y * high)
}

type Rows = Vec<Vec<Vec3>>;

fn turned(line: impl IntoIterator<Item = Vec2>, tip: f32, count: u8) -> Rows {
    let rows = line.into_iter().map(|at| {
        let ring = round(count).map(|way| Vec3::new(way.x * at.x, at.y, way.y * at.x));
        if at.x <= tip {
            vec![Vec3::Y * at.y]
        } else {
            ring.collect()
        }
    });
    rows.collect()
}

fn sides(half: Vec3, grain: f32) -> Vec<Rows> {
    let ways = [
        [Vec3::X, Vec3::Y, Vec3::Z],
        [Vec3::Y, Vec3::Z, Vec3::X],
        [Vec3::Z, Vec3::X, Vec3::Y],
    ];
    let both = ways
        .into_iter()
        .flat_map(|[x, y, z]| [[x, y, z], [-x, z, y]]);
    let line = |way: Vec3| {
        let far = way.dot(half);
        let each = along(Vec2::X * -far, Vec2::X * far, grain).into_iter();
        each.map(move |at| way * at.x)
    };
    let side = |[out, up, on]: [Vec3; 3]| {
        let row = |up: Vec3| line(on).map(|on| out * half + up + on).collect();
        line(up).map(row).collect()
    };
    both.map(side).collect()
}

fn sheets(shape: Shape, grain: f32) -> (Vec<Rows>, bool) {
    match shape {
        Shape::Ball { radius } => {
            let count = corners(radius, OFF, ROUND);
            let half = |from: f32| dome(from, 0.0, (radius, count));
            let line = half(-PI * 0.5).chain(half(0.0).skip(1));
            (vec![turned(line, radius * TIP, count)], true)
        }
        Shape::Capsule { half, radius } => {
            let count = corners(radius, OFF, ROUND);
            let [low, high] = [-half, half].map(|high| Vec2::new(radius, high));
            let side = along(low, high, grain).into_iter().skip(1);
            let line = dome(-PI * 0.5, -half, (radius, count)).chain(side);
            let line = line.chain(dome(0.0, half, (radius, count)).skip(1));
            (vec![turned(line, radius * TIP, count)], true)
        }
        Shape::Block { half } => (sides(half, grain), false),
        Shape::Drum { half, radius } => {
            let [low, high] = [-half, half].map(|high| Vec2::new(radius, high));
            let count = corners(radius * 0.5, OFF, ROUND);
            let tips = [low, high].map(|at| at * Vec2::Y);
            let ends = [(tips[0], low), (low, high), (high, tips[1])];
            let line = |(from, to)| turned(along(from, to, grain), 0.0, count);
            (ends.map(line).into(), true)
        }
    }
}

fn blended([middle, wide, thick]: &[Bound; 3], way: Vec2) -> Bound {
    let mut on = *middle;
    for (own, (wide, thick)) in on
        .shares
        .iter_mut()
        .zip(wide.shares.iter().zip(thick.shares))
    {
        *own += (wide - *own) * way.x + (thick - *own) * way.y;
    }
    on
}

fn stem(row: &Row, count: u8, flat: bool) -> Cover {
    let mut cover = Cover {
        flat,
        ..Cover::default()
    };
    let ring =
        |rim: &[Bound; 3]| -> Vec<Bound> { round(count).map(|way| blended(rim, way)).collect() };
    let tip = |rim: &[Bound; 3]| rim.iter().take(1).copied().collect();
    let first = row
        .rims
        .iter()
        .take(1)
        .flat_map(|rim| [tip(rim), ring(rim)]);
    let last = row
        .rims
        .iter()
        .rev()
        .take(1)
        .flat_map(|rim| [ring(rim), tip(rim)]);
    for rows in [
        first.collect(),
        row.rims.iter().map(ring).collect(),
        last.collect(),
    ] {
        lay((&mut cover.corners, &mut cover.faces), rows, true);
    }
    cover
}

impl Mould {
    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts
    }
}

impl Soft {
    fn stuffing(&self, part: &Part) -> Cover {
        let (mut corners, mut faces) = (Vec::new(), Vec::new());
        let (sheets, closed) = sheets(part.shape, self.grain);
        for rows in sheets {
            lay((&mut corners, &mut faces), rows, closed);
        }
        let place = |at: Vec3| self.bound(part.at + part.turn.turns(at));
        Cover {
            corners: corners.into_iter().map(place).collect(),
            faces,
            thick: None,
            flat: false,
        }
    }

    fn across(&self, row: &Row) -> Vec2 {
        let far = |[middle, wide, thick]: &[Bound; 3]| {
            let [middle, wide, thick] = [middle, wide, thick].map(|on| on.blend(&self.rest));
            let far = Vec2::new(wide.distance(middle), thick.distance(middle));
            Vec2::new(far.max_element(), far.min_element())
        };
        row.rims.iter().map(far).fold(Vec2::ZERO, Vec2::max)
    }

    pub(crate) fn mould(&self) -> Mould {
        let (row, web) = (self.row(), self.web());
        Mould {
            rest: self.rest.clone(),
            rough: self.rough,
            sizes: [self.thin, self.grain],
            parts: self.parts.clone(),
            cells: self.cells.iter().map(|cell| cell.nodes).collect(),
            rims: row.map_or_else(Vec::new, |row| row.rims.clone()),
            faces: web.map_or_else(Vec::new, |web| web.wound().collect()),
        }
    }

    pub(crate) fn covers(&self) -> Vec<Cover> {
        if let Some(row) = self.row() {
            let across = self.across(row);
            let count = corners(across.x * 0.5, OFF, STEM);
            let count = if self.rough { count / 2 } else { count };
            return vec![stem(row, count, across.y <= THIN)];
        }
        if let Some(web) = self.web() {
            let node = |at: usize| {
                let mut on = Bound::default();
                (on.nodes[0], on.shares[0]) = (number(at), 1.0);
                on
            };
            return vec![Cover {
                corners: (0..self.rest.len()).map(node).collect(),
                faces: web.wound().collect(),
                thick: Some(self.thin * 0.5),
                flat: true,
            }];
        }
        self.parts.iter().map(|part| self.stuffing(part)).collect()
    }

    pub(crate) const fn origin(&self) -> Vec3 {
        self.origin
    }

    pub(crate) fn rest(&self) -> &[Vec3] {
        &self.rest
    }
}

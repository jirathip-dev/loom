use glam::{IVec3, Vec2};

use super::{
    Spot,
    point::Quarter,
    surface::{Face, Surface},
};
use crate::mesh::MeshData;

const MIDDLE: [f32; 1] = [0.5];

const ENDS: [f32; 2] = [0.0, 1.0];

type Knot = (f32, u32);

/// One block's face on its way into the mesh.
pub struct Patch<'a, P> {
    pub surface: &'a Surface,
    pub mesh: &'a mut MeshData,
    pub paint: &'a P,
    pub block: IVec3,
    pub side: Face,
    pub made: Vec<(Vec2, u32)>,
}

fn trimmed(lines: &[f32], [first, last]: [bool; 2]) -> &[f32] {
    let end = lines.len() - usize::from(last);
    lines.get(usize::from(first)..end).unwrap_or_default()
}

impl<P: Fn(&Spot) -> [u8; 4]> Patch<'_, P> {
    /// Fills the face row by row. A side with other corners than the rows inside it is woven to them, and so is each side of a flat face to its middle. A face whose sides have no corners between their ends is two triangles.
    pub fn cover(&mut self) {
        let Face { across, up, .. } = self.side;
        let flat = self.surface.flat(self.block, self.side);
        let own = [across, up].map(|along| self.surface.lines(self.block, along, false));
        let [columns, rows] = &own;
        let [low, high] = [-up, up].map(|beside| self.edge(beside, across));
        let [left, right] = [-across, across].map(|beside| self.edge(beside, up));

        let plain = [&low, &high, &left, &right].iter().all(|on| on.len() == 2);
        if plain {
            let (right, left) = (self.column(1.0, &right), self.column(0.0, &left));
            return self.weave(&right, &left);
        }

        let apart = |side: &Vec<f32>, own: &Vec<f32>| flat || side != own;
        let [by_low, by_high] = [&low, &high].map(|side| apart(side, columns));
        let [by_left, by_right] = [&left, &right].map(|side| apart(side, rows));
        let (columns, rows) = if flat {
            (&MIDDLE[..], &MIDDLE[..])
        } else {
            (
                trimmed(columns, [by_left, by_right]),
                trimmed(rows, [by_low, by_high]),
            )
        };
        let inside: Vec<_> = rows.iter().map(|&up| self.row(up, columns)).collect();
        for pair in inside.windows(2) {
            if let [low, high] = pair {
                self.weave(low, high);
            }
        }
        if let (true, Some(inner)) = (by_low, inside.first()) {
            let low = self.row(0.0, &low);
            self.weave(&low, inner);
        }
        if let (true, Some(inner)) = (by_high, inside.last()) {
            let high = self.row(1.0, &high);
            self.weave(inner, &high);
        }
        if let (true, Some(&at)) = (by_left, columns.first()) {
            let (inner, left) = (self.column(at, rows), self.column(0.0, &left));
            self.weave(&inner, &left);
        }
        if let (true, Some(&at)) = (by_right, columns.last()) {
            let (right, inner) = (self.column(1.0, &right), self.column(at, rows));
            self.weave(&right, &inner);
        }
    }

    fn edge(&self, beside: IVec3, along: IVec3) -> Vec<f32> {
        let Self { block, side, .. } = *self;
        if self.surface.flat(block, side) && self.surface.flat(block + beside, side) {
            return ENDS.to_vec();
        }
        let from = block + side.out.max(IVec3::ZERO) + beside.max(IVec3::ZERO);
        if self.surface.straight(from, along) {
            return ENDS.to_vec();
        }
        let rim = self.surface.on_rim(from, along);
        self.surface.lines(block, along, rim)
    }

    fn row(&mut self, up: f32, columns: &[f32]) -> Vec<Knot> {
        let knot = |&across: &f32| (across, self.corner(Vec2::new(across, up)));
        columns.iter().map(knot).collect()
    }

    fn column(&mut self, across: f32, rows: &[f32]) -> Vec<Knot> {
        let knot = |&up: &f32| (up, self.corner(Vec2::new(across, up)));
        rows.iter().map(knot).collect()
    }

    fn weave(&mut self, mut right: &[Knot], mut left: &[Knot]) {
        while let (&[(_, a), ref rights @ ..], &[(_, b), ref lefts @ ..]) = (right, left) {
            let nearer = |to: &&Knot| rights.first().is_none_or(|other| to.0 <= other.0);
            if let Some(&(_, to)) = lefts.first().filter(nearer) {
                self.triangle([a, to, b]);
                left = lefts;
            } else if let Some(&(_, to)) = rights.first() {
                self.triangle([a, to, b]);
                right = rights;
            } else {
                return;
            }
        }
    }

    fn triangle(&mut self, corners: [u32; 3]) {
        let at = |i| usize::try_from(i).ok().and_then(|i| self.mesh.at.get(i));
        let [a, b, c] = corners.map(at);
        if a != b && b != c && c != a {
            self.mesh.index.extend(corners);
        }
    }

    fn corner(&mut self, on: Vec2) -> u32 {
        if let Some(&(_, made)) = self.made.iter().find(|(at, _)| *at == on) {
            return made;
        }
        let Self { block, side, .. } = *self;
        let across = side.across.as_vec3();
        let up = side.up.as_vec3();
        let out = side.out.max(IVec3::ZERO).as_vec3();
        let start = out + across * on.x + up * on.y;
        let nearest = start.round();
        let start = start - nearest;
        let nearest = nearest.as_ivec3();
        let way = side.out.as_vec3();
        let inward = |on: f32| if on < 0.5 { 1.0 } else { -1.0 };
        let (slid, normal) = if self.surface.square(block + nearest) {
            (start, way)
        } else {
            let face = Quarter {
                out: way,
                sides: [across * inward(on.x), up * inward(on.y)],
            };
            let meets = self.surface.point(block + nearest);
            let slid = meets.settle(start);
            (slid, meets.normal(start, slid, face))
        };
        let at = self.surface.world(block + nearest, slid);
        let spot = Spot {
            at,
            normal,
            block: self.surface.place(block),
            face: side.out,
        };
        let start = self.surface.place(block + nearest).as_vec3() + start;
        let flat = Vec2::new(start.dot(across), start.dot(up));
        let made = self.mesh.push(at, normal, flat, (self.paint)(&spot));
        self.made.push((on, made));
        made
    }
}

use super::CASCADES;
use super::runs::{Bits, Four, swept};
use super::uniform::{SceneUniform, sunward};
use crate::scene::BLINK_REACH;
use crate::{Instance, Vertex};
use bytemuck::cast_slice;
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use std::f32::consts::SQRT_2;
use std::iter::repeat;
use std::ops::Range;

const LANES: u32 = 0b1111;
const BLOCK: usize = 16;
const HELD: f32 = 0.96;

/// One face of the cube a point light sees: the light's place and radius, and the axis the face looks along.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub at: Vec3,
    pub radius: f32,
    pub along: Vec3,
}

/// The middle and half the sides of the box around a mesh, how far from the middle its vertices reach, and how far they reach from its origin.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bound {
    middle: Vec3,
    half: Vec3,
    radius: f32,
    pub reach: f32,
}

/// The ball in the world that an instance stays inside, however it sways and blinks, and the height that no part of it is above.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ball {
    pub centre: Vec3,
    pub radius: f32,
    pub top: f32,
}

type Lanes = [Vec4; 3];

/// A plane, or one axis of a map, as it reads four balls at once: how far along it each is, and how far each reaches along it.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    x: Vec4,
    y: Vec4,
    z: Vec4,
    w: Vec4,
    long: Vec4,
}

/// What a pass sees: a lamp's cube face or the six planes of a matrix's clip volume, facing in.
#[derive(Clone, Debug)]
pub enum Sight {
    Face(Face),
    Through(Vec<Row>),
}

/// What the eye sees, and what no light of the sun goes on from into its view.
#[derive(Debug, Default)]
pub struct Eyed {
    pub seen: Bits,
    pub dark: Bits,
}

/// `place` stretches nothing by more.
pub fn longest_stretch(place: Mat4) -> f32 {
    let axes = [place.x_axis, place.y_axis, place.z_axis];
    let [x, y, z] = axes.map(|axis| axis.to_array().map(Vec4::splat));
    let lanes = |[x, y, z, _]: [Vec4; 4]| [x, y, z];
    stretches(lanes(x), lanes(y), lanes(z)).x
}

/// How far sway and blink may take a vertex that is within `reach` of its mesh's origin, in the mesh's own space.
pub fn roam(reach: f32, one: &Instance) -> f32 {
    let blink = BLINK_REACH * one.blink.abs();
    let still = reach + blink;
    blink + one.sway.abs() * still * still
}

/// `instances` as a range of the frame's instance list.
pub fn whole(instances: &Range<u32>) -> Range<usize> {
    let bound = |n| usize::try_from(n).unwrap_or(usize::MAX);
    bound(instances.start)..bound(instances.end)
}

impl Bound {
    pub fn of(vertices: &[Vertex]) -> Self {
        let places = || vertices.iter().map(|corner| Vec3::from_array(corner.at));
        let furthest = |from| places().map(|at| at.distance(from)).fold(0.0, f32::max);
        let low = places().reduce(Vec3::min).unwrap_or_default();
        let high = places().reduce(Vec3::max).unwrap_or_default();
        let middle = low.midpoint(high);
        Self {
            middle,
            half: (high - low) * 0.5,
            radius: furthest(middle),
            reach: furthest(Vec3::ZERO),
        }
    }

    pub fn about_origin(reach: f32) -> Self {
        Self {
            middle: Vec3::ZERO,
            half: Vec3::splat(reach),
            radius: reach,
            reach,
        }
    }

    /// Writes for each of `rows` its ball and whether it is as in `last`: rows this same bound was placed by and their balls.
    pub fn place(
        self,
        rows: &[Instance],
        (balls, still): (&mut [Ball], &mut [bool]),
        (was, kept): (&[Instance], &[Ball]),
    ) {
        let last = was.chunks(BLOCK).zip(kept.chunks(BLOCK));
        let last = last.chain(repeat((&[][..], &[][..])));
        let into = balls.chunks_mut(BLOCK).zip(still.chunks_mut(BLOCK));
        for ((rows, (balls, still)), (was, kept)) in rows.chunks(BLOCK).zip(into).zip(last) {
            if cast_slice::<_, u8>(rows) == cast_slice::<_, u8>(was) && balls.len() == kept.len() {
                balls.copy_from_slice(kept);
                still.fill(true);
            } else {
                self.place_all(rows, balls);
            }
        }
    }

    fn place_all(self, rows: &[Instance], balls: &mut [Ball]) {
        for (rows, balls) in rows.chunks(4).zip(balls.chunks_mut(4)) {
            let four = if let [a, b, c, d] = rows {
                [a, b, c, d]
            } else {
                let [Some(a), b, c] = [0, 1, 2].map(|at| rows.get(at)) else {
                    continue;
                };
                [a, b.unwrap_or(a), c.unwrap_or(a), a]
            };
            for (ball, made) in balls.iter_mut().zip(self.placed(four)) {
                *ball = made;
            }
        }
    }

    fn placed(self, four: [&Instance; 4]) -> [Ball; 4] {
        let axis = |of: fn(&Mat4) -> Vec4| {
            let [a, b, c, d] = four.map(|one| of(&one.place));
            let lanes = Mat4::from_cols(a, b, c, d).transpose();
            [lanes.x_axis, lanes.y_axis, lanes.z_axis]
        };
        let [right, top, back] = [
            axis(|place| place.x_axis),
            axis(|place| place.y_axis),
            axis(|place| place.z_axis),
        ];
        let stretch = stretches(right, top, back);
        let moves = four.iter().any(|one| one.sway != 0.0 || one.blink != 0.0);
        let roam = if moves {
            stretch * Vec4::from_array(four.map(|one| roam(self.reach, one)))
        } else {
            Vec4::ZERO
        };
        let [across, over, ahead] = turned([right, top, back]);
        let [x, y, z] = axis(|place| place.w_axis);
        let height = y + reads(over, self.middle);
        let tops = height + reads(over.map(Vec4::abs), self.half) + roam;
        let balls = Mat4::from_cols(
            x + reads(across, self.middle),
            height,
            z + reads(ahead, self.middle),
            stretch * self.radius + roam,
        )
        .transpose();
        let each = [balls.x_axis, balls.y_axis, balls.z_axis, balls.w_axis];
        let mut tops = tops.to_array().into_iter();
        each.map(|at| Ball {
            centre: at.truncate(),
            radius: at.w,
            top: tops.next().unwrap_or_default(),
        })
    }
}

fn dot([x, y, z]: Lanes, [across, over, ahead]: Lanes) -> Vec4 {
    x * across + y * over + z * ahead
}

fn reads([a, b, c]: Lanes, by: Vec3) -> Vec4 {
    a * by.x + b * by.y + c * by.z
}

fn turned([[ax, ay, az], [bx, by, bz], [cx, cy, cz]]: [Lanes; 3]) -> [Lanes; 3] {
    [[ax, bx, cx], [ay, by, cy], [az, bz, cz]]
}

fn stretches(x: Lanes, y: Lanes, z: Lanes) -> Vec4 {
    let [near, next, last] = [dot(x, y), dot(y, z), dot(z, x)].map(Vec4::abs);
    let rows = [
        dot(x, x) + near + last,
        dot(y, y) + next + near,
        dot(z, z) + last + next,
    ];
    rows.into_iter()
        .fold(Vec4::ZERO, |most, row| row.max(most))
        .sqrt()
}

fn planes(matrix: Mat4) -> [Vec4; 6] {
    let [x, y, z, w] = [0, 1, 2, 3].map(|row| matrix.row(row));
    [w + x, w - x, w + y, w - y, z, w - z]
}

impl Row {
    fn of(plane: Vec4) -> Self {
        Self {
            x: Vec4::splat(plane.x),
            y: Vec4::splat(plane.y),
            z: Vec4::splat(plane.z),
            w: Vec4::splat(plane.w),
            long: Vec4::splat(plane.xyz().length()),
        }
    }

    fn reads(&self, four: &Four) -> [Vec4; 2] {
        let ahead = self.x * four.x + self.y * four.y + self.z * four.z + self.w;
        [ahead, self.long * four.radius]
    }
}

fn past_any(planes: &[Row], four: &Four) -> u32 {
    let past = |plane: &Row| {
        let [ahead, reach] = plane.reads(four);
        (ahead + reach).cmplt(Vec4::ZERO)
    };
    let any = planes.iter().map(|plane| past(plane).bitmask());
    any.fold(0, |any, past| any | past)
}

impl Face {
    fn misses(self, four: &Four) -> u32 {
        let [x, y, z] = [
            four.x - Vec4::splat(self.at.x),
            four.y - Vec4::splat(self.at.y),
            four.z - Vec4::splat(self.at.z),
        ];
        let along = self.along;
        let ahead = x * along.x + y * along.y + z * along.z;
        let [across, over, up] = [
            (x - ahead * along.x).abs(),
            (y - ahead * along.y).abs(),
            (z - ahead * along.z).abs(),
        ];
        let away = (x * x + y * y + z * z).sqrt();
        let aside = across.max(over).max(up);
        let dark = away.cmpgt(four.radius + Vec4::splat(self.radius));
        (dark | aside.cmpgt(ahead + four.radius * SQRT_2)).bitmask()
    }
}

impl Eyed {
    pub fn new(scene: &SceneUniform, balls: &[Ball]) -> Self {
        let along = -sunward(Vec4::from_array(scene.towards).truncate());
        let away = |plane: &Vec4| plane.xyz().dot(along) <= 0.0;
        let (away, towards): (Vec<_>, Vec<_>) = planes(scene.view_proj).into_iter().partition(away);
        let rows = |all: Vec<Vec4>| all.into_iter().map(Row::of).collect::<Vec<_>>();
        let (away, towards) = (rows(away), rows(towards));
        let [seen, dark] = swept(balls, |_, four| {
            let dark = past_any(&away, four);
            if dark == LANES {
                return [0, dark];
            }
            [!(dark | past_any(&towards, four)) & LANES, dark]
        });
        Self { seen, dark }
    }

    /// For each cascade the balls whose shadow the eye may see in it: one that a nearer cascade holds is left out, as no pixel in its shadow looks here.
    pub fn casts(&self, scene: &SceneUniform, balls: &[Ball]) -> [Bits; CASCADES] {
        let cascades = scene.cascades.map(|map| {
            let [x, y, z, w] = [0, 1, 2, 3].map(|row| map.row(row));
            [x, y, z * 2.0 - w].map(Row::of)
        });
        swept(balls, |nth, four| {
            let mut told = [0; CASCADES];
            let mut gone = self.dark.four(nth);
            for (casts, [x, y, depth]) in told.iter_mut().zip(&cascades) {
                if gone == LANES {
                    break;
                }
                let ([x, wide], [y, tall]) = (x.reads(four), y.reads(four));
                let [z, deep] = depth.reads(four);
                let (x, y, z) = (x.abs(), y.abs(), z.abs());
                let out = (x - wide).max(y - tall).max(z - deep).cmpgt(Vec4::ONE);
                let within = (x + wide).max(y + tall).cmplt(Vec4::splat(HELD));
                let within = within & (z + deep).cmplt(Vec4::ONE);
                *casts = !(gone | out.bitmask()) & LANES;
                gone |= within.bitmask();
            }
            told
        })
    }
}

impl Sight {
    pub fn through(matrix: Mat4) -> Self {
        Self::Through(planes(matrix).map(Row::of).to_vec())
    }

    /// The balls it may see.
    pub fn sees(&self, balls: &[Ball]) -> Bits {
        let [seen] = match self {
            Self::Face(face) => swept(balls, |_, four| [!face.misses(four) & LANES]),
            Self::Through(planes) => swept(balls, |_, four| [!past_any(planes, four) & LANES]),
        };
        seen
    }
}

#[cfg(test)]
mod tests;

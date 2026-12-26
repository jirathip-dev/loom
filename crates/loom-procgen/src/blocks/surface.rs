use glam::{IVec3, Vec3};

use super::{Blocks, Spot, patch::Patch, point::Point, ray::single};
use crate::mesh::MeshData;

const MARGIN: i32 = 2;

const STEPS_A_STRIP: f32 = 32.0;

const RIM_STRIPS: u8 = 2;

/// The way a block's face looks, and the ways its two sides run.
#[derive(Clone, Copy)]
pub struct Face {
    pub out: IVec3,
    pub across: IVec3,
    pub up: IVec3,
}

const fn face(out: IVec3, across: IVec3, up: IVec3) -> Face {
    Face { out, across, up }
}

const FACES: [Face; 6] = [
    face(IVec3::X, IVec3::Y, IVec3::Z),
    face(IVec3::NEG_X, IVec3::Z, IVec3::Y),
    face(IVec3::Y, IVec3::Z, IVec3::X),
    face(IVec3::NEG_Y, IVec3::X, IVec3::Z),
    face(IVec3::Z, IVec3::X, IVec3::Y),
    face(IVec3::NEG_Z, IVec3::Y, IVec3::X),
];

#[derive(Clone, Copy, Default)]
struct Strips {
    inside: u8,
    rim: u8,
}

/// The blocks of one piece and those round it, meshed face by face. A corner of a face slides onto the surface by a rule that reads only where it starts, so faces and pieces that share it agree.
pub struct Surface {
    pub blocks: Blocks,
    low: IVec3,
    count: IVec3,
    solid: Vec<bool>,
    strips: [Vec<Strips>; 3],
}

fn strips(blocks: Blocks, line: i32) -> Strips {
    let width = blocks.width();
    let far = single((f64::from(line.unsigned_abs()) + 1.0) * f64::from(width));
    let step = (far.next_up() - far) / width;
    let holds = |strips: &u8| blocks.softness() / f32::from(*strips) >= STEPS_A_STRIP * step;
    let most = |asked| (1..=asked).rev().find(holds).unwrap_or(0);
    Strips {
        inside: most(blocks.strips.clamp(1, 4)),
        rim: most(RIM_STRIPS),
    }
}

fn boxed(count: IVec3) -> impl Iterator<Item = IVec3> {
    (0..count.y).flat_map(move |y| {
        (0..count.z).flat_map(move |z| (0..count.x).map(move |x| IVec3::new(x, y, z)))
    })
}

impl Surface {
    pub fn new(blocks: Blocks, low: IVec3, count: [u16; 3], solid: impl Fn(IVec3) -> bool) -> Self {
        let count = IVec3::from(count.map(i32::from));
        let around = if count.min_element() > 0 {
            count + 2 * MARGIN
        } else {
            IVec3::ZERO
        };
        let held = |at| low.checked_add(at - MARGIN).is_some_and(&solid);
        let solid = boxed(around).map(held).collect();
        Self {
            blocks,
            low,
            count,
            solid,
            strips: [(low.x, count.x), (low.y, count.y), (low.z, count.z)].map(|(low, count)| {
                let lines = (0..=count).map(|line| low.saturating_add(line));
                lines.map(|line| strips(blocks, line)).collect()
            }),
        }
    }

    pub fn mesh(&self, paint: impl Fn(&Spot) -> [u8; 4]) -> MeshData {
        let mut mesh = MeshData::default();
        if self.solid.is_empty() {
            return mesh;
        }
        for block in boxed(self.count) {
            for side in FACES {
                if self.shows(block, side) {
                    let mut patch = Patch {
                        surface: self,
                        mesh: &mut mesh,
                        paint: &paint,
                        block,
                        side,
                        made: Vec::new(),
                    };
                    patch.cover();
                }
            }
        }
        mesh
    }

    fn solid(&self, block: IVec3) -> bool {
        let at = (block + MARGIN).to_array().map(i64::from);
        let around = (self.count + 2 * MARGIN).to_array().map(i64::from);
        let index = at[0] + around[0] * (at[2] + around[2] * at[1]);
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.solid.get(index).copied().unwrap_or(false)
    }

    fn shows(&self, block: IVec3, side: Face) -> bool {
        self.solid(block) && !self.solid(block + side.out)
    }

    /// Whether a face and the eight round it lie in one plane.
    pub fn flat(&self, block: IVec3, side: Face) -> bool {
        (-1..=1).all(|i| (-1..=1).all(|j| self.shows(block + side.across * i + side.up * j, side)))
    }

    fn strips(&self, line: IVec3) -> [Strips; 3] {
        let [x, y, z] = &self.strips;
        [(x, line.x), (y, line.y), (z, line.z)].map(|(strips, line)| {
            let held = usize::try_from(line).ok().and_then(|line| strips.get(line));
            held.copied().unwrap_or_default()
        })
    }

    /// Whether the surface round a grid point keeps its square shape.
    pub fn square(&self, at: IVec3) -> bool {
        self.strips(at).iter().any(|strips| strips.rim == 0)
    }

    /// Whether the side from one grid point to the next keeps its square shape, so it needs no corner between them.
    pub fn straight(&self, from: IVec3, along: IVec3) -> bool {
        self.square(from) && self.square(from + along)
    }

    /// Where a block's face has corners, from 0 to 1 along it.
    pub fn lines(&self, block: IVec3, along: IVec3, rim: bool) -> Vec<f32> {
        let soft = self.blocks.softness();
        let near = |line: IVec3| {
            let strips = self.strips(line);
            let strips = strips.map(|strips| if rim { strips.rim } else { strips.inside });
            let ways = IVec3::from(strips.map(i32::from));
            let strips = u8::try_from(ways.dot(along)).unwrap_or(0);
            (0..=strips).map(move |i| soft * f32::from(i) / f32::from(strips.max(1)))
        };
        let far = near(block + along).rev().map(|at| 1.0 - at);
        near(block).chain(far).collect()
    }

    /// Whether a side from a grid point on, `along` one axis, lies on the outside of the piece.
    pub fn on_rim(&self, from: IVec3, along: IVec3) -> bool {
        let ends = from.cmpeq(IVec3::ZERO) | from.cmpeq(self.count);
        (ends & along.cmpeq(IVec3::ZERO)).any()
    }

    /// Where a block of the piece lies in the world.
    pub const fn place(&self, block: IVec3) -> IVec3 {
        self.low.saturating_add(block)
    }

    /// Where a place beside a grid point, measured from it in blocks, lies in the world in metres. Only the end is rounded, so it is the nearest an `f32` can hold.
    pub fn world(&self, point: IVec3, beside: Vec3) -> Vec3 {
        let width = f64::from(self.blocks.width());
        let on = |line: i32, beside: f32| single((f64::from(line) + f64::from(beside)) * width);
        let point = self.place(point);
        Vec3::new(
            on(point.x, beside.x),
            on(point.y, beside.y),
            on(point.z, beside.z),
        )
    }

    /// The point at a block's low corner.
    pub fn point(&self, at: IVec3) -> Point {
        let cells = (0..8_u8).filter(|cell| {
            let on = [cell & 1, cell >> 1 & 1, cell >> 2].map(i32::from);
            self.solid(at - 1 + IVec3::from(on))
        });
        Point {
            cells: cells.fold(0, |cells, cell| cells | 1 << cell),
            soft: self.blocks.softness(),
        }
    }
}

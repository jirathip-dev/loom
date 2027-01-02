use super::walk::{Joint, covers, joints};
use crate::drops::{Tree, front, near, off, upright};
use crate::ground::Height;
use crate::soft::Mould;
use crate::turn::Turn;
use crate::{Part, Piece, Shape, Soft, Thing, World};
use glam::{Vec2, Vec3, Vec3Swizzles};

/// How deep in another part a place may lie and still be on the outside.
pub const SUNK: f32 = 1e-4;
const SQUARE: f32 = 0.9;
const HAIR: f32 = 1e-6;
const MARK: [u64; 2] = [0xcbf2_9ce4_8422_2325, 0x0100_0000_01b3];

/// A place on the outside of a thing in its own space at rest, and the way out there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub out: Vec3,
}

/// Which of its own axes a thing faces along, and which square of the grid across that axis.
pub type Column = (u8, [u32; 2]);

/// The outside of a thing at rest.
#[derive(Clone, Debug)]
pub enum Form {
    Ground,
    Parts(Vec<Part>),
    Faces {
        faces: Vec<[Vec3; 3]>,
        joints: Vec<[Joint; 3]>,
        tree: Tree,
        sheet: bool,
    },
}

/// What a form is made from: it is the same as long as this is.
#[derive(Clone, Debug, PartialEq)]
pub enum Cast {
    Ground,
    Hard(Vec<Part>, Vec3),
    Soft(Mould, Vec3),
}

impl Cast {
    /// None if there is no such thing.
    pub fn of(on: Option<Thing>, world: &World) -> Option<Self> {
        Some(match on {
            None => Self::Ground,
            Some(Thing::Piece(id)) => {
                let Piece { parts, middle, .. } = world.piece(id)?;
                Self::Hard(parts.clone(), *middle)
            }
            Some(Thing::Soft(id)) => {
                let soft = world.soft(id)?;
                Self::Soft(soft.mould(), soft.origin())
            }
        })
    }
}

fn split(axis: u8, of: Vec3) -> (f32, Vec2) {
    match axis {
        0 => (of.x, of.yz()),
        1 => (of.y, of.zx()),
        _ => (of.z, of.xy()),
    }
}

fn join(axis: u8, deep: f32, aside: Vec2) -> Vec3 {
    match axis {
        0 => Vec3::new(deep, aside.x, aside.y),
        1 => Vec3::new(aside.y, deep, aside.x),
        _ => Vec3::new(aside.x, aside.y, deep),
    }
}

impl Spot {
    fn axis(&self) -> u8 {
        let [x, y, z] = self.out.abs().to_array();
        if y >= x && y >= z {
            1
        } else if x >= z {
            0
        } else {
            2
        }
    }

    /// The way along the outside that goes `by` across the grid.
    pub fn along(&self, by: Vec2) -> Vec3 {
        let axis = self.axis();
        let (deep, aside) = split(axis, self.out);
        join(axis, -aside.dot(by) / deep, by)
    }

    /// How many square metres of it are over one square of the grid.
    pub fn area(&self, grain: f32) -> f32 {
        let (deep, _) = split(self.axis(), self.out);
        grain * grain / deep.abs()
    }

    fn square(&self, grain: f32) -> Vec2 {
        (split(self.axis(), self.at).1 / grain).floor() + 0.0
    }

    pub fn column(&self, grain: f32) -> Column {
        let axis = self.axis();
        let back = split(axis, self.out).0.is_sign_negative();
        let face = axis + if back { 3 } else { 0 };
        (face, self.square(grain).to_array().map(f32::to_bits))
    }

    fn middle(&self, grain: f32) -> Vec3 {
        let (_, own) = split(self.axis(), self.at);
        let middle = (self.square(grain) + 0.5) * grain;
        self.at + self.along(middle - own)
    }
}

/// How far `at` is from the outside of a part, less than nothing in it, and the way out.
pub fn deep(part: &Part, at: Vec3) -> (f32, Vec3) {
    let (far, out) = off(part.shape, part.turn.inverse().turns(at - part.at));
    (far, part.turn.turns(out))
}

fn onto(parts: &[Part], at: Vec3, reach: f32) -> Option<Spot> {
    let sides = parts.iter().map(|part| {
        let (far, out) = deep(part, at);
        let at = at - out * far;
        (far.abs(), Spot { at, out })
    });
    let sides = sides.filter(|(far, spot)| *far <= reach && covers(parts, spot).is_none());
    let nearest = sides.min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.map(|(_, spot)| spot)
}

impl Form {
    pub fn new(cast: &Cast, on: Option<Thing>, world: &World) -> Self {
        let own = |parts: &[Part], from: Vec3| {
            let moved = parts.iter().map(|part| Part {
                at: part.at + from,
                ..*part
            });
            Self::Parts(moved.collect())
        };
        match cast {
            Cast::Ground => Self::Ground,
            Cast::Hard(parts, from) => own(parts, *from),
            Cast::Soft(mould, from) if !mould.parts().is_empty() => own(mould.parts(), *from),
            Cast::Soft(_, from) => {
                let soft = on.and_then(|on| match on {
                    Thing::Soft(id) => world.soft(id),
                    Thing::Piece(_) => None,
                });
                Self::faces(soft, *from)
            }
        }
    }

    fn faces(soft: Option<&Soft>, from: Vec3) -> Self {
        let covers = soft.map_or_else(Vec::new, Soft::covers);
        let sheet = covers.iter().any(|cover| cover.thick.is_some());
        let rest = soft.map_or(&[][..], Soft::rest);
        let faces = covers.iter().flat_map(|cover| {
            let corner = |at: u32| {
                let at = usize::try_from(at).ok();
                let on = at.and_then(|at| cover.corners.get(at));
                from + on.map_or(Vec3::ZERO, |on| on.blend(rest))
            };
            cover.faces.iter().map(move |face| face.map(corner))
        });
        let faces: Vec<[Vec3; 3]> = faces.collect();
        let rooms = faces.iter().map(|face| {
            let [a, b, c] = face.map(Vec3::as_dvec3);
            [a.min(b).min(c), a.max(b).max(c)]
        });
        let tree = Tree::new(&rooms.collect::<Vec<_>>());
        let joints = joints(&faces);
        Self::Faces {
            faces,
            joints,
            tree,
            sheet,
        }
    }

    /// A number that is another for another form.
    pub fn mark(&self) -> u64 {
        let numbers: Vec<f32> = match self {
            Self::Ground => Vec::new(),
            Self::Parts(parts) => parts
                .iter()
                .flat_map(|part| {
                    let sizes = match part.shape {
                        Shape::Ball { radius } => [0.0, radius, 0.0, 0.0],
                        Shape::Capsule { half, radius } => [1.0, half, radius, 0.0],
                        Shape::Block { half } => [2.0, half.x, half.y, half.z],
                        Shape::Drum { half, radius } => [3.0, half, radius, 0.0],
                    };
                    let place = part.at.to_array().into_iter().chain(part.turn.to_array());
                    place.chain(sizes)
                })
                .collect(),
            Self::Faces { faces, .. } => faces.iter().flatten().flat_map(Vec3::to_array).collect(),
        };
        let [start, by] = MARK;
        let each = numbers.into_iter().map(|own| u64::from(own.to_bits()));
        each.fold(start, |mark, own| (mark ^ own).wrapping_mul(by))
    }

    /// The place of it nearest to `at`, no further off than `reach` and in no other part of it. The ground is asked straight over or under.
    pub fn nearest(&self, at: Vec3, reach: f32, height: Height) -> Option<Spot> {
        match self {
            Self::Ground => {
                let high = height(at.xz());
                let near = (high - at.y).abs() <= reach;
                let at = Vec3::new(at.x, high, at.z);
                let out = near.then(|| upright(height, at.as_dvec3()))??;
                Some(Spot { at, out })
            }
            Self::Parts(parts) => onto(parts, at, reach),
            Self::Faces {
                faces, tree, sheet, ..
            } => {
                let [low, high] = [at - reach, at + reach].map(Vec3::as_dvec3);
                let each = tree.within(low, high).filter_map(|own| {
                    let corners = faces.get(own)?.map(|corner| corner - at);
                    let (_, to) = near(corners);
                    let far = to.length();
                    let out = front(corners);
                    let past = far * SQUARE - HAIR - to.dot(out).abs();
                    let out = if *sheet { upper(out) } else { out };
                    let here = far <= reach && !(*sheet && past.is_sign_positive());
                    here.then_some((far, Spot { at: at + to, out }))
                });
                let nearest = each.min_by(|a, b| a.0.total_cmp(&b.0));
                nearest.map(|(_, spot)| spot)
            }
        }
    }

    /// The place at the middle of the square that `spot` is in, or `spot` if it has none there.
    pub fn centred(&self, spot: Spot, grain: f32, height: Height) -> Spot {
        let middle = self.nearest(spot.middle(grain), grain, height);
        let same = |own: &Spot| own.column(grain) == spot.column(grain);
        let joined = |own: &Spot| self.joins(&spot, own, height);
        middle.filter(same).filter(joined).unwrap_or(spot)
    }
}

/// The one of the two ways out of a cloth that goes along its axis and not against it.
pub fn upper(out: Vec3) -> Vec3 {
    let axis = Spot { at: out, out }.axis();
    let down = split(axis, out).0.is_sign_negative();
    if down { -out } else { out }
}

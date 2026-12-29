use super::floor::{self, touched, upright};
use super::form::{extent, first, off};
use super::one::Bed;
use super::path::Path;
use crate::ground::Height;
use crate::soft::Thing;
use crate::{Kind, Piece, PieceId, Shape, World};
use glam::{DVec3, Mat3, Quat, Vec3};

const STILL: f32 = 0.05;
const TURNS: u8 = 8;
const SUNK: f32 = 1e-5;
const SIDES: [Vec3; 6] = [
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Z,
    Vec3::NEG_Z,
];
const MARK: [u64; 2] = [0xcbf2_9ce4_8422_2325, 0x0100_0000_01b3];
const TRIED: f32 = 1e-3;
const ALIKE: f32 = 0.9998;
/// How far a drop may be from what it lies on and still be on it.
pub const ON: f32 = 5e-5;

struct Solid {
    id: PieceId,
    shape: Shape,
    at: DVec3,
    turn: Quat,
    low: DVec3,
    high: DVec3,
}

struct Branch {
    low: DVec3,
    high: DVec3,
    solid: Option<usize>,
    next: usize,
}

/// The outside of something: what it is, none for the ground, where, how far off that is and the way straight out.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub on: Option<Thing>,
    pub at: DVec3,
    pub off: f32,
    pub out: Vec3,
}

impl Side {
    pub const fn bed(&self) -> Bed {
        Bed {
            on: self.on,
            out: self.out,
        }
    }
}

/// Where a drop that falls first touches something: after which share of its way, where, on what, and the way out.
#[derive(Clone, Copy, Debug)]
pub struct Met {
    pub share: f32,
    pub at: DVec3,
    pub on: Option<Thing>,
    pub out: Vec3,
}

impl Met {
    pub const fn bed(&self) -> Bed {
        Bed {
            on: self.on,
            out: self.out,
        }
    }
}

/// How far a point got, and the ways out of all that stood in its way.
pub struct Gone {
    pub by: Vec3,
    pub walls: Vec<Vec3>,
}

/// All that stands still, and the ground.
pub struct Around<'a> {
    solids: Vec<Solid>,
    tree: Vec<Branch>,
    height: Height<'a>,
}

fn stands(piece: &Piece) -> bool {
    let speed = piece.velocity.length() + piece.spin.length() * piece.reach;
    piece.kind == Kind::Fixed || piece.asleep() || speed < STILL
}

fn longest(of: DVec3) -> DVec3 {
    if of.x >= of.y && of.x >= of.z {
        DVec3::X
    } else if of.y >= of.z {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

fn grow(tree: &mut Vec<Branch>, solids: &[Solid], own: &mut [usize]) {
    let bounds = own.iter().filter_map(|at| solids.get(*at));
    let start = [DVec3::INFINITY, DVec3::NEG_INFINITY];
    let [low, high] = bounds.fold(start, |[low, high], solid| {
        [low.min(solid.low), high.max(solid.high)]
    });
    let at = tree.len();
    tree.push(Branch {
        low,
        high,
        solid: own.first().copied().filter(|_| own.len() == 1),
        next: 0,
    });
    if own.len() > 1 {
        let axis = longest(high - low);
        let middle = |at: &usize| {
            let solid = solids.get(*at);
            solid.map_or(0.0, |solid| (solid.low + solid.high).dot(axis))
        };
        own.sort_by(|a, b| middle(a).total_cmp(&middle(b)).then(a.cmp(b)));
        let (one, other) = own.split_at_mut(own.len() / 2);
        grow(tree, solids, one);
        grow(tree, solids, other);
    }
    let next = tree.len();
    if let Some(branch) = tree.get_mut(at) {
        branch.next = next;
    }
}

impl Solid {
    fn new(id: PieceId, shape: Shape, at: Vec3, turn: Quat) -> Self {
        let axes = Mat3::from_quat(turn);
        let far = extent(shape, [axes.x_axis, axes.y_axis, axes.z_axis]).as_dvec3();
        let at = at.as_dvec3();
        Self {
            id,
            shape,
            at,
            turn,
            low: at - far,
            high: at + far,
        }
    }

    fn own(&self, at: DVec3) -> Vec3 {
        self.turn.inverse() * (at - self.at).as_vec3()
    }

    fn faces(&self, at: DVec3, out: Vec3) -> Option<Vec3> {
        let (_, now) = off(self.shape, self.own(at + (out * TRIED).as_dvec3()));
        let now = (self.turn * now).normalize();
        (now.dot(out) > ALIKE).then_some(now)
    }

    fn side(&self, at: DVec3) -> Side {
        let (off, out) = off(self.shape, self.own(at));
        let out = (self.turn * out).normalize();
        Side {
            on: Some(Thing::Piece(self.id)),
            at: at - (out * off).as_dvec3(),
            off,
            out,
        }
    }

    fn meets(&self, path: &Path, radius: f32) -> Option<Met> {
        let inverse = self.turn.inverse();
        let own = Path {
            from: self.own(path.from).as_dvec3(),
            first: inverse * path.first,
            bend: inverse * path.bend,
        };
        let (share, off, out) = first(self.shape, &own, radius)?;
        let out = (self.turn * out).normalize();
        Some(Met {
            share,
            at: path.at(share) - (out * off).as_dvec3(),
            on: Some(Thing::Piece(self.id)),
            out,
        })
    }

    fn end(&self, at: DVec3, way: Vec3) -> Option<Side> {
        let long = way * (self.high - self.low).as_vec3().length();
        let back = Path::straight(at + long.as_dvec3(), -long);
        let met = self.meets(&back, 0.0)?;
        Some(Side {
            on: met.on,
            at: met.at,
            off: 0.0,
            out: met.out,
        })
    }
}

impl<'a> Around<'a> {
    pub fn new(world: &World, height: Height<'a>) -> Self {
        let still = world.pieces().filter(|(_, piece)| stands(piece));
        let solids: Vec<Solid> = still
            .flat_map(|(id, piece)| {
                piece.parts.iter().map(move |part| {
                    let at = piece.at + piece.turn * part.at;
                    Solid::new(id, part.shape, at, piece.turn * part.turn)
                })
            })
            .collect();
        let mut own: Vec<usize> = (0..solids.len()).collect();
        let mut tree = Vec::with_capacity(solids.len() * 2);
        if !own.is_empty() {
            grow(&mut tree, &solids, &mut own);
        }
        Self {
            solids,
            tree,
            height,
        }
    }

    fn within(&self, low: DVec3, high: DVec3) -> impl Iterator<Item = &Solid> {
        let mut at = 0;
        std::iter::from_fn(move || {
            while let Some(branch) = self.tree.get(at) {
                let meets = branch.low.cmple(high).all() && branch.high.cmpge(low).all();
                at = if meets { at + 1 } else { branch.next };
                if let Some(solid) = branch.solid.filter(|_| meets) {
                    return self.solids.get(solid);
                }
            }
            None
        })
    }

    /// A number that changes if any of what stands here does, but for the ground.
    pub fn mark(&self) -> u64 {
        let each = self.solids.iter().flat_map(|solid| {
            let ends = [solid.low, solid.high].map(|end| end.to_array());
            let ends = ends.into_iter().flatten().map(f64::to_bits);
            let turn = solid.turn.to_array().map(f32::to_bits);
            let id = [solid.id.slot, solid.id.born];
            ends.chain(id.into_iter().chain(turn).map(u64::from))
        });
        let [start, by] = MARK;
        each.fold(start, |mark, own| (mark ^ own).wrapping_mul(by))
    }

    fn solid(&self, at: DVec3, reach: f32) -> Option<Side> {
        let round = DVec3::splat(f64::from(reach));
        let sides = self.within(at - round, at + round).map(|own| own.side(at));
        let near = sides.filter(|side| side.off <= reach);
        near.min_by(|a, b| a.off.total_cmp(&b.off))
    }

    fn ground(&self, at: DVec3, reach: f32, bed: Option<&Bed>) -> Option<Side> {
        let on = None;
        let lean = bed.filter(|bed| bed.on.is_none());
        let lean = lean.map_or(Vec3::Y, |bed| bed.out);
        if let Some((place, out)) = floor::face(self.height, at, lean, reach) {
            return Some(Side {
                on,
                at: place,
                off: (at - place).as_vec3().dot(out),
                out,
            });
        }
        let before = if floor::is_wall(lean) { reach } else { 0.0 };
        let at = at + (lean * before).as_dvec3();
        let (off, out) = floor::off(self.height, at, reach)?;
        Some(Side {
            on,
            at: floor::onto(self.height, at),
            off,
            out,
        })
    }

    /// The nearest outside, no further off than `reach`. The face of a cliff is one only for what lies on it as `bed` has it.
    pub fn nearest(&self, at: DVec3, reach: f32, bed: Option<&Bed>) -> Option<Side> {
        let solid = self.solid(at, reach);
        let near = solid.map_or(reach, |side| side.off);
        let ground = self.ground(at, reach, bed);
        ground.filter(|side| side.off <= near).or(solid)
    }

    /// Lays what is at `at` on what is nearest to it, and in nothing.
    pub fn lay(&self, at: DVec3, reach: f32, bed: &Bed) -> Option<Side> {
        Some(self.clear(self.nearest(at, reach, Some(bed))?))
    }

    fn sunk(&self, at: DVec3) -> Option<Side> {
        let side = self.nearest(at, 0.0, None);
        side.filter(|side| side.off < -SUNK)
    }

    fn clear(&self, side: Side) -> Side {
        let mut now = side;
        for _ in 0..TURNS {
            let Some(deeper) = self.sunk(now.at) else {
                return now;
            };
            now = deeper;
        }
        if self.sunk(now.at).is_none() {
            return now;
        }
        self.leave(side.at).unwrap_or(now)
    }

    fn leave(&self, from: DVec3) -> Option<Side> {
        let own = self.within(from, from).flat_map(|solid| {
            let out = solid.side(from).out;
            SIDES.map(|way| solid.turn * way).into_iter().chain([out])
        });
        let ways = SIDES.into_iter().chain(own);
        let ends = ways.filter_map(|way| self.end(from, way));
        ends.min_by(|a, b| {
            let far = |side: &Side| side.at.distance_squared(from);
            far(a).total_cmp(&far(b))
        })
    }

    fn end(&self, from: DVec3, way: Vec3) -> Option<Side> {
        let mut end: Option<Side> = None;
        for _ in 0..=self.solids.len() {
            let at = end.map_or(from, |end| end.at);
            let mut around = self.within(at, at);
            if let Some(solid) = around.find(|solid| solid.side(at).off < -SUNK) {
                end = Some(solid.end(at, way)?);
            } else if self.sunk(at).is_some() {
                end = Some(self.ground(at, 0.0, None).filter(|_| way == Vec3::Y)?);
            } else {
                return end;
            }
        }
        None
    }

    /// What something that lay at `at` lies on now, if it still does: on the same thing, with much the same way out of it, and in nothing.
    pub fn holds(&self, at: DVec3, bed: &Bed) -> Option<Bed> {
        let mut out = None;
        let round = DVec3::splat(f64::from(ON));
        for solid in self.within(at - round, at + round) {
            let (deep, _) = off(solid.shape, solid.own(at));
            if deep < -ON {
                return None;
            }
            if deep <= ON && bed.on == Some(Thing::Piece(solid.id)) {
                out = out.or(solid.faces(at, bed.out));
            }
        }
        if bed.on.is_none() {
            out = floor::holds(self.height, at, bed.out, ON);
        } else if floor::over(self.height, at).is_some_and(|over| over < -ON) {
            return None;
        }
        out.map(|out| Bed { on: bed.on, out })
    }

    /// How far of the way `by` from `at` there is neither a solid nor the ground. What lies on the ground may be a trifle in it, and still gets out.
    pub fn free(&self, at: DVec3, by: Vec3) -> Vec3 {
        let path = Path::straight(at, by);
        let share = self.strikes(&path, 0.0).map_or(1.0, |met| met.share);
        let long = by.length().max(f32::MIN_POSITIVE);
        let out = if floor::within(self.height, at) {
            (floor::slack(at) / long).min(share)
        } else {
            0.0
        };
        if floor::within(self.height, path.at(out)) {
            return Vec3::ZERO;
        }
        let met = touched(
            self.height,
            path.part(out, share),
            0.0,
            floor::over(self.height, path.at(out)),
        );
        by * met.map_or(share, |met| out + (share - out) * met.share)
    }

    /// How far a point gets that is to go `by` from `from`: up to what stands in its way, and then along that.
    pub fn goes(&self, from: DVec3, by: Vec3) -> Gone {
        let mut gone = Gone {
            by: Vec3::ZERO,
            walls: Vec::new(),
        };
        let mut left = by;
        for _ in 0..TURNS {
            let path = Path::straight(from + gone.by.as_dvec3(), left);
            let Some(met) = self.meets(&path, 0.0) else {
                gone.by += left;
                break;
            };
            gone.by += left * met.share;
            left *= 1.0 - met.share;
            left -= met.out * left.dot(met.out);
            gone.walls.push(met.out);
        }
        gone
    }

    fn strikes(&self, path: &Path, radius: f32) -> Option<Met> {
        let round = DVec3::splat(f64::from(radius) * 1.01);
        let [low, high] = path.bounds();
        let near = self.within(low - round, high + round);
        let each = near.filter_map(|solid| solid.meets(path, radius));
        each.min_by(|a, b| a.share.total_cmp(&b.share))
    }

    /// What a ball touches first on its path. One whose middle is in something touches that at once.
    pub fn meets(&self, path: &Path, radius: f32) -> Option<Met> {
        let best = self.strikes(path, radius);
        let ground = self.lands(path, radius);
        let first = |met: &Met| best.is_none_or(|best| met.share < best.share);
        let met = ground.filter(first).or(best)?;
        if radius <= 0.0 {
            return Some(met);
        }
        let Met { share, at, on, out } = met;
        let off = 0.0;
        let Side { at, on, out, .. } = self.clear(Side { on, at, off, out });
        Some(Met { share, at, on, out })
    }

    fn lands(&self, path: &Path, radius: f32) -> Option<Met> {
        let over = floor::over(self.height, path.from);
        if radius > 0.0 && over.is_some_and(|over| over < 0.0) {
            return Some(Met {
                share: 0.0,
                at: floor::onto(self.height, path.from),
                on: None,
                out: upright(self.height, path.from)?,
            });
        }
        let touch = touched(self.height, *path, radius, over)?;
        Some(Met {
            share: touch.share,
            at: touch.at,
            on: None,
            out: touch.out,
        })
    }
}

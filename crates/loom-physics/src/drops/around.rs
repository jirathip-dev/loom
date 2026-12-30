use super::before::Before;
use super::floor::{self, lands, touched};
use super::form::{extent, first, off};
use super::motion::Motion;
use super::one::{Bed, Side};
use super::path::{Flight, Path};
use super::run::{Ride, Rider};
use super::shell::{NEARBY, Shell};
use super::swept::{Look, swept};
use super::tree::{Room, Tree, both};
use crate::ground::Height;
use crate::soft::Thing;
use crate::{Part, Piece, PieceId, Shape, World};
use glam::{DVec3, Mat3, Quat, Vec3};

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
const NEAR: f32 = 1e-6;
const ROUNDING: f32 = 2e-7;
const ALIKE: f32 = 0.9998;
/// How far a drop may be from what it lies on and still be on it.
pub const ON: f32 = 5e-5;

#[derive(Clone, Copy)]
struct Solid {
    id: PieceId,
    shape: Shape,
    at: DVec3,
    turn: Quat,
    room: Room,
    goes: Option<usize>,
}

type Way = (Motion, Part);

/// Where a drop that falls first touches something: after which share of its way, where, on what, and the way out.
#[derive(Clone, Copy, Debug)]
pub struct Met {
    pub share: f32,
    pub at: DVec3,
    pub on: Option<Thing>,
    pub out: Vec3,
    /// How fast the place it touches goes, in metres a second.
    pub speed: Vec3,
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

/// All that a drop may meet in a tick, and the ground.
pub struct Around<'a> {
    solids: Vec<Solid>,
    ways: Vec<Way>,
    shells: Vec<&'a Shell>,
    tree: Tree,
    height: Height<'a>,
    dt: f32,
    /// Whether anything of it moves.
    pub moves: bool,
}

/// How all of it is after a share of the tick.
#[derive(Clone, Copy)]
pub struct View<'a> {
    around: &'a Around<'a>,
    when: f32,
}

impl Solid {
    fn new(id: PieceId, piece: &Piece, part: &Part, way: Option<(usize, Motion)>) -> Self {
        let at = piece.at + piece.turn * part.at;
        let turn = piece.turn * part.turn;
        let axes = Mat3::from_quat(turn);
        let far = extent(part.shape, [axes.x_axis, axes.y_axis, axes.z_axis]).as_dvec3();
        let at = at.as_dvec3();
        let room = way.map_or([at - far, at + far], |(_, goes)| {
            let far = DVec3::splat(f64::from(piece.reach) * 1.01);
            let [from, to] = [0.0, 1.0].map(|when| goes.at(when).0);
            both([from - far, from + far], [to - far, to + far])
        });
        Self {
            id,
            shape: part.shape,
            at,
            turn,
            room,
            goes: way.map(|(at, _)| at),
        }
    }

    fn after(&self, (goes, part): &Way, when: f32) -> Self {
        let (at, turn) = goes.at(when);
        Self {
            at: at + (turn * part.at).as_dvec3(),
            turn: turn * part.turn,
            ..*self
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
            speed: Vec3::ZERO,
        })
    }

    fn strikes(&self, way: &Way, flight: &Flight, dt: f32) -> Option<Met> {
        let goes = &way.0;
        let [from, to] = flight.whens;
        let path = flight.path.part(0.0, flight.until);
        let when = |share: f32| from + (to - from) * share;
        let side = |share: f32| self.after(way, when(share)).side(path.at(share));
        let look = |share: f32| {
            let (side, at) = (side(share), path.at(share));
            let speed = goes.speed(at, when(share)) * (to - from);
            let past = path.speed(share) - speed;
            let bends = goes.bends((at, when(share)), past, to - from);
            Look {
                gap: side.off - flight.radius,
                out: side.out,
                speed,
                comes: [speed.dot(side.out), bends * 0.5],
            }
        };
        let far = (path.from - self.at).as_vec3().length();
        let near = NEAR + ROUNDING * far;
        let share = swept(&path, [near, flight.radius], look)?;
        let side = side(share);
        Some(Met {
            share: share * flight.until,
            at: side.at,
            on: side.on,
            out: side.out,
            speed: goes.speed(side.at, when(share)) / dt,
        })
    }

    fn end(&self, at: DVec3, way: Vec3) -> Option<Side> {
        let long = way * (self.room[1] - self.room[0]).as_vec3().length();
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
    /// The world as it is, and how it came there in the last `dt` seconds from how it was `before`.
    pub fn new(world: &World, height: Height<'a>, before: &'a Before, dt: f32) -> Self {
        let (mut solids, mut ways) = (Vec::new(), Vec::new());
        for (id, piece) in world.pieces() {
            let goes = before.motion(id, piece, dt);
            for part in &piece.parts {
                let way = goes.map(|goes| (ways.len(), goes));
                solids.push(Solid::new(id, piece, part, way));
                ways.extend(goes.map(|goes| (goes, *part)));
            }
        }
        let shells: Vec<&Shell> = before.shells().collect();
        let rooms = solids.iter().map(|own| own.room);
        let rooms: Vec<Room> = rooms.chain(shells.iter().map(|own| own.room())).collect();
        Self {
            moves: before.stirred() || !ways.is_empty(),
            solids,
            ways,
            shells,
            tree: Tree::new(&rooms),
            height,
            dt,
        }
    }

    pub const fn view(&'a self, when: f32) -> View<'a> {
        View { around: self, when }
    }

    /// A number that changes if any of what is here does, but for the ground.
    pub fn mark(&self) -> u64 {
        let solids = self.solids.iter().flat_map(|solid| {
            let ends = solid.room.map(|end| end.to_array());
            let ends = ends.into_iter().flatten().map(f64::to_bits);
            let turn = solid.turn.to_array().map(f32::to_bits);
            let id = [solid.id.slot, solid.id.born];
            ends.chain(id.into_iter().chain(turn).map(u64::from))
        });
        let shells = self.shells.iter().flat_map(|shell| shell.mark());
        let [start, by] = MARK;
        let each = solids.chain(shells.map(u64::from));
        each.fold(start, |mark, own| (mark ^ own).wrapping_mul(by))
    }

    fn minds(&self, at: usize, rider: Rider) -> bool {
        let shell = || Some((Thing::Soft(self.shell(at)?.on), self.shell(at)?.moves));
        let own = self.solids.get(at);
        let own = own.map(|own| (Thing::Piece(own.id), own.goes.is_some()));
        own.or_else(shell)
            .is_some_and(|(thing, moves)| rider.minds(thing, moves))
    }

    /// Whether anything that counts for `rider` may come into a box.
    pub fn nears(&self, [low, high]: Room, rider: Rider) -> bool {
        self.tree.within(low, high).any(|at| self.minds(at, rider))
    }

    /// What a ball touches first on its way. One whose middle is in something touches that at once.
    pub fn meets(&self, flight: &Flight, rider: Rider) -> Option<Met> {
        let Flight { path, radius, .. } = flight;
        let round = DVec3::splat(f64::from(*radius) * 1.01);
        let [low, high] = path.bounds();
        let near = self.tree.within(low - round, high + round);
        let near = near.filter(|at| self.minds(*at, rider));
        let each = near.filter_map(|at| match self.solids.get(at) {
            Some(solid) => match self.way(solid) {
                Some(way) => solid.strikes(way, flight, self.dt),
                None => solid.meets(path, *radius),
            },
            None => self.shell(at)?.strikes(flight, self.dt),
        });
        let best = each.min_by(|a, b| a.share.total_cmp(&b.share));
        let ground = rider.goes.then(|| lands(self.height, path, *radius));
        let first = |met: &Met| best.is_none_or(|best| met.share < best.share);
        let met = ground.flatten().filter(first).or(best)?;
        let [from, to] = flight.whens;
        let along = (met.share / flight.until.max(f32::MIN_POSITIVE)).min(1.0);
        let view = self.view(from + (to - from) * along);
        let Met { at, on, out, .. } = met;
        let off = 0.0;
        let side = view.clear(Side { on, at, off, out });
        let speed = if side.on == on {
            met.speed
        } else {
            view.speed(&side.bed(), side.at)
        };
        Some(Met {
            at: side.at,
            on: side.on,
            out: side.out,
            speed,
            ..met
        })
    }

    fn way(&self, solid: &Solid) -> Option<&Way> {
        self.ways.get(solid.goes?)
    }

    fn shell(&self, at: usize) -> Option<&'a Shell> {
        self.shells.get(at.checked_sub(self.solids.len())?).copied()
    }
}

impl Shell {
    fn strikes(&self, flight: &Flight, dt: f32) -> Option<Met> {
        let path = flight.path.part(0.0, flight.until);
        let (share, place) = self.meets(&path, flight.radius, flight.whens)?;
        let side = self.side(path.at(share), &place);
        Some(Met {
            share: share * flight.until,
            at: side.at,
            on: side.on,
            out: side.out,
            speed: self.speed(&place) / dt,
        })
    }
}

impl Shell {
    fn leaves(&self, at: DVec3, way: Vec3, when: f32) -> Option<Side> {
        self.nearest(at, at, when, -SUNK)?;
        let [low, high] = self.room();
        let long = way * (high - low).as_vec3().length();
        let back = Path::straight(at + long.as_dvec3(), -long);
        let (share, place) = self.meets(&back, 0.0, [when; 2])?;
        Some(self.side(back.at(share), &place))
    }
}

impl<'a> View<'a> {
    fn solids(&self, low: DVec3, high: DVec3) -> impl Iterator<Item = Solid> {
        let near = self.around.tree.within(low, high);
        let near = near.filter_map(|at| self.around.solids.get(at));
        near.map(|solid| {
            let way = self.around.way(solid);
            way.map_or(*solid, |way| solid.after(way, self.when))
        })
    }

    fn shells(&self, low: DVec3, high: DVec3) -> impl Iterator<Item = &'a Shell> {
        let any = !self.around.shells.is_empty();
        let near = any.then(|| self.around.tree.within(low, high));
        near.into_iter()
            .flatten()
            .filter_map(|at| self.around.shell(at))
    }

    fn shell(&self, at: DVec3, eye: DVec3, reach: f32) -> Option<Side> {
        let round = DVec3::splat(f64::from(reach));
        let sides = self.shells(at - round, at + round).filter_map(|shell| {
            let place = shell.nearest(at, eye, self.when, reach)?;
            Some(shell.side(at, &place))
        });
        sides.min_by(|a, b| a.off.total_cmp(&b.off))
    }

    fn solid(&self, at: DVec3, reach: f32) -> Option<Side> {
        let round = DVec3::splat(f64::from(reach));
        let sides = self.solids(at - round, at + round).map(|own| own.side(at));
        let near = sides.filter(|side| side.off <= reach);
        near.min_by(|a, b| a.off.total_cmp(&b.off))
    }

    fn ground(&self, at: DVec3, reach: f32, bed: Option<&Bed>) -> Option<Side> {
        let on = None;
        let lean = bed.filter(|bed| bed.on.is_none());
        let lean = lean.map_or(Vec3::Y, |bed| bed.out);
        if let Some((place, out)) = floor::face(self.around.height, at, lean, reach) {
            return Some(Side {
                on,
                at: place,
                off: (at - place).as_vec3().dot(out),
                out,
            });
        }
        let before = if floor::is_wall(lean) { reach } else { 0.0 };
        let at = at + (lean * before).as_dvec3();
        let (off, out) = floor::off(self.around.height, at, reach)?;
        Some(Side {
            on,
            at: floor::onto(self.around.height, at),
            off,
            out,
        })
    }

    /// The nearest outside, no further off than `reach`. The face of a cliff is one only for what lies on it as `bed` has it, and of a sheet it is the side that `eye` is on.
    pub fn nearest(&self, at: DVec3, eye: DVec3, reach: f32, bed: Option<&Bed>) -> Option<Side> {
        let hard = self.solid(at, reach);
        let near = hard.map_or(reach, |side| side.off);
        let soft = self.shell(at, eye, reach);
        let near = soft.map_or(near, |side| side.off.min(near));
        let soft = soft.filter(|side| side.off <= near);
        let ground = self.ground(at, reach, bed);
        ground.filter(|side| side.off <= near).or(soft).or(hard)
    }

    /// Lays what is at `at` on what is nearest to it, and in nothing. It was at `eye` before, off all that is there.
    pub fn lay(&self, at: DVec3, eye: DVec3, reach: f32, bed: &Bed) -> Option<Side> {
        Some(self.clear(self.nearest(at, eye, reach, Some(bed))?))
    }

    fn sunk(&self, at: DVec3) -> Option<Side> {
        let side = self.nearest(at, at, 0.0, None);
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
        let own = self.solids(from, from).flat_map(|solid| {
            let out = solid.side(from).out;
            SIDES.map(|way| solid.turn * way).into_iter().chain([out])
        });
        let soft = self.shells(from, from);
        let soft = soft.filter_map(|own| Some(own.nearest(from, from, self.when, 0.0)?.out));
        let ways = SIDES.into_iter().chain(own).chain(soft);
        let ends = ways.filter_map(|way| self.end(from, way));
        ends.min_by(|a, b| {
            let far = |side: &Side| side.at.distance_squared(from);
            far(a).total_cmp(&far(b))
        })
    }

    fn end(&self, from: DVec3, way: Vec3) -> Option<Side> {
        let mut end: Option<Side> = None;
        for _ in 0..=self.around.solids.len() + self.around.shells.len() {
            let at = end.map_or(from, |end| end.at);
            let mut around = self.solids(at, at);
            let soft = || {
                self.shells(at, at)
                    .find_map(|own| own.leaves(at, way, self.when))
            };
            if let Some(solid) = around.find(|solid| solid.side(at).off < -SUNK) {
                end = Some(solid.end(at, way)?);
            } else if let Some(side) = soft() {
                end = Some(side);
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
        for solid in self.solids(at - round, at + round) {
            let (deep, _) = off(solid.shape, solid.own(at));
            if deep < -ON {
                return None;
            }
            if deep <= ON && bed.on == Some(Thing::Piece(solid.id)) {
                out = out.or(solid.faces(at, bed.out));
            }
        }
        let eye = at + (bed.out * TRIED).as_dvec3();
        for shell in self.shells(at - round, at + round) {
            let Some(place) = shell.nearest(at, eye, self.when, ON) else {
                continue;
            };
            if place.off < -ON {
                return None;
            }
            if bed.on == Some(Thing::Soft(shell.on)) && place.out.dot(bed.out) > 0.0 {
                out = out.or(Some(place.out));
            }
        }
        if bed.on.is_none() {
            out = floor::holds(self.around.height, at, bed.out, ON);
        } else if floor::over(self.around.height, at).is_some_and(|over| over < -ON) {
            return None;
        }
        out.map(|out| Bed { on: bed.on, out })
    }

    /// How far of the way `by` from `at` there is neither a solid nor the ground. What lies on the ground may be a trifle in it, and still gets out.
    pub fn free(&self, at: DVec3, by: Vec3) -> Vec3 {
        let path = Path::straight(at, by);
        let share = self.strikes(&path).map_or(1.0, |met| met.0);
        let long = by.length().max(f32::MIN_POSITIVE);
        let out = if floor::within(self.around.height, at) {
            (floor::slack(at) / long).min(share)
        } else {
            0.0
        };
        if floor::within(self.around.height, path.at(out)) {
            return Vec3::ZERO;
        }
        let met = touched(
            self.around.height,
            path.part(out, share),
            0.0,
            floor::over(self.around.height, path.at(out)),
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
            let Some((share, out)) = self.stops(&path) else {
                gone.by += left;
                break;
            };
            gone.by += left * share;
            left *= 1.0 - share;
            left -= out * left.dot(out);
            gone.walls.push(out);
        }
        gone
    }

    fn strikes(&self, path: &Path) -> Option<(f32, Vec3)> {
        let [low, high] = path.bounds();
        let hard = self.solids(low, high).filter_map(|solid| {
            let met = solid.meets(path, 0.0)?;
            Some((met.share, met.out))
        });
        let soft = self.shells(low, high).filter_map(|shell| {
            let (share, place) = shell.meets(path, 0.0, [self.when; 2])?;
            Some((share, place.out))
        });
        hard.chain(soft).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Whether there is nothing on the straight way of a point.
    pub fn is_open(&self, from: DVec3, to: DVec3) -> bool {
        let path = Path::straight(from, (to - from).as_vec3());
        self.stops(&path).is_none()
    }

    fn stops(&self, path: &Path) -> Option<(f32, Vec3)> {
        let best = self.strikes(path);
        let ground = lands(self.around.height, path, 0.0);
        let ground = ground.map(|met| (met.share, met.out));
        let first = |met: &(f32, Vec3)| best.is_none_or(|best| met.0 < best.0);
        ground.filter(first).or(best)
    }

    /// What moves under something that lies at `at`, if it does.
    pub fn under(&self, bed: &Bed, at: DVec3) -> Option<Ride<'a>> {
        let on = bed.on.filter(|_| self.around.moves)?;
        let round = DVec3::splat(f64::from(NEARBY));
        let mut near = self.around.tree.within(at - round, at + round);
        near.find_map(|own| {
            if let Some(solid) = self.around.solids.get(own) {
                let on = on == Thing::Piece(solid.id);
                return on.then_some(Ride::Hard(self.around.way(solid)?.0));
            }
            let shell = self.around.shell(own)?;
            let on = on == Thing::Soft(shell.on) && shell.moves;
            let place = on.then(|| shell.lies(at, bed.out, self.when))??;
            Some(Ride::Soft(shell, place))
        })
    }

    /// How fast the place at `at` of what `bed` is on goes, in metres a second.
    pub fn speed(&self, bed: &Bed, at: DVec3) -> Vec3 {
        let ride = self.under(bed, at);
        ride.map_or(Vec3::ZERO, |ride| ride.goes(at, self.when)[0]) / self.around.dt
    }

    /// How many seconds of the tick are left.
    pub fn left(&self) -> f32 {
        self.around.dt * (1.0 - self.when)
    }
}

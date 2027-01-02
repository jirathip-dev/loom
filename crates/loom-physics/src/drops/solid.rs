use super::around::Met;
use super::form::{extent, first, off};
use super::motion::Motion;
use super::one::Side;
use super::path::{Flight, Path};
use super::swept::{Look, swept};
use super::tree::{Room, both};
use crate::soft::Thing;
use crate::turn::Turn;
use crate::{Part, Piece, PieceId, Shape};
use glam::{DVec3, Mat3, Quat, Vec3};

const TRIED: f32 = 1e-3;
const NEAR: f32 = 1e-6;
const ROUNDING: f32 = 2e-7;
const ALIKE: f32 = 0.9998;

/// One part of a hard thing where it is at some time of a tick.
#[derive(Clone, Copy)]
pub struct Solid {
    pub id: PieceId,
    pub shape: Shape,
    pub at: DVec3,
    pub turn: Quat,
    pub room: Room,
    pub goes: Option<usize>,
}

/// How a hard thing goes in a tick, and one of its parts.
pub type Way = (Motion, Part);

impl Solid {
    pub fn new(id: PieceId, piece: &Piece, part: &Part, way: Option<(usize, Motion)>) -> Self {
        let at = piece.at + piece.turn.turns(part.at);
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

    pub fn after(&self, (goes, part): &Way, when: f32) -> Self {
        let (at, turn) = goes.at(when);
        Self {
            at: at + turn.turns(part.at).as_dvec3(),
            turn: turn * part.turn,
            ..*self
        }
    }

    pub fn own(&self, at: DVec3) -> Vec3 {
        self.turn.inverse().turns((at - self.at).as_vec3())
    }

    pub fn faces(&self, at: DVec3, out: Vec3) -> Option<Vec3> {
        let (_, now) = off(self.shape, self.own(at + (out * TRIED).as_dvec3()));
        let now = self.turn.turns(now).normalize();
        (now.dot(out) > ALIKE).then_some(now)
    }

    pub fn side(&self, at: DVec3) -> Side {
        let (off, out) = off(self.shape, self.own(at));
        let out = self.turn.turns(out).normalize();
        Side {
            on: Some(Thing::Piece(self.id)),
            at: at - (out * off).as_dvec3(),
            off,
            out,
        }
    }

    pub fn meets(&self, path: &Path, radius: f32) -> Option<Met> {
        let inverse = self.turn.inverse();
        let own = Path {
            from: self.own(path.from).as_dvec3(),
            first: inverse.turns(path.first),
            bend: inverse.turns(path.bend),
        };
        let (share, off, out) = first(self.shape, &own, radius)?;
        let out = self.turn.turns(out).normalize();
        Some(Met {
            share,
            at: path.at(share) - (out * off).as_dvec3(),
            on: Some(Thing::Piece(self.id)),
            out,
            speed: Vec3::ZERO,
        })
    }

    pub fn strikes(&self, way: &Way, flight: &Flight, dt: f32) -> Option<Met> {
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

    pub fn end(&self, at: DVec3, way: Vec3) -> Option<Side> {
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

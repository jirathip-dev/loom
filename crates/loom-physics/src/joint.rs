use crate::shape::{FIRMEST, FURTHEST, at_most, finite_or};
use crate::solve::Pace;
use crate::turn::Turn;
use crate::world::{awake, index, number};
use crate::{PieceId, World};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f32::consts::PI;

const QUICKEST: f32 = 1e4;

/// Names one joint of one world; it names nothing once the joint is gone or broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct JointId {
    slot: u32,
    born: u32,
}

/// How two pieces are held together. Angles are radians away from how the pieces stood when joined, at most half a turn either way. The `twist` of a limb that leans past 2.5 is held less and less, and past 2.9 not at all.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Hold {
    Rope {
        length: f32,
    },
    Ball {
        swing: f32,
        twist: f32,
        stiffness: f32,
    },
    Hinge {
        limits: Option<[f32; 2]>,
        speed: f32,
        torque: f32,
    },
    Weld,
}

impl Hold {
    fn sound(self) -> Self {
        let angle = |of: f32| finite_or(of, PI).clamp(0.0, PI);
        let force = |of: f32| finite_or(of, 0.0).clamp(0.0, FIRMEST);
        match self {
            Self::Rope { length } => Self::Rope {
                length: force(length).min(4.0 * FURTHEST),
            },
            Self::Ball {
                swing,
                twist,
                stiffness,
            } => Self::Ball {
                swing: angle(swing),
                twist: angle(twist),
                stiffness: force(stiffness),
            },
            Self::Hinge {
                limits,
                speed,
                torque,
            } => Self::Hinge {
                limits: limits.map(|[low, high]| {
                    let [low, high] = [finite_or(low, -PI), finite_or(high, PI)];
                    [low.min(high).max(-PI), high.max(low).min(PI)]
                }),
                speed: finite_or(speed, 0.0).clamp(-QUICKEST, QUICKEST),
                torque: force(torque),
            },
            Self::Weld => Self::Weld,
        }
    }
}

/// The impulses that held two pieces together in the last part of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Load {
    pub pulled: Vec3,
    pub turned: Vec3,
    pub driven: Vec3,
    pub stopped: [f32; 3],
}

impl Load {
    pub fn each(&self) -> [Vec3; 4] {
        [self.pulled, self.turned, self.driven, self.stopped.into()]
    }
}

/// What holds two pieces together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub hold: Hold,
    /// The pull in newtons that breaks it; none does unless given. A jolt pulls as hard as its push spread over the step.
    pub strength: Option<f32>,
    /// Whether the two pieces still push each other away: from the start only what a `Hold::Rope` ties, since the rest hold pieces that overlap.
    pub touch: bool,
    pub(crate) pieces: [PieceId; 2],
    pub(crate) at: [Vec3; 2],
    pub(crate) frames: [Quat; 2],
    pub(crate) load: Load,
    pub(crate) bore: [Option<Vec3>; 4],
    pub(crate) pace: Pace,
    pub(crate) angle: Option<f32>,
    #[serde(skip)]
    pub(crate) borne: f32,
}

impl Joint {
    #[must_use]
    pub const fn pieces(&self) -> [PieceId; 2] {
        self.pieces
    }

    pub(crate) fn pair(&self) -> [usize; 2] {
        self.pieces.map(|id| index(id.slot))
    }

    pub(crate) fn sane(&mut self) {
        self.hold = self.hold.sound();
        self.strength = self.strength.filter(|strength| strength.is_finite());
    }

    pub(crate) fn forget_bad(&mut self) {
        self.angle = self.angle.filter(|angle| angle.is_finite());
        let bore = self.bore.iter().flatten();
        if !self.load.each().iter().chain(bore).all(|v| v.is_finite()) {
            (self.load, self.bore) = (Load::default(), [None; 4]);
        }
    }

    pub(crate) fn drives(&self) -> bool {
        let Hold::Hinge { speed, torque, .. } = self.hold else {
            return false;
        };
        let [low, high, _] = self.load.stopped;
        let limit = if speed.is_sign_negative() { low } else { high };
        speed != 0.0 && torque > 0.0 && limit <= 0.0
    }

    pub(crate) fn bear(&mut self) {
        self.borne += match self.hold {
            Hold::Rope { .. } => self.load.stopped.iter().sum(),
            _ => self.load.pulled.length(),
        };
    }
}

impl World {
    /// Holds two pieces together at a point of the world, about a line `along` it: a hinge's pin, or the way a limb points. None if a piece is gone, or both are one.
    pub fn join(
        &mut self,
        pieces: [PieceId; 2],
        at: Vec3,
        along: Vec3,
        hold: Hold,
    ) -> Option<JointId> {
        self.link(pieces, [at, at], along, hold)
    }

    /// Ties a point of one piece to a point of another, both of the world, so that they come no further apart than `length`; they still push each other away.
    pub fn tie(&mut self, pieces: [PieceId; 2], ends: [Vec3; 2], length: f32) -> Option<JointId> {
        self.link(pieces, ends, Vec3::X, Hold::Rope { length })
    }

    fn link(
        &mut self,
        pieces: [PieceId; 2],
        ends: [Vec3; 2],
        along: Vec3,
        hold: Hold,
    ) -> Option<JointId> {
        let [one, other] = pieces;
        if one == other || !ends.iter().all(|end| end.is_finite()) {
            return None;
        }
        let places = [self.piece(one)?, self.piece(other)?].map(|piece| (piece.at, piece.turn));
        let line = Quat::arc(Vec3::X, along.try_normalize().unwrap_or(Vec3::X));
        let [first, second] = places.map(|(_, turn)| (turn.inverse() * line).unit());
        let end = |(at, turn): (Vec3, Quat), end: Vec3| {
            turn.inverse().turns(at_most(end - at, 4.0 * FURTHEST))
        };
        let joint = Joint {
            hold: hold.sound(),
            strength: None,
            touch: matches!(hold, Hold::Rope { .. }),
            pieces,
            at: [end(places[0], ends[0]), end(places[1], ends[1])],
            frames: [first, second],
            load: Load::default(),
            bore: [None; 4],
            pace: Pace::default(),
            angle: None,
            borne: 0.0,
        };
        self.wake(one);
        self.wake(other);
        let empty = self.joints.iter().position(Option::is_none);
        let slot = empty.unwrap_or(self.joints.len());
        if let Some(own) = self.joints.get_mut(slot) {
            *own = Some(joint);
        } else {
            self.joints.push(Some(joint));
            self.joined.push(0);
        }
        Some(JointId {
            slot: number(slot),
            born: self.joined.get(slot).copied().unwrap_or(0),
        })
    }

    /// The joint, none once it broke or either piece was taken out.
    #[must_use]
    pub fn joint(&self, id: JointId) -> Option<&Joint> {
        let slot = index(id.slot);
        (self.joined.get(slot) == Some(&id.born)).then_some(())?;
        self.joints.get(slot)?.as_ref()
    }

    /// The joint to change, its pieces awake from now on.
    pub fn joint_mut(&mut self, id: JointId) -> Option<&mut Joint> {
        for piece in self.joint(id)?.pieces {
            self.wake(piece);
        }
        self.joints.get_mut(index(id.slot))?.as_mut()
    }

    /// Lets go of what a joint held.
    pub fn unjoin(&mut self, id: JointId) -> Option<Joint> {
        self.joint(id)?;
        self.drop_joint(index(id.slot))
    }

    fn drop_joint(&mut self, slot: usize) -> Option<Joint> {
        let gone = self.joints.get_mut(slot).and_then(Option::take)?;
        for id in gone.pieces {
            self.stir(id);
        }
        if let Some(born) = self.joined.get_mut(slot) {
            *born = born.wrapping_add(1);
        }
        Some(gone)
    }

    fn drop_where(&mut self, gone: impl Fn(&Self, &Joint) -> bool) {
        for slot in 0..self.joints.len() {
            let joint = self.joints.get(slot).and_then(Option::as_ref);
            if joint.is_some_and(|joint| gone(self, joint)) {
                self.drop_joint(slot);
            }
        }
    }

    pub(crate) fn drop_joints_of(&mut self, id: PieceId) {
        self.drop_where(|_, joint| joint.pieces.contains(&id));
    }

    pub(crate) fn unburden(&mut self) {
        for joint in self.joints.iter_mut().flatten() {
            joint.borne = 0.0;
        }
    }

    pub(crate) fn snap(&mut self, dt: f32) {
        self.drop_where(|world, joint| {
            let torn = |strength: f32| joint.borne > strength * dt;
            joint.strength.is_some_and(torn) && awake(&world.pieces, joint.pair())
        });
    }

    pub(crate) fn rouse_joined(&mut self) {
        for slot in 0..self.joints.len() {
            let joint = self.joints.get_mut(slot).and_then(Option::as_mut);
            let pair = joint.map(|joint| {
                joint.sane();
                joint.pair()
            });
            if let Some(pair) = pair {
                self.rouse_pair(pair);
            }
        }
    }

    pub(crate) fn apart(&self) -> BTreeSet<[usize; 2]> {
        let held = self.joints.iter().flatten().filter(|joint| !joint.touch);
        held.map(|joint| {
            let [one, other] = joint.pair();
            [one.min(other), one.max(other)]
        })
        .collect()
    }
}

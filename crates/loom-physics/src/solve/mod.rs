mod alone;
mod bent;
mod body;
mod dab;
mod ends;
mod hold;
mod join;
mod knot;
mod lean;
mod link;
mod pace;
mod side;
mod six;
mod stitch;
mod touch;
mod woven;
mod yielding;

use crate::turn::Turn;
pub use bent::Path;
pub use dab::Live;
pub use ends::End;
pub use pace::Pace;
pub use six::{Both, Six};
pub use touch::{Touching, over};

use alone::Alone;
use bent::Bent;
use body::{Body, Stuffed};
use dab::springy;
use ends::Field;
use knot::Knot;
use touch::Spent;
use woven::Woven;
use yielding::Yielding;

use crate::shape::{at_most, held_in};
use crate::soft::Softs;
use crate::{Joint, Piece};
use glam::{Mat3, Quat, Vec3};
use std::f32::consts::TAU;

const FASTEST_TURN: f32 = 0.6;
pub const FASTEST: f32 = 200.0;

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
    pub lightness: f32,
    pub ease: Mat3,
}

const STILL: Motion = Motion {
    at: Vec3::ZERO,
    turn: Quat::IDENTITY,
    velocity: Vec3::ZERO,
    spin: Vec3::ZERO,
    lightness: 0.0,
    ease: Mat3::ZERO,
};

impl Motion {
    pub fn push(&mut self, impulse: Vec3, at: Vec3) {
        self.velocity += impulse * self.lightness;
        self.spin += self.ease * at.cross(impulse);
    }

    pub fn speed_at(&self, at: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(at)
    }

    pub fn give(&self, at: Vec3, way: Vec3) -> f32 {
        let turned = at.cross(way);
        self.lightness + turned.dot(self.ease * turned)
    }
}

pub struct Motions(Vec<Motion>);

impl Motions {
    pub fn get(&self, at: usize) -> Motion {
        self.0.get(at).copied().unwrap_or(STILL)
    }

    pub fn set(&mut self, at: usize, motion: Motion) {
        if let Some(own) = self.0.get_mut(at)
            && own.lightness > 0.0
        {
            (own.velocity, own.spin) = (motion.velocity, motion.spin);
        }
    }

    pub fn shift(&mut self, at: usize, by: Vec3) {
        if let Some(own) = self.0.get_mut(at) {
            own.at += by * own.lightness;
        }
    }

    pub fn pair(&mut self, [a, b]: [usize; 2], change: impl FnOnce(&mut Motion, &mut Motion)) {
        let (mut one, mut other) = (self.get(a), self.get(b));
        change(&mut one, &mut other);
        self.set(a, one);
        self.set(b, other);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Soft {
    pub rate: f32,
    pub mass: f32,
    pub impulse: f32,
}

impl Soft {
    pub const HARD: Self = Self {
        rate: 0.0,
        mass: 1.0,
        impulse: 0.0,
    };

    pub fn new(hertz: f32, damping: f32, h: f32) -> Self {
        let omega = TAU * hertz;
        let a = 2.0 * damping + h * omega;
        let b = h * omega * a;
        let c = 1.0 / (1.0 + b);
        Self {
            rate: omega / a,
            mass: b * c,
            impulse: c,
        }
    }
}

pub struct Step {
    pub h: f32,
    pub count: u8,
    pub gravity: Vec3,
}

impl Step {
    fn cut(&self, parts: u8) -> Self {
        Self {
            h: self.h / f32::from(parts),
            count: self.count * parts,
            gravity: self.gravity,
        }
    }

    fn dt(&self) -> f32 {
        self.h * f32::from(self.count)
    }
}

fn moved(piece: Option<&Piece>) -> Motion {
    let Some(piece) = piece.filter(|piece| !piece.asleep()) else {
        return piece.map_or(STILL, |piece| Motion {
            at: piece.at,
            turn: piece.turn,
            ..STILL
        });
    };
    Motion {
        at: piece.at,
        turn: piece.turn,
        velocity: piece.velocity,
        spin: piece.spin,
        lightness: piece.lightness(),
        ease: piece.eased(),
    }
}

fn hold_back(motion: &mut Motion, h: f32) {
    motion.velocity = at_most(motion.velocity, FASTEST);
    motion.spin = at_most(motion.spin, FASTEST_TURN / h);
}

fn fall(motion: &mut Motion, piece: &Piece, step: &Step) {
    if motion.lightness <= 0.0 {
        return;
    }
    let slowed = |drag: f32| 1.0 / (1.0 + drag * step.h);
    let speeding = step.gravity + piece.pressed * motion.lightness;
    motion.spin += motion.ease * piece.wrung * step.h;
    motion.velocity = (motion.velocity + speeding * step.h) * slowed(piece.drag);
    motion.spin *= slowed(piece.spin_drag);
    hold_back(motion, step.h);
}

fn go(motion: &mut Motion, piece: &Piece, h: f32) -> Vec3 {
    if motion.lightness > 0.0 {
        hold_back(motion, h);
    }
    motion.at += motion.velocity * h;
    let by = motion.spin * h;
    motion.turn = (Quat::from_scaled_axis(by) * motion.turn).unit();
    if motion.lightness > 0.0 {
        motion.ease = piece.eased_at(motion.turn);
    }
    by
}

fn solve(
    motions: &mut Motions,
    joints: &mut [Option<Joint>],
    touching: &mut [Touching],
    h: f32,
    biased: bool,
) {
    for joint in joints.iter_mut().flatten() {
        joint.solve(motions, h, biased);
    }
    for touch in touching {
        touch.solve(motions, h, biased);
    }
}

fn settle(piece: &mut Piece, (motion, turned): (&Motion, Vec3)) {
    piece.let_go();
    let sound = motion.at.is_finite()
        && motion.turn.is_unit()
        && motion.velocity.is_finite()
        && motion.spin.is_finite();
    if sound {
        (piece.at, piece.turn) = (held_in(motion.at), motion.turn);
        (piece.velocity, piece.spin) = (motion.velocity, motion.spin);
        piece.turned += turned;
        piece.sane();
    } else {
        (piece.velocity, piece.spin) = (Vec3::ZERO, Vec3::ZERO);
    }
}

fn bounce(touching: &mut [Touching], motions: &mut Motions, step: &Step) {
    let spent = Spent::of(touching, motions);
    for touch in touching {
        touch.remember(step);
        touch.bounce(motions, &spent);
        touch.sane();
    }
}

pub fn run(
    pieces: &mut [Option<Piece>],
    touching: &mut [Touching],
    (joints, softs): (&mut [Option<Joint>], &mut Softs),
    step: &Step,
) {
    let mut motions = Motions(pieces.iter().map(|piece| moved(piece.as_ref())).collect());
    for touch in touching.iter_mut() {
        touch.prepare(&motions, step);
    }
    for joint in joints.iter_mut().flatten() {
        joint.fit(step);
    }
    let mut yielding = Yielding::of(softs, &mut motions, step);
    let awake: Vec<bool> = pieces
        .iter()
        .map(|piece| piece.as_ref().is_some_and(|piece| !piece.asleep()))
        .collect();
    let mut turned = vec![Vec3::ZERO; pieces.len()];
    for part in 0..step.count {
        let each = || pieces.iter().zip(&awake);
        for (motion, (piece, awake)) in motions.0.iter_mut().zip(each()) {
            if let Some(piece) = piece.as_ref().filter(|_| *awake) {
                fall(motion, piece, step);
            }
        }
        yielding.fall(step, part);
        yielding.warm(&mut motions);
        for joint in joints.iter_mut().flatten() {
            joint.warm(&mut motions);
        }
        for touch in touching.iter_mut() {
            touch.warm(&mut motions);
        }
        yielding.solve(&mut motions, step, true);
        solve(&mut motions, joints, touching, step.h, true);
        let own = motions.0.iter_mut().zip(&mut turned);
        for ((motion, turned), (piece, awake)) in own.zip(each()) {
            if let Some(piece) = piece.as_ref().filter(|_| *awake) {
                *turned += go(motion, piece, step.h);
            }
        }
        yielding.go(step.h);
        for touch in touching.iter_mut() {
            touch.part(&mut motions);
        }
        yielding.solve(&mut motions, step, false);
        solve(&mut motions, joints, touching, step.h, false);
        for joint in joints.iter_mut().flatten() {
            joint.bear();
        }
        yielding.bear(&mut motions);
    }
    yielding.end(step);
    bounce(touching, &mut motions, step);
    for joint in joints.iter_mut().flatten() {
        joint.remember(step);
        joint.forget_bad();
    }
    let ends = motions.0.iter().zip(turned);
    for ((piece, end), awake) in pieces.iter_mut().zip(ends).zip(awake) {
        if let Some(piece) = piece.as_mut().filter(|_| awake) {
            settle(piece, end);
        }
    }
}

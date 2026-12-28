use super::super::uniform::SceneUniform;
use crate::Scene;
use crate::wind::Air;
use glam::Vec3;
use std::f32::consts::{PI, TAU};

const TIME_WRAP_SECS: f32 = 4096.0;
const BOX: Vec3 = Vec3::new(34.0, 18.0, 34.0);
const AHEAD: f32 = 15.0;
const FLAKE: u32 = 65_536;
const DROP_SPEED: f32 = 13.0;
const FLAKE_SPEED: f32 = 1.5;

/// A drop or a flake in the air, on a square that faces the eye: its middle, its two half sides, and its colour with how much of it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandedFall {
    pub at: [f32; 3],
    pub across: [f32; 3],
    pub along: [f32; 3],
    pub colour: [f32; 4],
    pub flake: bool,
}

struct Seen {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    middle: Vec3,
    carried: Vec3,
    turns: f32,
    lit: Vec3,
}

fn chance(own: u32, salt: u32) -> Vec3 {
    let seed = [
        own,
        own ^ 0x9e37_79b9,
        salt.wrapping_add(own.wrapping_mul(3)),
    ];
    let mix = |v: [u32; 3]| {
        let x = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        let y = v[1].wrapping_add(v[2].wrapping_mul(x));
        [x, y, v[2].wrapping_add(x.wrapping_mul(y))]
    };
    let first = seed.map(|n| n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let last = mix(mix(first).map(|n| n ^ (n >> 16)));
    let share = |n: u32| {
        let [_, low, middle, high] = n.to_le_bytes().map(f32::from);
        (high * 65_536.0 + middle * 256.0 + low) / 16_777_216.0
    };
    Vec3::from_array(last.map(share))
}

fn part(n: f32) -> f32 {
    n - n.floor()
}

fn eased(from: f32, to: f32, at: f32) -> f32 {
    super::smooth((at - from) / (to - from))
}

fn mixed(from: f32, to: f32, share: f32) -> f32 {
    from * (1.0 - share) + to * share
}

impl Seen {
    fn new(scene: &Scene, uniform: &SceneUniform) -> Self {
        let axes = scene.eye.view.transpose();
        let [right, up, back] = [axes.x_axis, axes.y_axis, axes.z_axis].map(glam::Vec4::truncate);
        let three = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
        let eye = three(uniform.eye);
        Self {
            eye,
            right,
            up,
            middle: eye - back * AHEAD,
            carried: Air::new(scene).carries(),
            turns: uniform.towards[3] / TIME_WRAP_SECS,
            lit: three(uniform.ambient)
                + three(uniform.sky) * 0.5
                + three(uniform.light) * 0.5 / PI,
        }
    }

    fn one(&self, index: u32, flake: bool) -> Option<HandedFall> {
        let (start, own) = (chance(index, 0), chance(index, 7));
        let fast = if flake { FLAKE_SPEED } else { DROP_SPEED };
        let speed = fast * mixed(0.8, 1.2, own.x);
        let rounds = (speed * TIME_WRAP_SECS / BOX.y).round_ties_even();
        let fallen = part(start.y + self.turns * rounds);
        let mut at = Vec3::new(start.x * BOX.x, -fallen * BOX.y, start.z * BOX.z);
        at += self.carried * (fallen * BOX.y / speed);
        if flake {
            let turn = |a: f32, b: f32| TAU * (a * 3.0 + fallen * (b * 4.0 + 3.0).floor());
            let swing = Vec3::new(turn(own.y, own.z).sin(), 0.0, turn(own.z, own.y).sin());
            at += swing * 0.3;
        }
        let inside = ((at - self.middle) / BOX + 0.5).map(part) - 0.5;
        let world = self.middle + inside * BOX;
        let far = world.distance(self.eye);
        let [near, whole] = if flake { [1.5, 5.0] } else { [0.6, 2.0] };
        let shown = eased(0.5, 0.42, inside.abs().max_element()) * eased(near, whole, far);
        (shown > 0.0).then(|| self.square(own, (world, far), (speed, shown), flake))
    }

    fn square(
        &self,
        own: Vec3,
        (at, far): (Vec3, f32),
        (speed, shown): (f32, f32),
        flake: bool,
    ) -> HandedFall {
        let (across, along, colour) = if flake {
            let size = mixed(0.018, 0.036, own.y);
            let colour = (self.lit * 1.25).extend(0.92 * shown);
            (self.right * size, self.up * size, colour)
        } else {
            let falls = (self.carried - Vec3::Y * speed).normalize();
            let to_eye = (self.eye - at) / far.max(1e-3);
            let side = (falls.cross(to_eye) + 1e-5).normalize() * (0.004 + 0.0006 * far);
            let colour = (self.lit * 1.1 + 0.02).extend(0.22 * shown);
            (side, falls * mixed(0.16, 0.3, own.y), colour)
        };
        HandedFall {
            at: at.to_array(),
            across: across.to_array(),
            along: along.to_array(),
            colour: colour.to_array(),
            flake,
        }
    }
}

pub(super) fn falling(scene: &Scene, uniform: &SceneUniform) -> Vec<HandedFall> {
    let [drops, flakes] = scene.weather.falling();
    if drops + flakes == 0 {
        return Vec::new();
    }
    let seen = Seen::new(scene, uniform);
    let drops = (0..drops).filter_map(|n| seen.one(n, false));
    let flakes = (0..flakes).filter_map(|n| seen.one(FLAKE + n, true));
    drops.chain(flakes).collect()
}

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Vec2, Vec3};
use loom_render::Eye;

const LOWEST: f32 = -0.45;
const HIGHEST: f32 = 1.35;
const CLOSE: f32 = 1.8;
const RISES: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const NEAR: f32 = 0.08;
const FAR: f32 = 600.0;

/// A camera behind and above a moving target. Yaw 0 looks along -z, and pitch is the angle down to the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowCamera {
    pub yaw: f32,
    pub pitch: f32,
    /// How far back the caller wants the eye, in metres.
    pub distance: f32,
    /// The vertical field of view in radians.
    pub fov: f32,
    target: Vec3,
    back: f32,
    lift: f32,
}

fn sound(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn share(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

impl FollowCamera {
    /// A camera `distance` metres behind `target`.
    #[must_use]
    pub fn new(target: Vec3, yaw: f32, distance: f32) -> Self {
        let distance = sound(distance).max(0.5);
        Self {
            yaw: sound(yaw),
            pitch: 0.35,
            distance,
            fov: FRAC_PI_4 * 1.15,
            target: if target.is_finite() {
                target
            } else {
                Vec3::ZERO
            },
            back: distance,
            lift: 0.0,
        }
    }

    /// Turns to the right by `yaw` and raises the eye by `pitch`, both in radians. The eye stops short of straight above.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + sound(yaw) + PI).rem_euclid(TAU) - PI;
        self.pitch = (self.pitch + sound(pitch)).clamp(LOWEST, HIGHEST);
    }

    /// The way ahead over the ground, x and z.
    #[must_use]
    pub fn ahead(&self) -> Vec2 {
        Vec2::new(self.yaw.sin(), -self.yaw.cos())
    }

    /// The caller's stick, x to the right and y ahead, as a direction over the ground no longer than 1.
    #[must_use]
    pub fn steer(&self, stick: Vec2) -> Vec2 {
        if !stick.is_finite() {
            return Vec2::ZERO;
        }
        let ahead = self.ahead();
        let right = Vec2::new(-ahead.y, ahead.x);
        (right * stick.x + ahead * stick.y).clamp_length_max(1.0)
    }

    /// Unit vector from the target to the eye.
    #[must_use]
    pub fn behind(&self) -> Vec3 {
        self.raised(self.lift)
    }

    fn raised(&self, by: f32) -> Vec3 {
        let pitch = (self.pitch + by).min(HIGHEST);
        let ahead = self.ahead() * pitch.cos();
        Vec3::new(-ahead.x, pitch.sin(), -ahead.y)
    }

    /// Follows `target` for `dt` seconds. `clear` tells how many metres are free from a point along a direction, up to a length; the eye comes in at once and goes back slowly. Where that would bring it too close, as in a pit or with the back to a wall, it rises over the edge instead.
    pub fn follow(&mut self, target: Vec3, dt: f32, clear: impl Fn(Vec3, Vec3, f32) -> f32) {
        let dt = sound(dt).clamp(0.0, 0.25);
        if target.is_finite() {
            let flat = share(18.0, dt);
            let up = share(9.0, dt);
            let gap = target - self.target;
            self.target += gap * Vec3::new(flat, up, flat);
            let lag = self.target - target;
            self.target = target + lag.clamp_length_max(1.5);
        }
        let wanted = sound(self.distance).max(0.5);
        let free = |by: f32| {
            let free = clear(self.target, self.raised(by), wanted);
            let free = if free.is_nan() { wanted } else { free };
            free.clamp(0.35, wanted)
        };
        let enough = CLOSE.min(wanted);
        let rise = RISES.into_iter().find(|by| free(*by) >= enough);
        let rise = rise.unwrap_or(0.0);
        let rate = if rise > self.lift { 24.0 } else { 5.0 };
        let lift = self.lift + (rise - self.lift) * share(rate, dt);
        let free = free(lift);
        self.lift = lift;
        self.back = if free < self.back {
            free
        } else {
            self.back + (free - self.back) * share(4.0, dt)
        };
    }

    /// The point it looks at, a little behind the real target while that moves.
    #[must_use]
    pub const fn target(&self) -> Vec3 {
        self.target
    }

    /// How far back the eye is now.
    #[must_use]
    pub const fn back(&self) -> f32 {
        self.back
    }

    /// Where the eye is.
    #[must_use]
    pub fn at(&self) -> Vec3 {
        self.target + self.behind() * self.back
    }

    /// The eye for an image `aspect` wide to its height.
    #[must_use]
    pub fn eye(&self, aspect: f32) -> Eye {
        Eye {
            view: look_at_mat4(self.at(), self.target, Vec3::Y),
            proj: directx::perspective(self.fov, aspect, NEAR, FAR),
        }
    }
}

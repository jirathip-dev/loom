use crate::material::{finite_non_neg, finite_or_zero, finite_unit, settings};
use crate::{Instance, Scene};
use glam::{Vec2, Vec3, Vec4};
use std::f32::consts::{FRAC_PI_2, TAU};

const FASTEST: f32 = 40.0;
const BREEZE: f32 = 1.5;
const GALE: f32 = 25.0;
const ASIDE: f32 = 0.15;
const CLOCK_WRAP: f32 = 4096.0;

const GUSTS: [[f32; 4]; 3] = [
    [910.0, 0.28, 0.0, 0.55],
    [1_781.0, 0.7, 0.5, 0.3],
    [4_551.0, 2.7, -0.35, 0.15],
];

settings! {
    /// The air's one movement over the whole scene: plants lean with it, particles drift with it and water grows rough.
    pub struct Wind {
        /// The way it blows, over x and z; its length is not read.
        pub along: Vec2 = Vec2::X => heading,
        /// Metres a second, at most 40: 2 stirs leaves, 8 bends trees, 0 is still.
        pub speed: f32 = 0.0 => |speed| finite_non_neg(speed).min(FASTEST),
        /// How much of it comes and goes in waves that cross the ground, from 0, steady.
        pub gusts: f32 = 0.6 => finite_unit,
    }
}

fn heading(along: Vec2) -> Vec2 {
    let clean = Vec2::from_array(along.to_array().map(finite_or_zero));
    clean.try_normalize().unwrap_or(Vec2::X)
}

fn leans(speed: f32) -> f32 {
    speed / (BREEZE * (1.0 + speed / GALE))
}

impl Wind {
    /// How far this wind may push an instance at its strongest, in world metres one unit above its mesh's origin, and by the square of the height at any other. Its own swing by `wobble` comes on top.
    #[must_use]
    pub fn pushes(self, one: &Instance) -> f32 {
        let Self { speed, gusts, .. } = self.sanitized();
        let axes = [one.place.x_axis, one.place.y_axis, one.place.z_axis];
        let [x, y, z] = axes.map(Vec4::truncate);
        let gust = (1.0 + gusts).hypot(ASIDE * gusts);
        let skew = 1.0 + x.normalize_or_zero().dot(z.normalize_or_zero()).abs();
        one.sway.abs() * leans(speed) * gust * y.length() * skew
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Blown {
    push: [f32; 4],
    waves: [[f32; 4]; 3],
}

#[derive(Clone, Copy, Debug)]
struct Wave {
    across: Vec2,
    tight: f32,
    phase: f32,
    share: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Air {
    wind: Wind,
    waves: [Wave; 3],
}

impl Air {
    pub fn new(scene: &Scene) -> Self {
        Self::at(scene.wind, scene.time)
    }

    pub fn at(wind: Wind, time: f32) -> Self {
        let wave = |[often, tight, turn, share]: [f32; 4]| Wave {
            across: Vec2::from_angle(turn).rotate(wind.along),
            tight,
            phase: (time / CLOCK_WRAP * often).fract() * TAU,
            share,
        };
        let waves = GUSTS.map(wave);
        Self { wind, waves }
    }

    pub fn blown(&self) -> Blown {
        let Wind {
            along,
            speed,
            gusts,
        } = self.wind;
        let push = along * leans(speed);
        Blown {
            push: [push.x, push.y, gusts, ASIDE * gusts],
            waves: self.waves.map(|wave| {
                let way = wave.across * wave.tight;
                [way.x, way.y, wave.phase, wave.share]
            }),
        }
    }

    /// How hard and which way it pushes at a place, over x and z, as `blown` in the comb shader does.
    pub fn pushes(&self, at: Vec2) -> Vec2 {
        self.blows(at) * leans(self.wind.speed)
    }

    fn blows(&self, at: Vec2) -> Vec2 {
        let [much, aside] = self.gust(at);
        let along = self.wind.along;
        along * much + along.perp() * (aside * ASIDE * self.wind.gusts)
    }

    pub fn carries(&self) -> Vec3 {
        let Vec2 { x, y } = self.wind.along * self.wind.speed;
        Vec3::new(x, 0.0, y)
    }

    fn gust(&self, at: Vec2) -> [f32; 2] {
        let [long, middle, short] = self
            .waves
            .map(|own| (own.across.dot(at) * own.tight - own.phase).sin());
        let [a, b, c] = self.waves.map(|own| own.share);
        let wave = long * a + middle * b + short * c;
        [1.0 + self.wind.gusts * wave, middle * short]
    }

    pub fn bends(&self, mut one: Instance) -> Instance {
        self.bend(&mut one);
        one
    }

    pub fn bend(&self, one: &mut Instance) {
        if one.sway == 0.0 {
            return;
        }
        let swing = one.wobble.sin() * one.sway;
        if self.wind.speed <= 0.0 {
            (one.wobble, one.sway) = (FRAC_PI_2.copysign(swing), swing.abs());
            return;
        }
        let place = one.place;
        let push = self.blows(Vec2::new(place.w_axis.x, place.w_axis.z));
        let push = push * one.sway.abs() * leans(self.wind.speed);
        let push = Vec3::new(push.x, 0.0, push.y);
        let tall = place.y_axis.truncate().length();
        let own = |axis: Vec4| {
            let axis = axis.truncate();
            finite_or_zero(axis.dot(push) / axis.length_squared() * tall)
        };
        let lean = Vec2::new(swing + own(place.x_axis), own(place.z_axis));
        (one.wobble, one.sway) = (lean.x.atan2(lean.y), lean.length());
    }
}

impl Scene {
    /// Sets the wind of this frame; its gusts move with `with_time`.
    pub fn wind(&mut self, wind: Wind) {
        self.wind = wind.sanitized();
    }
}

#[cfg(test)]
mod tests;

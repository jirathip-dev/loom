#[cfg(kani)]
mod proofs;

use crate::sky::between;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI};

const HOURS: f32 = 24.0;
const NOON_HEIGHT: f32 = 1.2;
const MOON_HEIGHT: f32 = 0.95;
const LOWEST_HEIGHT: f32 = 0.15;
const HANDOVER: f32 = 0.75;
const SHORTEST: f32 = 0.01;

/// A day with a night: its colours as keys over 24 hours, blended between them, and the hours at which the sun rises and sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub keys: Vec<DayKey>,
    pub rises: f32,
    pub sets: f32,
}

/// The colours at one hour of the day, 0 to 24.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayKey {
    pub at: f32,
    pub light: [f32; 3],
    pub sky: [f32; 3],
    pub ambient: [f32; 3],
    pub horizon: [f32; 3],
    /// How thick the fog is, for `Atmosphere::fog_density`.
    pub fog: f32,
    /// How strongly the air glows around the sun, for `Atmosphere::sun_glow`.
    pub glow: f32,
    /// How far it is night, 0 to 1: how much the stars show, and the moon once the sun has set.
    pub night: f32,
}

/// What stands in the sky at one time of day: the direction towards the one light, sun or moon, and the colours.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DayNow {
    pub towards: Vec3,
    pub light: [f32; 3],
    pub sky: [f32; 3],
    pub ambient: [f32; 3],
    pub horizon: [f32; 3],
    pub fog: f32,
    pub glow: f32,
    pub night: f32,
    /// Whether the light is the moon, from the hour the sun sets to the hour it rises.
    pub moon: bool,
}

const HALF_LIGHT: [f32; 3] = [0.90, 0.68, 0.70];
const MIDNIGHT: DayKey = DayKey {
    at: 0.0,
    light: [0.52, 0.68, 1.12],
    sky: [0.030, 0.046, 0.105],
    ambient: [0.095, 0.125, 0.220],
    horizon: [0.050, 0.070, 0.130],
    fog: 0.0034,
    glow: 0.0,
    night: 1.0,
};
const STORYBOOK: [DayKey; 10] = [
    MIDNIGHT,
    DayKey {
        at: 4.75,
        ..MIDNIGHT
    },
    DayKey {
        at: 5.5,
        light: HALF_LIGHT,
        sky: [0.12, 0.15, 0.28],
        ambient: [0.12, 0.14, 0.23],
        horizon: [0.30, 0.22, 0.24],
        fog: 0.0042,
        glow: 0.5,
        night: 0.4,
    },
    DayKey {
        at: 6.25,
        light: [2.0, 1.25, 0.80],
        sky: [0.24, 0.31, 0.46],
        ambient: [0.14, 0.16, 0.22],
        horizon: [0.60, 0.44, 0.34],
        fog: 0.0046,
        glow: 0.95,
        night: 0.0,
    },
    DayKey {
        at: 8.0,
        light: [3.1, 2.40, 1.60],
        sky: [0.20, 0.39, 0.66],
        ambient: [0.16, 0.21, 0.27],
        horizon: [0.48, 0.52, 0.52],
        fog: 0.0030,
        glow: 0.85,
        night: 0.0,
    },
    DayKey {
        at: 12.0,
        light: [3.5, 2.90, 2.10],
        sky: [0.15, 0.37, 0.72],
        ambient: [0.18, 0.23, 0.29],
        horizon: [0.42, 0.53, 0.58],
        fog: 0.0022,
        glow: 0.85,
        night: 0.0,
    },
    DayKey {
        at: 16.5,
        light: [3.5, 2.60, 1.60],
        sky: [0.19, 0.37, 0.65],
        ambient: [0.17, 0.21, 0.27],
        horizon: [0.50, 0.50, 0.47],
        fog: 0.0024,
        glow: 0.85,
        night: 0.0,
    },
    DayKey {
        at: 18.25,
        light: [3.1, 1.65, 0.75],
        sky: [0.25, 0.29, 0.44],
        ambient: [0.15, 0.16, 0.23],
        horizon: [0.74, 0.42, 0.24],
        fog: 0.0030,
        glow: 1.0,
        night: 0.0,
    },
    DayKey {
        at: 19.5,
        light: HALF_LIGHT,
        sky: [0.12, 0.14, 0.28],
        ambient: [0.12, 0.13, 0.23],
        horizon: [0.38, 0.21, 0.21],
        fog: 0.0036,
        glow: 0.5,
        night: 0.4,
    },
    DayKey {
        at: 20.25,
        ..MIDNIGHT
    },
];

impl Day {
    /// A warm day from half past five to half past seven in the evening, long gold shadows at both ends and a blue night one can see by.
    #[must_use]
    pub fn storybook() -> Self {
        Self {
            keys: STORYBOOK.into(),
            rises: 5.5,
            sets: 19.5,
        }
    }

    /// The light and colours at `time` hours, which wraps. The sun lights the day and the moon the night, each from its rise in the east, and no light comes through as they change places.
    #[must_use]
    pub fn at(&self, time: f32) -> DayNow {
        let hour = time.rem_euclid(HOURS);
        let Some((from, to, t)) = between(&self.keys, |key| key.at, hour) else {
            return DayNow {
                towards: Vec3::Y,
                ..DayNow::default()
            };
        };
        let (towards, shown, moon) = self.lamp(hour);
        let part = |a: f32, b: f32| a + (b - a) * t;
        let mix = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).lerp(Vec3::from(b), t);
        DayNow {
            towards,
            light: (mix(from.light, to.light) * shown).to_array(),
            sky: mix(from.sky, to.sky).to_array(),
            ambient: mix(from.ambient, to.ambient).to_array(),
            horizon: mix(from.horizon, to.horizon).to_array(),
            fog: part(from.fog, to.fog),
            glow: part(from.glow, to.glow),
            night: part(from.night, to.night),
            moon,
        }
    }

    fn lamp(&self, hour: f32) -> (Vec3, f32, bool) {
        let day = (self.sets - self.rises).rem_euclid(HOURS).max(SHORTEST);
        let since = (hour - self.rises).rem_euclid(HOURS);
        let moon = since >= day;
        let (gone, long, top) = if moon {
            (since - day, (HOURS - day).max(SHORTEST), MOON_HEIGHT)
        } else {
            (since, day, NOON_HEIGHT)
        };
        let across = (gone / long).clamp(0.0, 1.0) * PI;
        let height = LOWEST_HEIGHT + (top - LOWEST_HEIGHT) * libm::sinf(across);
        let (turn, flat) = (FRAC_PI_2 + across, libm::cosf(height));
        let towards = Vec3::new(
            libm::sinf(turn) * flat,
            libm::sinf(height),
            libm::cosf(turn) * flat,
        );
        let near = (gone.min(long - gone) / HANDOVER).clamp(0.0, 1.0);
        (towards, near * near * (3.0 - 2.0 * near), moon)
    }
}

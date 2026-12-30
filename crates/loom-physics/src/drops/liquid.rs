use crate::shape::finite_or;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

const ROUNDER: f32 = 1.259_921;
const TALLEST: f32 = 1.5;
const FULLEST: f32 = 2.5;
const WIDEST: f32 = 0.1;
const DRAGS: f32 = 380.0;
const AIR: f32 = 0.225;
const BURSTS: f32 = 3329.0;
const SHED: f32 = 0.1;
const MOST_SHED: f32 = 0.4;

/// What drops are made of. The one it starts with is water.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Liquid {
    /// Kilograms a cubic metre.
    pub density: f32,
    /// What holds a drop together and hangs it from what is over it, in newtons a metre: 0.072 is water. More of it makes all drops larger.
    pub tension: f32,
    /// How thick it is, in pascal seconds: 0.001 is water, 0.1 oil and 10 honey.
    pub viscosity: f32,
    /// How well a drop sticks where it lies: 0 runs down the least slope, 0.3 is water on glass, 1 stays on a wall until it is large.
    pub cling: f32,
}

impl Default for Liquid {
    fn default() -> Self {
        Self {
            density: 1000.0,
            tension: 0.072,
            viscosity: 0.001,
            cling: 0.3,
        }
    }
}

pub fn volume(radius: f32) -> f32 {
    4.0 / 3.0 * PI * radius * radius * radius
}

pub fn root(of: f32, power: f32) -> f32 {
    Vec2::splat(of).powf(1.0 / power).x
}

/// A liquid as it is where gravity pulls by so much.
#[derive(Clone, Copy, Debug)]
pub struct Under {
    of: Liquid,
    length: f32,
}

impl Under {
    pub fn new(of: Liquid, gravity: f32) -> Self {
        let square = of.tension / (of.density * gravity).max(f32::MIN_POSITIVE);
        Self {
            of,
            length: square.sqrt().min(WIDEST),
        }
    }

    pub fn mass(&self, radius: f32) -> f32 {
        volume(radius) * self.of.density
    }

    /// Half as wide, and as high, as a drop of `radius` lies.
    pub fn lies(&self, radius: f32) -> [f32; 2] {
        let round = radius * ROUNDER;
        let high = round.min(self.length * TALLEST);
        [(2.0 * radius * radius * radius / high).sqrt(), high]
    }

    /// Whether a drop of `radius` takes in no more.
    pub fn is_full(&self, radius: f32) -> bool {
        self.lies(radius)[0] > self.length * FULLEST
    }

    /// The newtons that hold a drop to what it hangs from.
    pub fn holds(&self, radius: f32) -> f32 {
        PI * self.lies(radius)[0] / ROUNDER * self.of.tension
    }

    /// The speed a second that sticking takes from a drop that runs.
    pub fn sticks(&self, radius: f32) -> f32 {
        2.0 * self.lies(radius)[0] * self.of.tension * self.of.cling / self.mass(radius)
    }

    /// The share of its speed a second that a drop loses as it runs.
    pub fn slows(&self, radius: f32) -> f32 {
        DRAGS * self.of.viscosity * radius / self.mass(radius)
    }

    /// The share of its speed that the air takes for each metre.
    pub fn air(&self, radius: f32) -> f32 {
        AIR / (self.of.density * radius)
    }

    fn weber(&self, radius: f32, speed: f32) -> f32 {
        2.0 * self.of.density * speed * speed * radius / self.of.tension
    }

    /// How far a drop spreads as it lands.
    pub fn spreads(&self, radius: f32, speed: f32) -> f32 {
        radius * root(self.weber(radius, speed), 4.0).max(ROUNDER)
    }

    /// How many times as hard as it takes to burst a drop it lands, and the share it throws off.
    pub fn bursts(&self, radius: f32, speed: f32) -> Option<[f32; 2]> {
        let reynolds = 2.0 * self.of.density * speed * radius / self.of.viscosity;
        let hard = self.weber(radius, speed) * reynolds.sqrt() / BURSTS;
        (hard > 1.0).then(|| [hard, (SHED * hard).min(MOST_SHED)])
    }
}

impl Liquid {
    pub(crate) fn films(self, gravity: f32, deep: f32) -> f32 {
        let own = self.sound();
        own.density * gravity * deep * deep / (3.0 * own.viscosity)
    }

    pub(super) fn sound(self) -> Self {
        let water = Self::default();
        Self {
            density: finite_or(self.density, water.density).clamp(1.0, 1e5),
            tension: finite_or(self.tension, water.tension).clamp(1e-6, 1e3),
            viscosity: finite_or(self.viscosity, water.viscosity).clamp(1e-6, 1e6),
            cling: finite_or(self.cling, water.cling).clamp(0.0, 100.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Liquid, Under};

    #[test]
    fn a_drop_bursts_or_is_full_only_past_the_limit() {
        let [tension, viscosity] = [3329.0; 2];
        let of = Liquid {
            density: 1.0,
            tension,
            viscosity,
            cling: 1.0,
        };
        let air = Under { of, length: 0.0625 };
        for (speed, hard) in [(3329.0, None), (13316.0, Some([32.0, 0.4]))] {
            assert_eq!(air.bursts(0.5, speed), hard);
        }
        let radius = 0.104_598_9;
        let full = [radius, radius + 1e-6].map(|radius| air.is_full(radius));
        assert_eq!(
            (air.lies(radius), full),
            ([0.15625, 0.09375], [false, true])
        );
    }
}

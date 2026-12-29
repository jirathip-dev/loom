use super::clock::{SURE, Time, exact, short};
use super::one::{One, spread};
use crate::shape::{at_most, finite_or, held_in};
use crate::solve::FASTEST;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

const HEAVIEST: f32 = 1e5;
/// The smallest and the largest a drop is made.
pub const SIZES: [f32; 2] = [1e-5, 1.0];

/// Where drops keep coming from: a cloud, or a tap if it is narrow. They come evenly in time and spread evenly over it, the same ones each time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rain {
    /// Its middle, and how far it goes from there along x and z.
    pub at: Vec3,
    pub half: Vec2,
    /// How many drops a second. 0 stops it.
    pub rate: f32,
    /// The smallest and the largest radius of a drop, in metres.
    pub radius: [f32; 2],
    /// How fast a drop is as it comes. A drop of rain falls at 5 to 9 m/s once it is far below its cloud.
    pub velocity: Vec3,
    #[serde(with = "super::clock::bits")]
    owed: f64,
    count: u32,
}

impl Rain {
    #[must_use]
    pub const fn new(at: Vec3, half: Vec2, rate: f32, radius: [f32; 2]) -> Self {
        Self {
            at,
            half,
            rate,
            radius,
            velocity: Vec3::ZERO,
            owed: 0.0,
            count: 0,
        }
    }

    pub(super) fn sane(&mut self) {
        let [least, most] = SIZES;
        self.at = if self.at.is_finite() {
            held_in(self.at)
        } else {
            Vec3::ZERO
        };
        let half = held_in(self.half.extend(0.0)).truncate();
        self.half = if half.is_finite() { half } else { Vec2::ZERO };
        self.rate = finite_or(self.rate, 0.0).clamp(0.0, HEAVIEST);
        let size = |radius: f32| finite_or(radius, 0.001).clamp(least, most);
        self.radius = self.radius.map(size);
        self.velocity = at_most(self.velocity, FASTEST);
    }

    pub(super) fn pour(&mut self, time: Time) -> Vec<(One, f32)> {
        let mut new = Vec::new();
        let rate = exact(self.rate);
        let mut owed = self.owed + rate * time.h;
        self.owed += rate * (time.h - time.stop);
        while owed >= 1.0 - SURE {
            owed -= 1.0;
            let left = time.h.min((owed / rate).max(0.0));
            if short(left) < short(time.stop) {
                break;
            }
            self.owed -= 1.0;
            let [size, x, z] = spread(self.count);
            self.count = self.count.wrapping_add(1);
            let aside = (Vec2::new(x, z) * 2.0 - 1.0) * self.half;
            let at = self.at + Vec3::new(aside.x, 0.0, aside.y);
            let [small, large] = self.radius;
            let radius = small + (large - small) * size;
            new.push((
                One::new(0, at.as_dvec3(), radius, self.velocity),
                short(left),
            ));
        }
        new
    }
}

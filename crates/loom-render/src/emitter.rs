#[cfg(kani)]
mod proofs;
use crate::material::{finite_non_neg, finite_or_zero, finite_unit};
use glam::Vec3;

/// How many particles one emitter keeps alive.
pub const MAX_EMITTER_PARTICLES: u32 = 1024;
/// How many particles one frame draws, over all its emitters in the order they were added.
pub const MAX_PARTICLES: usize = 8192;

const LONGEST_LIFE: f32 = 600.0;
const BRIGHTEST: f32 = 1024.0;
const INVERSE_FACTORIALS_8_TO_2: [f32; 7] = [
    1.0 / 40_320.0,
    1.0 / 5_040.0,
    1.0 / 720.0,
    1.0 / 120.0,
    1.0 / 24.0,
    1.0 / 6.0,
    0.5,
];
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// How a particle meets what is behind it: smoke covers it, fire and magic add their light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Alpha,
    Additive,
}

/// A source of soft particles that face the eye, each a pure function of `seed` and `time`: nothing is kept between frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitter {
    pub seed: u64,
    pub at: Vec3,
    /// Seconds since the emitter started.
    pub time: f32,
    /// The time after which no particle is born; the last ones live out their lives. Only `None` never stops: a time that is not finite counts as 0.
    pub stop: Option<f32>,
    /// Every particle is born at time 0, once.
    pub burst: bool,
    /// How many live at once.
    pub count: u32,
    /// Seconds a particle lives.
    pub life: f32,
    /// The radius of the ball particles are born in.
    pub scatter: f32,
    pub velocity: Vec3,
    /// The most metres a second added to `velocity`, in a random direction.
    pub spread: f32,
    pub gravity: Vec3,
    /// The share of its speed a particle loses a second.
    pub drag: f32,
    /// Colour and opacity at birth, halfway and at death; the colour may pass 1 to glow.
    pub colour: [[f32; 4]; 3],
    /// The radius in metres at birth, halfway and at death.
    pub size: [f32; 3],
    pub blend: Blend,
    /// How far the scene's light shades the colour, from 0, its own light, to 1.
    pub lit: f32,
    /// The metres over which a particle fades into the surface behind it.
    pub soft: f32,
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            seed: 0,
            at: Vec3::ZERO,
            time: 0.0,
            stop: None,
            burst: false,
            count: 32,
            life: 1.0,
            scatter: 0.1,
            velocity: Vec3::Y,
            spread: 0.3,
            gravity: Vec3::ZERO,
            drag: 0.0,
            colour: [[1.0; 4], [1.0; 4], [1.0, 1.0, 1.0, 0.0]],
            size: [0.1; 3],
            blend: Blend::Alpha,
            lit: 0.0,
            soft: 0.25,
        }
    }
}

impl Emitter {
    /// A small fire, about a metre high.
    #[must_use]
    pub fn fire(seed: u64, at: Vec3, time: f32) -> Self {
        Self {
            seed,
            at,
            time,
            count: 48,
            life: 0.9,
            scatter: 0.18,
            velocity: Vec3::new(0.0, 1.3, 0.0),
            spread: 0.35,
            drag: 0.6,
            colour: [
                [4.0, 2.2, 0.6, 0.0],
                [3.2, 0.9, 0.12, 0.7],
                [0.7, 0.08, 0.02, 0.0],
            ],
            size: [0.2, 0.16, 0.03],
            blend: Blend::Additive,
            stop: None,
            burst: false,
            gravity: Vec3::ZERO,
            lit: 0.0,
            soft: 0.25,
        }
    }

    /// A slow grey column, lit by the scene.
    #[must_use]
    pub fn smoke(seed: u64, at: Vec3, time: f32) -> Self {
        Self {
            seed,
            at,
            time,
            count: 40,
            life: 4.0,
            scatter: 0.15,
            velocity: Vec3::new(0.0, 1.1, 0.0),
            spread: 0.25,
            drag: 0.35,
            colour: [
                [0.35, 0.33, 0.32, 0.0],
                [0.42, 0.41, 0.40, 0.35],
                [0.5, 0.5, 0.5, 0.0],
            ],
            size: [0.15, 0.5, 0.95],
            lit: 1.0,
            soft: 0.5,
            stop: None,
            burst: false,
            gravity: Vec3::ZERO,
            blend: Blend::Alpha,
        }
    }

    /// Bright motes in `colour` that drift up around `at`.
    #[must_use]
    pub fn magic(seed: u64, at: Vec3, time: f32, colour: [f32; 3]) -> Self {
        let [r, g, b] = colour;
        let glow = |strength: f32, alpha| [r * strength, g * strength, b * strength, alpha];
        Self {
            seed,
            at,
            time,
            count: 64,
            life: 1.6,
            scatter: 0.5,
            velocity: Vec3::new(0.0, 0.4, 0.0),
            spread: 0.5,
            drag: 1.2,
            colour: [glow(6.0, 0.0), glow(4.0, 1.0), glow(1.0, 0.0)],
            size: [0.02, 0.05, 0.01],
            blend: Blend::Additive,
            stop: None,
            burst: false,
            gravity: Vec3::ZERO,
            lit: 0.0,
            soft: 0.25,
        }
    }

    /// The particles alive at `time`.
    #[must_use]
    pub fn particles(&self) -> Vec<Particle> {
        self.carried(Vec3::ZERO)
    }

    pub(crate) fn carried(&self, wind: Vec3) -> Vec<Particle> {
        let count = self.count.min(MAX_EMITTER_PARTICLES);
        if !self.at.is_finite() || !self.time.is_finite() || self.time < 0.0 {
            return Vec::new();
        }
        (0..count)
            .filter_map(|index| self.particle(index, count, wind))
            .collect()
    }

    fn particle(&self, index: u32, count: u32, wind: Vec3) -> Option<Particle> {
        let life = finite_non_neg(self.life).clamp(0.01, LONGEST_LIFE);
        let first = if self.burst {
            0.0
        } else {
            life * small(index) / small(count)
        };
        let since = self.time - first;
        if since < 0.0 || (self.burst && since >= life) {
            return None;
        }
        let round = (since / life).floor();
        let born = first + round * life;
        if self.stop.is_some_and(|stop| born > finite_or_zero(stop)) {
            return None;
        }
        let age = (self.time - born).clamp(0.0, life);
        let share = age / life;
        let mut dice = Dice::new(self.seed, index, round);
        let from = self.at + dice.in_ball() * finite_non_neg(self.scatter);
        let speed = finite(self.velocity) + dice.in_ball() * finite_non_neg(self.spread);
        let drag = finite_non_neg(self.drag);
        let at = from + travelled(speed, finite(self.gravity) + wind * drag, drag, age);
        let [r, g, b, a] = over_life(self.colour, share);
        let [size] = over_life(self.size.map(|size| [size]), share);
        let (size, a) = (finite_non_neg(size), finite_unit(a));
        (at.is_finite() && size > 0.0 && a > 0.0).then(|| {
            let [r, g, b] = [r, g, b].map(|c| finite_non_neg(c).min(BRIGHTEST));
            Particle {
                at: at.to_array(),
                size,
                colour: [r, g, b, a],
                additive: if self.blend == Blend::Additive {
                    1.0
                } else {
                    0.0
                },
                lit: finite_unit(self.lit),
                soft: finite_non_neg(self.soft).max(0.001),
                pad: 0.0,
            }
        })
    }
}

/// One particle as the GPU reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Particle {
    pub at: [f32; 3],
    pub size: f32,
    pub colour: [f32; 4],
    pub additive: f32,
    pub lit: f32,
    pub soft: f32,
    pub pad: f32,
}

fn small(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

fn finite(v: Vec3) -> Vec3 {
    Vec3::from_array(v.to_array().map(finite_or_zero))
}

fn travelled(speed: Vec3, gravity: Vec3, drag: f32, age: f32) -> Vec3 {
    let slowed = (drag * age).min(f32::MAX);
    let lag = if (0.0..0.5).contains(&slowed) {
        INVERSE_FACTORIALS_8_TO_2
            .iter()
            .fold(0.0, |sum, term| term - slowed * sum)
    } else {
        (1.0 + (-slowed).exp_m1() / slowed) / slowed
    };
    speed * (age * (1.0 - slowed * lag)) + gravity * (age * age * lag)
}

fn over_life<const N: usize>([first, middle, last]: [[f32; N]; 3], share: f32) -> [f32; N] {
    let (from, to, at) = if (0.0..0.5).contains(&share) {
        (first, middle, share * 2.0)
    } else {
        (middle, last, share * 2.0 - 1.0)
    };
    let mut mixed = from;
    for (value, to) in mixed.iter_mut().zip(to) {
        *value += (to - *value) * at;
    }
    mixed
}

struct Dice(u64);

impl Dice {
    fn new(seed: u64, index: u32, round: f32) -> Self {
        let own = (u64::from(index) << 32) | u64::from(round.to_bits());
        let mut dice = Self(seed ^ own.wrapping_mul(GOLDEN));
        dice.roll();
        dice
    }

    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GOLDEN);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB)
    }

    fn signed(&mut self) -> f32 {
        let bits = u16::try_from(self.roll() >> 48).unwrap_or(0);
        f32::from(bits) / 32_768.0 - 1.0
    }

    fn in_ball(&mut self) -> Vec3 {
        Vec3::new(self.signed(), self.signed(), self.signed()).clamp_length_max(1.0)
    }
}

#[cfg(test)]
mod tests;

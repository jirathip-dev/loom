use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

mod stride;

use stride::{SKIN, Stride};

const LONGEST: f32 = 0.1;
const MOST_PARTS: u8 = 64;
const LEAST_PART: f32 = 0.01;

/// How a walking body is built and how it moves, in metres and seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gait {
    pub radius: f32,
    pub height: f32,
    /// The highest ledge it walks up without a jump.
    pub step: f32,
    pub gravity: f32,
    /// The speed a jump leaves the ground with.
    pub jump: f32,
    /// How fast its speed follows the wish on the ground and in the air, in metres a second squared.
    pub grip: f32,
    pub air_grip: f32,
    /// How deep it stands in water before it swims, and how much slower it is then.
    pub wade: f32,
    pub swim: f32,
}

impl Default for Gait {
    fn default() -> Self {
        Self {
            radius: 0.28,
            height: 1.4,
            step: 0.35,
            gravity: 22.0,
            jump: 7.4,
            grip: 42.0,
            air_grip: 12.0,
            wade: 0.8,
            swim: 0.5,
        }
    }
}

/// Something upright that a body cannot walk through, from `low` to `high`. Its top can be stood on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    pub centre: Vec2,
    /// Half its size along its own axes; a post has none.
    pub half: Vec2,
    /// How far it is rounded beyond `half`: a post's radius.
    pub round: f32,
    /// The unit direction of its own x axis.
    pub along: Vec2,
    pub low: f32,
    pub high: f32,
}

impl Solid {
    /// A round post.
    #[must_use]
    pub const fn post(centre: Vec2, radius: f32, [low, high]: [f32; 2]) -> Self {
        Self {
            centre,
            half: Vec2::ZERO,
            round: radius,
            along: Vec2::X,
            low,
            high,
        }
    }

    /// A box turned so that its x axis runs `along`.
    #[must_use]
    pub fn block(centre: Vec2, half: Vec2, along: Vec2, [low, high]: [f32; 2]) -> Self {
        Self {
            centre,
            half: half.abs(),
            round: 0.0,
            along: along.normalize_or(Vec2::X),
            low,
            high,
        }
    }

    fn sound(&self) -> bool {
        self.centre.is_finite()
            && self.half.is_finite()
            && self.along.is_finite()
            && self.round.is_finite()
            && self.low <= self.high
    }

    /// How far `at` is outside it, negative within, and the way straight out.
    #[must_use]
    pub fn gap(&self, at: Vec2) -> (f32, Vec2) {
        let aside = self.along.perp();
        let off = at - self.centre;
        let own = Vec2::new(off.dot(self.along), off.dot(aside));
        let over = own.abs() - self.half;
        let sign = Vec2::new(own.x.signum(), own.y.signum());
        let (far, out) = if over.x > 0.0 || over.y > 0.0 {
            let past = over.max(Vec2::ZERO);
            (past.length(), past.normalize_or(Vec2::X) * sign)
        } else if over.x > over.y {
            (over.x, Vec2::X * sign)
        } else {
            (over.y, Vec2::Y * sign)
        };
        (far - self.round, self.along * out.x + aside * out.y)
    }
}

/// What is around a body: the ground's height, the water's surface where there is some, and the solids nearby.
pub struct Around<'a> {
    pub ground: &'a dyn Fn(Vec2) -> f32,
    pub water: &'a dyn Fn(Vec2) -> Option<f32>,
    pub solids: &'a [Solid],
}

/// What a body wants this step: a velocity over the ground, and whether to jump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    pub velocity: Vec2,
    pub jump: bool,
}

/// How a body is held up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Footing {
    #[default]
    Ground,
    Air,
    Water,
}

/// An upright body that walks, climbs small steps, jumps, falls and swims.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// The middle of its feet.
    pub at: Vec3,
    pub velocity: Vec3,
    pub footing: Footing,
    /// The height of the ground it last stood clear on. Standing over an edge, it can walk back up to it.
    pub stood: f32,
}

fn toward(from: Vec2, to: Vec2, most: f32) -> Vec2 {
    let gap = to - from;
    let far = gap.length();
    if far <= most {
        to
    } else {
        from + gap * (most / far)
    }
}

impl Body {
    /// A body standing still at `at`.
    #[must_use]
    pub const fn new(at: Vec3) -> Self {
        Self {
            at,
            velocity: Vec3::ZERO,
            footing: Footing::Ground,
            stood: at.y,
        }
    }

    /// Moves the body on by `dt` seconds, at most a tenth. It slides along what it cannot pass, and never ends up inside the ground. A long move is made in up to 64 parts, each no longer than half its radius or a centimetre, and stops short where those do not reach.
    pub fn step(&mut self, wish: Wish, gait: &Gait, around: &Around, dt: f32) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, LONGEST)
        } else {
            0.0
        };
        if dt <= 0.0 || !self.at.is_finite() {
            return;
        }
        let velocity = if wish.velocity.is_finite() {
            wish.velocity
        } else {
            Vec2::ZERO
        };
        let speed = Vec2::new(self.velocity.x, self.velocity.z).length();
        let far = speed.max(velocity.length()) * dt;
        let part = (gait.radius * 0.5).max(LEAST_PART);
        let parts = (1..MOST_PARTS)
            .find(|parts| far <= part * f32::from(*parts))
            .unwrap_or(MOST_PARTS);
        for i in 0..parts {
            let jump = wish.jump && i == 0;
            self.part(Wish { velocity, jump }, gait, around, dt / f32::from(parts));
        }
    }

    fn part(&mut self, wish: Wish, gait: &Gait, around: &Around, dt: f32) {
        let here = Vec2::new(self.at.x, self.at.z);
        let (share, grip) = match self.footing {
            Footing::Ground => (1.0, gait.grip),
            Footing::Air => (1.0, gait.air_grip),
            Footing::Water => (gait.swim, gait.air_grip),
        };
        let flat = Vec2::new(self.velocity.x, self.velocity.z);
        let flat = toward(flat, wish.velocity * share, grip * dt);
        let by = (flat * dt).clamp_length_max((gait.radius * 0.5).max(LEAST_PART));
        let stride = Stride::new(self, around, gait);
        let to = stride.end_of(by);
        self.stood = stride.stood();
        let moved = (to - here) / dt;
        if wish.jump && self.footing != Footing::Air {
            let from_water = self.footing == Footing::Water;
            self.velocity.y = gait.jump * if from_water { 0.8 } else { 1.0 };
            self.footing = Footing::Air;
        }
        let (feet, rise) = self.risen(to, stride.most(), gait, around, dt);
        self.at = Vec3::new(to.x, feet, to.y);
        let kept = if moved.length() < flat.length() {
            moved
        } else {
            flat
        };
        self.velocity = Vec3::new(kept.x, rise, kept.y);
    }

    fn risen(&mut self, to: Vec2, most: f32, gait: &Gait, around: &Around, dt: f32) -> (f32, f32) {
        let (mut feet, mut rise) = (self.at.y, self.velocity.y);
        let top = around.ceiling(to, feet, gait) - gait.height;
        let floor = around.floor(to, feet, most.min(feet.max(top + SKIN)), gait);
        let afloat = (around.water)(to)
            .filter(|top| top.is_finite() && *top - floor > gait.wade)
            .map(|top| top - gait.wade);
        match (self.footing, afloat) {
            (Footing::Ground, None) if feet - floor <= gait.step => (feet, rise) = (floor, 0.0),
            (Footing::Water, Some(line)) => {
                rise += ((line - feet) * 30.0 - rise * 9.0) * dt;
                feet += rise * dt;
            }
            _ => {
                rise -= gait.gravity * dt;
                feet += rise * dt;
                self.footing = Footing::Air;
                if let Some(line) = afloat.filter(|line| feet <= *line && rise <= 0.0) {
                    (feet, rise) = (feet.max(line - 0.5 * gait.wade), rise * 0.25);
                    self.footing = Footing::Water;
                }
            }
        }
        if feet > self.at.y && feet > top {
            (feet, rise) = (top.max(self.at.y), rise.min(0.0));
        }
        if feet <= floor {
            feet = floor;
            if self.footing != Footing::Air || rise <= 0.0 {
                rise = 0.0;
                self.footing = afloat.map_or(Footing::Ground, |_| Footing::Water);
            }
        }
        (feet, rise)
    }
}

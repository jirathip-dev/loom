use super::DRY;
use super::around::View;
use super::liquid::{root, volume};
use crate::Thing;
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

/// What a drop that has landed lies on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub on: Option<Thing>,
    pub out: Vec3,
}

/// The outside of something: what it is, none for the ground, where, how far off that is and the way straight out.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub on: Option<Thing>,
    pub at: DVec3,
    pub off: f32,
    pub out: Vec3,
}

impl Side {
    pub const fn bed(&self) -> Bed {
        Bed {
            on: self.on,
            out: self.out,
        }
    }
}

/// Whether a drop is in water, and in which of its world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Wet {
    #[default]
    Dry,
    Comes(f32, u32),
    Within(u32),
}

/// One drop as it is kept. What of its place does not fit into `at` is in `rest`, so it creeps far out in the world too.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct One {
    pub name: u32,
    at: Vec3,
    rest: Vec3,
    pub radius: f32,
    /// In metres a second: over what it lies on, once it has landed.
    pub velocity: Vec3,
    /// How fast what it lies on goes there by now, and how much faster than in the last tick that got, spread over this one. A drop saved before anything moved lay on what stands still.
    #[serde(default)]
    pub ride: Vec3,
    #[serde(default)]
    pub pull: Vec3,
    pub bed: Option<Bed>,
    /// How many seconds it has been falling, or has lain still.
    #[serde(with = "super::clock::bits")]
    pub since: f64,
    /// Whether those beside it are to be looked at again, though it lies.
    pub asks: bool,
    #[serde(default)]
    pub wet: Wet,
}

fn parts(at: DVec3) -> (Vec3, Vec3) {
    let near = at.as_vec3();
    (near, (at - near.as_dvec3()).as_vec3())
}

impl One {
    pub fn new(name: u32, at: DVec3, radius: f32, velocity: Vec3) -> Self {
        let (at, rest) = parts(at);
        Self {
            name,
            at,
            rest,
            radius,
            velocity,
            ride: Vec3::ZERO,
            pull: Vec3::ZERO,
            bed: None,
            since: 0.0,
            asks: false,
            wet: Wet::Dry,
        }
    }

    pub fn at(&self) -> DVec3 {
        self.at.as_dvec3() + self.rest.as_dvec3()
    }

    pub fn put(&mut self, at: DVec3) {
        (self.at, self.rest) = parts(at);
    }

    pub fn volume(&self) -> f32 {
        volume(self.radius)
    }

    /// How much of its water goes if so much is asked for: all of it if hardly any would be left.
    pub fn gives(&self, cubic: f32) -> f32 {
        let whole = self.volume();
        if whole - cubic > volume(DRY) {
            cubic
        } else {
            whole
        }
    }

    pub fn loses(&mut self, cubic: f32) {
        let share = 1.0 - cubic / self.volume();
        self.radius *= root(share.max(0.0), 3.0);
    }

    pub fn lies(&self) -> bool {
        self.bed.is_some() && self.since > 0.0
    }

    /// Whether what it lies on goes on just as it did, if it goes at all: only then is nothing left of this tick that counts in the next.
    pub fn is_even(&self) -> bool {
        self.pull == Vec3::ZERO && self.ride == Vec3::ZERO
    }

    /// Goes over onto `bed` where it is now, which may go at another speed there. It is as fast as it was, but one that has come to stand stands there too.
    pub fn boards(&mut self, bed: Bed, view: &View) {
        let ride = view.speed(&bed, self.at());
        let other = self.bed.is_none_or(|own| own.on != bed.on);
        if other {
            self.ride -= self.pull * view.left();
            self.pull = Vec3::ZERO;
        }
        if other || self.velocity != Vec3::ZERO {
            self.velocity += self.ride - ride;
        }
        (self.ride, self.bed) = (ride, Some(bed));
    }

    /// Lets go of what it lay on, its middle `off` from there and `left` seconds before the end of the tick.
    pub fn fall(&mut self, off: Vec3, left: f32) {
        self.put(self.at() + off.as_dvec3());
        self.velocity += self.ride - self.pull * left;
        (self.ride, self.pull) = (Vec3::ZERO, Vec3::ZERO);
        self.bed = None;
        self.since = 0.0;
    }
}

const GOLDEN: [u32; 3] = [2_654_435_769, 3_242_174_889, 2_447_445_414];

/// A number from 0 to 1 for each count, evenly spread however many are asked for. No chance is in it: the same count has the same three.
pub fn spread(count: u32) -> [f32; 3] {
    GOLDEN.map(|by| {
        let high = count.wrapping_mul(by) >> 16;
        f32::from(u16::try_from(high).unwrap_or_default()) / 65_536.0
    })
}

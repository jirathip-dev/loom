use crate::Thing;
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};

/// What a drop that has landed lies on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub on: Option<Thing>,
    pub out: Vec3,
}

/// One drop as it is kept. What of its place does not fit into `at` is in `rest`, so it creeps far out in the world too.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct One {
    pub name: u32,
    at: Vec3,
    rest: Vec3,
    pub radius: f32,
    pub velocity: Vec3,
    pub bed: Option<Bed>,
    /// How many seconds it has been falling, or has lain still.
    #[serde(with = "super::clock::bits")]
    pub since: f64,
    /// Whether those beside it are to be looked at again, though it lies.
    pub asks: bool,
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
            bed: None,
            since: 0.0,
            asks: false,
        }
    }

    pub fn at(&self) -> DVec3 {
        self.at.as_dvec3() + self.rest.as_dvec3()
    }

    pub fn put(&mut self, at: DVec3) {
        (self.at, self.rest) = parts(at);
    }

    pub fn lies(&self) -> bool {
        self.bed.is_some() && self.since > 0.0
    }

    /// Lets go of what it lay on, its middle `off` from there.
    pub fn fall(&mut self, off: Vec3) {
        self.put(self.at() + off.as_dvec3());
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

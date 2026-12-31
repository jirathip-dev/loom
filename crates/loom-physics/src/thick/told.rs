use super::plane::Plane;
use crate::water::{Goers, Skin, cell};
use crate::{Thing, World};
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A place on the outside of something that the matter touched in the last step, and how hard.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Load {
    /// What it touched: none is the ground.
    pub on: Option<Thing>,
    /// Where, in the thing's own space as it is at rest, which is where a mesh of it has that place. On the ground it is a place of the world.
    pub at: Vec3,
    /// How many square metres there it touched.
    pub area: f32,
    /// How hard it pushed there all through the step, in newtons, and which way in the world.
    pub push: Vec3,
}

/// The matter of one frame of a film as plain values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mould {
    pub skin: Skin,
    pub loads: Vec<Load>,
}

/// What the matter did to all that it touched, while it does it: how hard it pushed each place, times how long.
#[derive(Default)]
pub struct Telling(BTreeMap<(Option<Thing>, u64), (Vec3, Vec3)>);

impl Telling {
    /// Notes that the matter touches a place on the outside that `plane` is, and how hard that was pushed.
    pub fn touches(&mut self, (plane, at): (&Plane, DVec3), (goers, world): (&Goers, &World)) {
        if let Some(rest) = plane.rests(at, (goers, world)) {
            let key = (plane.on, cell(rest, goers.grain));
            let own = self.0.entry(key).or_insert((rest, Vec3::ZERO));
            own.1 += plane.push;
        }
    }

    /// All of that, where a grain is so wide and the step took `dt` seconds.
    pub fn told(self, grain: f32, dt: f32) -> Vec<Load> {
        let each = self.0.into_iter();
        let each = each.map(|((on, _), (at, push))| Load {
            on,
            at,
            area: grain * grain,
            push: push / dt,
        });
        each.collect()
    }
}

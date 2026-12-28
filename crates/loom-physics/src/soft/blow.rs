use super::{Row, Soft, SoftId};
use crate::World;
use crate::shape::at_most;
use crate::solve::FASTEST;
use glam::Vec3;
use serde::{Deserialize, Serialize};

const ALIKE: f32 = 0.1;

/// How the air goes at each place of a soft piece, for one step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Air {
    flows: Vec<Vec3>,
    asked: bool,
}

fn alike(one: Vec3, other: Vec3) -> bool {
    one.distance(other) <= ALIKE
}

impl Soft {
    fn feel_air(&self, wind: &dyn Fn(Vec3) -> Vec3) -> Vec<Vec3> {
        let flow = |at: Vec3| at_most(wind(at), FASTEST);
        if self.row.is_some() {
            Row::middles(&self.at).map(flow).collect()
        } else {
            self.at.iter().copied().map(flow).collect()
        }
    }

    pub(crate) fn wind(&self) -> Option<&[Vec3]> {
        self.air.as_ref().map(|air| air.flows.as_slice())
    }

    pub(super) fn calmed(&mut self) -> bool {
        let told = |air: &mut Air| std::mem::take(&mut air.asked);
        let Some(air) = self.air.take_if(|air| !told(air)) else {
            return false;
        };
        air.flows.iter().any(|flow| !alike(*flow, Vec3::ZERO))
    }

    pub(super) fn blow_on(&mut self) {
        if let Some(air) = &mut self.air {
            air.asked = true;
        }
    }

    pub(super) fn hold_breath(&mut self) {
        if let Some(air) = &mut self.air {
            air.asked = false;
        }
    }
}

impl World {
    /// Lets the air about a soft piece go as `wind` says at each place of the world, in metres a second, through the next step. Call it each tick; one that is given none is in air that lies still. What bends catches it with its broad side and its edge, as a thing of that size does; a stuffed thing goes along by its `drag`. One that has come to rest in a wind sleeps until that changes.
    pub fn blow(&mut self, id: SoftId, wind: &dyn Fn(Vec3) -> Vec3) {
        let Some(soft) = self.soft(id) else {
            return;
        };
        let flows = soft.feel_air(wind);
        let before = soft.wind().unwrap_or(&[]).iter().copied();
        let mut each = before.chain(std::iter::repeat(Vec3::ZERO)).zip(&flows);
        let sleeps = soft.asleep() && each.all(|(own, new)| alike(own, *new));
        if !sleeps {
            self.rouse_thing(id.into());
        }
        let soft = self.softs.each.get_mut(crate::world::index(id.slot));
        if let Some(soft) = soft.and_then(Option::as_mut) {
            match &mut soft.air {
                Some(air) if sleeps => air.asked = true,
                None if sleeps => {}
                air => *air = Some(Air { flows, asked: true }),
            }
        }
    }
}

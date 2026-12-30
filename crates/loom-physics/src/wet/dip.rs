use super::Wetness;
use super::patch::Patch;
use super::pour::round_of;
use crate::drops::SURE;
use crate::{Water, World};
use glam::Vec2;
use std::f32::consts::PI;

impl Wetness {
    /// Wets all that the water touched in its last step, with a thin film out of that water. Call it once after each `Water::step`, over the same world and ground, and after `step`, which lets what came soak in, run down and dry: without any drops, give that a `Drops` with none.
    pub fn dip(&mut self, water: &mut Water, world: &World, ground: &dyn Fn(Vec2) -> f32) {
        self.ready(world, ground);
        let mut room = self.room();
        water.share(&mut |touch, most| {
            if room == 0 {
                self.bound(ground);
                room = self.room();
            }
            let Some(patch) = self.patch(touch.on, world) else {
                return 0.0;
            };
            let wide = (touch.area / PI).sqrt();
            let reach = patch.grain.max(2.0 * wide);
            let Some(spot) = patch.nearest(touch.at, reach, ground) else {
                return 0.0;
            };
            let mut took = 0.0;
            for (at, area) in round_of(spot.at, spot.out, wide, patch.grain) {
                let near = if at == spot.at {
                    Some(spot)
                } else {
                    patch.nearest(at, reach, ground)
                };
                if let Some(near) = near.filter(|near| near.at.distance(spot.at) <= reach) {
                    took += patch.cover(near, area, most - took, (&mut room, ground));
                }
            }
            took
        });
        self.uncover();
        if self.gone <= SURE {
            self.patches.iter_mut().for_each(Patch::land);
        }
    }
}

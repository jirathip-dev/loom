use crate::recipe::{Casters, DEPTH};
use crate::weather::COVER_SIDE;
use crate::{Device, Frame, Module, Target, TargetSpec};
use glam::Mat4;

const HELD: u8 = 8;

/// What stands above the ground, as a depth seen from straight above. Drawn again every eighth frame, and at once when the eye has moved on by a few metres; records nothing for a scene without weather.
pub struct Cover {
    pub map: Target,
    casters: Option<Casters>,
    drawn: Option<Mat4>,
    age: u8,
    recorded_after: u64,
}

impl Cover {
    pub fn new(device: &mut Device) -> Self {
        let side = u32::from(COVER_SIDE);
        Self {
            map: device.target(TargetSpec::fixed("cover", DEPTH, (side, side), 1)),
            casters: None,
            drawn: None,
            age: 0,
            recorded_after: 0,
        }
    }
}

impl Module for Cover {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if !frame.features().weather.any() {
            self.drawn = None;
            return;
        }
        let above = frame.effects().above;
        let written = frame.written(self.map);
        let made = written > 0 && written != self.recorded_after;
        self.age += 1;
        if made && self.drawn == Some(above) && self.age < HELD {
            return;
        }
        (self.drawn, self.age, self.recorded_after) = (Some(above), 0, written);
        let casters = self
            .casters
            .get_or_insert_with(|| Casters::new(frame.wgpu(), "cover", 1));
        casters.record(frame, self.map, [(above, None)]);
    }
}

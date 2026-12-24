use crate::recipe::{Casters, DEPTH};
use crate::{CASCADES, Device, Frame, Module, Target, TargetSpec};

const SIDE: u32 = 2048;

/// The sun's shadow map: one depth layer a cascade, drawn from the scene's draws.
pub struct Shadow {
    pub map: Target,
    casters: Casters,
}

impl Shadow {
    pub fn new(device: &mut Device) -> Self {
        let layers = u32::try_from(CASCADES).unwrap_or(1);
        Self {
            map: device.target(TargetSpec::fixed("shadow", DEPTH, (SIDE, SIDE), layers)),
            casters: Casters::new(device.wgpu(), "shadow", CASCADES),
        }
    }
}

impl Module for Shadow {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let casts = frame.scene().cascades.map(|matrix| (matrix, None));
        self.casters.record(frame, self.map, casts);
    }
}

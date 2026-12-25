use crate::recipe::HDR;
use crate::{Device, Frame, Module, Target, TargetSpec};

/// Keeps the scene as it stands for the water of the next frame to show; `Lit::with_reflections` reads it.
pub struct Reflections {
    pub seen: Target,
    hdr: Target,
}

impl Reflections {
    /// Keeps `hdr` as every module before this one left it.
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let seen = device.target(TargetSpec::screen("reflected", HDR));
        Self { seen, hdr }
    }
}

impl Module for Reflections {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.reflections.is_some() {
            frame.keep(self.hdr, self.seen);
        }
    }
}

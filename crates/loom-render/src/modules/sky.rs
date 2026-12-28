use crate::recipe::{HEAVENS, Recipe, depth, pipeline, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{CompareFunction, RenderPipeline};

/// The sky's colour wherever the lit scene left the depth clear.
pub struct Sky {
    /// The sky's part of the hdr and in alpha how much of the pixel it is, written only by a pass that blends pixels.
    pub share: Target,
    hdr: Target,
    depth: Target,
    pipeline: RenderPipeline,
}

impl Sky {
    pub fn new(device: &mut Device, hdr: Target, depth_target: Target) -> Self {
        let shader = wgsl("sky", &[HEAVENS, include_str!("../shaders/sky.wgsl")]);
        let recipe = Recipe {
            layouts: &[device.scene_layout()],
            depth: Some(depth(false, CompareFunction::LessEqual)),
            ..Recipe::fullscreen("sky", shader, device.format(hdr))
        };
        let pipeline = pipeline(device.wgpu(), recipe);
        Self {
            share: device.target(TargetSpec::screen("sky share", device.format(hdr))),
            hdr,
            depth: depth_target,
            pipeline,
        }
    }
}

impl Module for Sky {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let depth = Some(Attach::keep(self.depth));
        let mut pass = frame.pass("sky", Some(Attach::keep(self.hdr)), depth);
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.fullscreen();
    }
}

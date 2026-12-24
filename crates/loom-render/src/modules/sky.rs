use crate::recipe::{Recipe, depth, pipeline};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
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
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "sky",
                shader: wgpu::include_wgsl!("../shaders/sky.wgsl"),
                layouts: &[device.scene_layout()],
                mesh: false,
                cull: None,
                target: Some(device.format(hdr)),
                blend: None,
                depth: Some(depth(false, CompareFunction::LessEqual)),
            },
        );
        let share = device.target(TargetSpec {
            label: "sky share",
            format: device.format(hdr),
            extent: Extent::Screen,
        });
        Self {
            share,
            hdr,
            depth: depth_target,
            pipeline,
        }
    }
}

impl Module for Sky {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass(
            "sky",
            Some(Attach::keep(self.hdr)),
            Some(Attach::keep(self.depth)),
        );
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.fullscreen();
    }
}

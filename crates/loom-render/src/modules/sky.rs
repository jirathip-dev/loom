use crate::recipe::{Recipe, depth, pipeline};
use crate::{Attach, Device, Frame, Module, Target};
use wgpu::{CompareFunction, RenderPipeline};

/// The sky's colour wherever the lit scene left the depth clear.
pub struct Sky {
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
        Self {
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

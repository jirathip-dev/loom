use crate::recipe::{DEPTH, PLACE, Recipe, depth, pipeline, wgsl};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{CompareFunction, Face, RenderPipeline, TextureFormat};

/// The scene's depth and view-space normals, drawn before anything is lit.
pub struct Prepass {
    pub depth: Target,
    pub normal: Target,
    pipeline: RenderPipeline,
}

impl Prepass {
    pub fn new(device: &mut Device) -> Self {
        let depth_target = device.target(TargetSpec {
            label: "depth",
            format: DEPTH,
            extent: Extent::Screen,
        });
        let normal = device.target(TargetSpec {
            label: "normal",
            format: TextureFormat::Rgba16Float,
            extent: Extent::Screen,
        });
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "prepass",
                shader: wgsl("prepass", &[PLACE, include_str!("../shaders/prepass.wgsl")]),
                layouts: &[device.scene_layout()],
                mesh: true,
                cull: Some(Face::Back),
                target: Some(device.format(normal)),
                blend: None,
                depth: Some(depth(true, CompareFunction::Less)),
            },
        );
        Self {
            depth: depth_target,
            normal,
            pipeline,
        }
    }
}

impl Module for Prepass {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass(
            "prepass",
            Some(Attach::clear(self.normal)),
            Some(Attach::clear(self.depth)),
        );
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.draw_scene(None);
    }
}

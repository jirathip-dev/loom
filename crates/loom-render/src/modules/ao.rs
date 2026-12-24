use crate::recipe::{Read, Recipe, Screen, group, layout, pipeline, texture};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, RenderPipeline, TextureFormat, TextureSampleType,
    TextureViewDimension,
};

/// Ambient occlusion from the prepass's depth and normals: how open each pixel is to the sky.
pub struct Ao {
    pub occlusion: Target,
    depth: Target,
    normal: Target,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
    soft: Target,
    blur: Screen,
}

impl Ao {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let occlusion = device.target(TargetSpec {
            label: "occlusion",
            format: TextureFormat::R8Unorm,
            extent: Extent::Screen,
        });
        let unfiltered = TextureSampleType::Float { filterable: false };
        let layout = layout(
            device.wgpu(),
            "ao",
            &[
                texture(0, TextureSampleType::Depth, TextureViewDimension::D2),
                texture(1, unfiltered, TextureViewDimension::D2),
            ],
        );
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "ao",
                shader: wgpu::include_wgsl!("../shaders/ao.wgsl"),
                layouts: &[device.scene_layout(), &layout],
                mesh: false,
                cull: None,
                target: Some(device.format(occlusion)),
                blend: None,
                depth: None,
            },
        );
        let format = device.format(occlusion);
        let soft = device.target(TargetSpec {
            label: "soft occlusion",
            format,
            extent: Extent::Screen,
        });
        let blur = Screen::new(
            device,
            "ao",
            include_str!("../shaders/ao_blur.wgsl"),
            &[Read::Colour, Read::Depth],
            format,
            None,
        );
        Self {
            occlusion,
            depth,
            normal,
            layout,
            pipeline,
            soft,
            blur,
        }
    }
}

impl Module for Ao {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                BindingResource::TextureView(frame.view(self.depth)),
                BindingResource::TextureView(frame.view(self.normal)),
            ],
        );
        let mut pass = frame.pass("ao", Some(Attach::clear(self.occlusion)), None);
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.set_bind_group(1, &read, &[]);
        pass.fullscreen();
        drop(pass);
        if frame.features().look.soft_occlusion {
            let reads = [self.occlusion, self.depth];
            self.blur.draw(frame, &reads, Attach::clear(self.soft));
            frame.copy("ao", self.soft, self.occlusion);
        }
    }
}

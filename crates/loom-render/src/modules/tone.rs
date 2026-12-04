use crate::recipe::{Recipe, group, layout, pipeline, texture};
use crate::{Attach, Device, Frame, Module, Target};
use wgpu::{BindGroupLayout, RenderPipeline, TextureSampleType, TextureViewDimension};

/// Tone mapping with FXAA, from the lit image into the output.
pub struct Tone {
    hdr: Target,
    output: Target,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl Tone {
    pub fn new(device: &mut Device, hdr: Target, output: Target) -> Self {
        let layout = layout(
            device.wgpu(),
            "tone",
            &[texture(
                0,
                TextureSampleType::Float { filterable: false },
                TextureViewDimension::D2,
            )],
        );
        let pipeline = pipeline(
            device.wgpu(),
            Recipe {
                label: "tone",
                shader: wgpu::include_wgsl!("../shaders/tone.wgsl"),
                layouts: &[&layout],
                mesh: false,
                cull: None,
                target: Some(device.format(output)),
                depth: None,
            },
        );
        Self {
            hdr,
            output,
            layout,
            pipeline,
        }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[wgpu::BindingResource::TextureView(frame.view(self.hdr))],
        );
        let mut pass = frame.pass("tone", Some(Attach::clear(self.output)), None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &read, &[]);
        pass.fullscreen();
    }
}

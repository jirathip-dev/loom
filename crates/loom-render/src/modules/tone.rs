use crate::recipe::{Recipe, blank, group, layout, pipeline, texture};
use crate::{Attach, Device, Frame, Module, Target};
use wgpu::{BindGroupLayout, RenderPipeline, TextureSampleType, TextureViewDimension};

/// Tone mapping with FXAA, from the lit image into the output, under an exposure and a grade when given.
pub struct Tone {
    hdr: Target,
    exposure: Target,
    lut: Target,
    neutral: Target,
    apart: Option<[Target; 2]>,
    output: Target,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl Tone {
    pub fn new(
        device: &mut Device,
        hdr: Target,
        output: Target,
        exposure: Option<Target>,
        lut: Option<Target>,
    ) -> Self {
        let neutral = blank(device);
        let unfiltered = TextureSampleType::Float { filterable: false };
        let layout = layout(
            device.wgpu(),
            "tone",
            &[
                texture(0, unfiltered, TextureViewDimension::D2),
                texture(1, unfiltered, TextureViewDimension::D2),
                texture(2, unfiltered, TextureViewDimension::D2),
                texture(3, unfiltered, TextureViewDimension::D2),
                texture(4, unfiltered, TextureViewDimension::D2),
            ],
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
                blend: None,
                depth: None,
            },
        );
        Self {
            hdr,
            exposure: exposure.unwrap_or(neutral),
            lut: lut.unwrap_or(neutral),
            neutral,
            apart: None,
            output,
            layout,
            pipeline,
        }
    }

    /// Exposes and tone maps the `light` that stands before the sky as it is before a surface, and leaves the sky's `share` of a blended pixel alone.
    #[must_use]
    pub fn with_effects(self, light: Target, share: Target) -> Self {
        Self {
            apart: Some([light, share]),
            ..self
        }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let [sheer, share] = self.apart.unwrap_or([self.neutral; 2]).map(|target| {
            if frame.wrote(target) {
                target
            } else {
                self.neutral
            }
        });
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                wgpu::BindingResource::TextureView(frame.view(self.hdr)),
                wgpu::BindingResource::TextureView(frame.view(self.exposure)),
                wgpu::BindingResource::TextureView(frame.view(self.lut)),
                wgpu::BindingResource::TextureView(frame.view(sheer)),
                wgpu::BindingResource::TextureView(frame.view(share)),
            ],
        );
        let mut pass = frame.pass("tone", Some(Attach::clear(self.output)), None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &read, &[]);
        pass.fullscreen();
    }
}

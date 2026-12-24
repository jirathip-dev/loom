use crate::recipe::{Recipe, group, layout, pipeline, texture};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, RenderPipeline, TextureFormat, TextureSampleType, TextureViewDimension,
};

/// Tone mapping with FXAA, from the lit image into the output, under an exposure and a grade when given.
pub struct Tone {
    hdr: Target,
    exposure: Target,
    lut: Target,
    neutral: Target,
    sheer: Option<Target>,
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
        let neutral = device.target(TargetSpec {
            label: "neutral",
            format: TextureFormat::R16Float,
            extent: Extent::Fixed {
                width: 1,
                height: 1,
                layers: 1,
            },
        });
        let unfiltered = TextureSampleType::Float { filterable: false };
        let layout = layout(
            device.wgpu(),
            "tone",
            &[
                texture(0, unfiltered, TextureViewDimension::D2),
                texture(1, unfiltered, TextureViewDimension::D2),
                texture(2, unfiltered, TextureViewDimension::D2),
                texture(3, unfiltered, TextureViewDimension::D2),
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
            sheer: None,
            output,
            layout,
            pipeline,
        }
    }

    /// Exposes and tone maps the transparent pass's `light` where it stands before the sky, as it is before a surface.
    #[must_use]
    pub fn with_effects(self, light: Target) -> Self {
        Self {
            sheer: Some(light),
            ..self
        }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let sheer = self.sheer.filter(|_| frame.features().transparent);
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                wgpu::BindingResource::TextureView(frame.view(self.hdr)),
                wgpu::BindingResource::TextureView(frame.view(self.exposure)),
                wgpu::BindingResource::TextureView(frame.view(self.lut)),
                wgpu::BindingResource::TextureView(frame.view(sheer.unwrap_or(self.neutral))),
            ],
        );
        let mut pass = frame.pass("tone", Some(Attach::clear(self.output)), None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &read, &[]);
        pass.fullscreen();
    }
}

use super::{EFFECTS, Recipe, SCREEN, entry, group, layout, pipeline_into, texture, wgsl};
use crate::{Attach, Device, Extent, Frame, Target, TargetSpec};
use std::collections::BTreeMap;
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, BlendState, RenderPipeline, Sampler,
    ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

/// What kind of target a `Screen` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Colour,
    Depth,
    Layers,
}

/// A fullscreen pass over the scene and the effects (groups 0 and 1) and its reads, then a linear sampler (group 2); a pipeline is made on the first use of each number of targets.
pub struct Screen {
    label: &'static str,
    shader: &'static str,
    format: TextureFormat,
    blend: Option<BlendState>,
    layouts: [BindGroupLayout; 3],
    sampler: Sampler,
    pipelines: BTreeMap<usize, RenderPipeline>,
}

impl Screen {
    pub fn new(
        device: &Device,
        label: &'static str,
        shader: &'static str,
        reads: &[Read],
        format: TextureFormat,
        blend: Option<BlendState>,
    ) -> Self {
        let gpu = device.wgpu();
        let mut entries = Vec::new();
        for (binding, read) in (0..).zip(reads) {
            let filterable = TextureSampleType::Float { filterable: true };
            let (kind, dimension) = match read {
                Read::Colour => (filterable, TextureViewDimension::D2),
                Read::Depth => (TextureSampleType::Depth, TextureViewDimension::D2),
                Read::Layers => (TextureSampleType::Depth, TextureViewDimension::D2Array),
            };
            entries.push(texture(binding, kind, dimension));
        }
        entries.push(entry(
            u32::try_from(entries.len()).unwrap_or(u32::MAX),
            ShaderStages::FRAGMENT,
            BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ));
        Self {
            label,
            shader,
            format,
            blend,
            layouts: [
                device.scene_layout().clone(),
                device.effects_layout().clone(),
                layout(gpu, label, &entries),
            ],
            sampler: linear(gpu),
            pipelines: BTreeMap::new(),
        }
    }

    /// Records the pass from `reads`, in the order given to `new`, into `to`.
    pub fn draw(&mut self, frame: &mut Frame<'_>, reads: &[Target], to: Attach) {
        self.draw_into(frame, reads, &[to]);
    }

    /// `draw` into several targets, the shader's locations in order; one it writes past them is dropped.
    pub fn draw_into(&mut self, frame: &mut Frame<'_>, reads: &[Target], to: &[Attach]) {
        let [scene, effects, own] = &self.layouts;
        let pipeline = self.pipelines.entry(to.len()).or_insert_with(|| {
            pipeline_into(
                frame.wgpu(),
                Recipe {
                    label: self.label,
                    shader: wgsl(self.label, &[EFFECTS, SCREEN, self.shader]),
                    layouts: &[scene, effects, own],
                    mesh: false,
                    cull: None,
                    target: None,
                    blend: self.blend,
                    depth: None,
                },
                &vec![self.format; to.len()],
            )
        });
        let mut bound: Vec<BindingResource> = reads
            .iter()
            .map(|&read| BindingResource::TextureView(frame.view(read)))
            .collect();
        bound.push(BindingResource::Sampler(&self.sampler));
        let bound = group(frame.wgpu(), own, &bound);
        let mut pass = frame.pass_into(self.label, to, None);
        pass.set_pipeline(pipeline);
        pass.bind_scene(0);
        pass.bind_effects(1);
        pass.set_bind_group(2, &bound, &[]);
        pass.fullscreen();
    }
}

/// A screen-sized target in the hdr's format.
pub fn image(device: &mut Device, label: &'static str) -> Target {
    device.target(TargetSpec {
        label,
        format: TextureFormat::Rgba16Float,
        extent: Extent::Screen,
    })
}

/// One texel of zeros, for a pass to read in place of a target it was given none of.
pub fn blank(device: &mut Device) -> Target {
    device.target(TargetSpec {
        label: "blank",
        format: TextureFormat::Rgba16Float,
        extent: Extent::Fixed {
            width: 1,
            height: 1,
            layers: 1,
        },
    })
}

/// A sampler that blends between texels and holds the edge.
#[must_use]
pub fn linear(device: &wgpu::Device) -> Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..wgpu::SamplerDescriptor::default()
    })
}

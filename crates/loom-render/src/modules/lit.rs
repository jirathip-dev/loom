use crate::recipe::{PLACE, Recipe, STYLE, depth, entry, group, layout, pipeline, texture, wgsl};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, CompareFunction, Face, RenderPipeline, Sampler,
    ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

/// The lit scene in HDR: the material model under the sun, its shadows and the ambient occlusion.
pub struct Lit {
    pub hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    light_layout: BindGroupLayout,
    sampler: Sampler,
    pipeline: RenderPipeline,
}

impl Lit {
    pub fn new(device: &mut Device, depth_target: Target, map: Target, occlusion: Target) -> Self {
        let hdr = device.target(TargetSpec {
            label: "hdr",
            format: TextureFormat::Rgba16Float,
            extent: Extent::Screen,
        });
        let gpu = device.wgpu();
        let light_layout = layout(
            gpu,
            "light",
            &[
                texture(0, TextureSampleType::Depth, TextureViewDimension::D2Array),
                entry(
                    1,
                    ShaderStages::FRAGMENT,
                    BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                ),
                texture(
                    2,
                    TextureSampleType::Float { filterable: false },
                    TextureViewDimension::D2,
                ),
            ],
        );
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let pipeline = pipeline(
            gpu,
            Recipe {
                label: "lit",
                shader: wgsl("lit", &[PLACE, STYLE, include_str!("../shaders/lit.wgsl")]),
                layouts: &[
                    device.scene_layout(),
                    device.material_layout(),
                    &light_layout,
                ],
                mesh: true,
                cull: Some(Face::Back),
                target: Some(device.format(hdr)),
                blend: None,
                depth: Some(depth(false, CompareFunction::LessEqual)),
            },
        );
        Self {
            hdr,
            depth: depth_target,
            map,
            occlusion,
            light_layout,
            sampler,
            pipeline,
        }
    }
}

impl Module for Lit {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let light = group(
            frame.wgpu(),
            &self.light_layout,
            &[
                BindingResource::TextureView(frame.view(self.map)),
                BindingResource::Sampler(&self.sampler),
                BindingResource::TextureView(frame.view(self.occlusion)),
            ],
        );
        let mut pass = frame.pass(
            "lit",
            Some(Attach::clear(self.hdr)),
            Some(Attach::keep(self.depth)),
        );
        pass.bind_scene(0);
        pass.set_bind_group(2, &light, &[]);
        pass.set_pipeline(&self.pipeline);
        pass.draw_scene(Some(1));
    }
}

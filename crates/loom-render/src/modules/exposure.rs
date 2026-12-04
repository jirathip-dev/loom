use crate::recipe::{Recipe, group, layout, pipeline, settings, texture, uniform};
use crate::{Attach, Device, Extent, Frame, Load, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BlendComponent, BlendFactor, BlendState, Buffer,
    RenderPipeline, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const TOWARDS: BlendComponent = BlendComponent {
    src_factor: BlendFactor::Constant,
    dst_factor: BlendFactor::OneMinusConstant,
    operation: wgpu::BlendOperation::Add,
};

/// Auto exposure: the lit pixels' mean luminance sets the exposure, which moves `adapt` of the way there each frame.
pub struct Exposure {
    pub ev: Target,
    pub key: f32,
    pub min: f32,
    pub max: f32,
    pub adapt: f32,
    hdr: Target,
    measured: bool,
    settings: Buffer,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl Exposure {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let ev = device.target(TargetSpec {
            label: "exposure",
            format: TextureFormat::R16Float,
            extent: Extent::Fixed {
                width: 1,
                height: 1,
                layers: 1,
            },
        });
        let gpu = device.wgpu();
        let layout = layout(
            gpu,
            "exposure",
            &[
                texture(
                    0,
                    TextureSampleType::Float { filterable: false },
                    TextureViewDimension::D2,
                ),
                uniform(1, ShaderStages::FRAGMENT),
            ],
        );
        let settings = settings(gpu, "exposure");
        let pipeline = pipeline(
            gpu,
            Recipe {
                label: "exposure",
                shader: wgpu::include_wgsl!("../shaders/exposure.wgsl"),
                layouts: &[&layout],
                mesh: false,
                cull: None,
                target: Some(device.format(ev)),
                blend: Some(BlendState {
                    color: TOWARDS,
                    alpha: TOWARDS,
                }),
                depth: None,
            },
        );
        Self {
            ev,
            key: 0.18,
            min: 1.0 / 64.0,
            max: 64.0,
            adapt: 0.05,
            hdr,
            measured: false,
            settings,
            layout,
            pipeline,
        }
    }
}

impl Module for Exposure {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let settings = [self.key.log2(), self.min.log2(), self.max.log2(), 0.0];
        frame
            .queue()
            .write_buffer(&self.settings, 0, bytemuck::cast_slice(&settings));
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                BindingResource::TextureView(frame.view(self.hdr)),
                self.settings.as_entire_binding(),
            ],
        );
        let (load, adapt) = if self.measured {
            (Load::Keep, self.adapt)
        } else {
            (Load::Clear, 1.0)
        };
        self.measured = true;
        let attach = Attach {
            load,
            ..Attach::clear(self.ev)
        };
        let mut pass = frame.pass("exposure", Some(attach), None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &read, &[]);
        let adapt = f64::from(adapt);
        pass.set_blend_constant(wgpu::Color {
            r: adapt,
            g: adapt,
            b: adapt,
            a: adapt,
        });
        pass.fullscreen();
    }
}

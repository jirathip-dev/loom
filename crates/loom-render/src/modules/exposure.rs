use crate::recipe::{
    EFFECTS, MEASURE, Recipe, group, layout, pipeline, settings, texture, uniform, wgsl,
};
use crate::{Attach, Device, Extent, Frame, Load, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BlendComponent, BlendFactor, BlendState, Buffer,
    RenderPipeline, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const EV: TextureFormat = TextureFormat::R16Float;
const TOWARDS: BlendComponent = BlendComponent {
    src_factor: BlendFactor::Constant,
    dst_factor: BlendFactor::OneMinusConstant,
    operation: wgpu::BlendOperation::Add,
};

struct Seen {
    depth: Target,
    layouts: [BindGroupLayout; 3],
    pipeline: Option<RenderPipeline>,
}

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
    seen: Option<Seen>,
}

fn made(gpu: &wgpu::Device, parts: &[&str], layouts: &[&BindGroupLayout]) -> RenderPipeline {
    pipeline(
        gpu,
        Recipe {
            label: "exposure",
            shader: wgsl("exposure", parts),
            layouts,
            mesh: false,
            cull: None,
            target: Some(EV),
            blend: Some(BlendState {
                color: TOWARDS,
                alpha: TOWARDS,
            }),
            depth: None,
        },
    )
}

impl Exposure {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let ev = device.target(TargetSpec {
            label: "exposure",
            format: EV,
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
        let parts = [MEASURE, include_str!("../shaders/exposure.wgsl")];
        let pipeline = made(gpu, &parts, &[&layout]);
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
            seen: None,
        }
    }

    /// Measures only what a scene's visibility mask shows in sight, found through `depth`; with nothing in sight the exposure holds.
    #[must_use]
    pub fn with_effects(self, device: &Device, depth: Target) -> Self {
        let own = texture(0, TextureSampleType::Depth, TextureViewDimension::D2);
        Self {
            seen: Some(Seen {
                depth,
                layouts: [
                    device.scene_layout().clone(),
                    device.effects_layout().clone(),
                    layout(device.wgpu(), "exposure depth", &[own]),
                ],
                pipeline: None,
            }),
            ..self
        }
    }
}

impl Module for Exposure {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let masked = frame.features().visibility;
        let seen = self.seen.as_mut().filter(|_| masked);
        let holds = if seen.is_some() && self.measured {
            1.0
        } else {
            0.0
        };
        let settings = [self.key.log2(), self.min.log2(), self.max.log2(), holds];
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
        let seen = seen.map(|seen| {
            let depth = BindingResource::TextureView(frame.view(seen.depth));
            let [scene, effects, own] = &seen.layouts;
            let depth = group(frame.wgpu(), own, &[depth]);
            let pipeline = seen.pipeline.get_or_insert_with(|| {
                let shader = include_str!("../shaders/exposure_seen.wgsl");
                let layouts = [&self.layout, scene, effects, own];
                made(frame.wgpu(), &[MEASURE, EFFECTS, shader], &layouts)
            });
            (&*pipeline, depth)
        });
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
        if let Some((pipeline, depth)) = &seen {
            pass.set_pipeline(pipeline);
            pass.bind_scene(1);
            pass.bind_effects(2);
            pass.set_bind_group(3, depth, &[]);
        } else {
            pass.set_pipeline(&self.pipeline);
        }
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

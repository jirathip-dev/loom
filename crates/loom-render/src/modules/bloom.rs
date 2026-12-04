use crate::recipe::{Recipe, entry, group, layout, pipeline, settings, texture, uniform};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, BlendComponent, BlendFactor, BlendState, Buffer,
    RenderPipeline, Sampler, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const LEVELS: u32 = 5;
const GLOW: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::Constant,
        dst_factor: BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

fn read_layout(gpu: &wgpu::Device) -> BindGroupLayout {
    layout(
        gpu,
        "bloom",
        &[
            texture(
                0,
                TextureSampleType::Float { filterable: true },
                TextureViewDimension::D2,
            ),
            entry(
                1,
                ShaderStages::FRAGMENT,
                BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            uniform(2, ShaderStages::FRAGMENT),
        ],
    )
}

/// Bright areas glow: what passes the threshold is blurred down a chain of halved targets, then added back to the hdr.
pub struct Bloom {
    pub threshold: f32,
    pub intensity: f32,
    hdr: Target,
    levels: Vec<Target>,
    settings: Buffer,
    sampler: Sampler,
    layout: BindGroupLayout,
    bright: RenderPipeline,
    down: RenderPipeline,
    up: RenderPipeline,
}

impl Bloom {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let levels: Vec<Target> = (1..=LEVELS)
            .map(|times| {
                device.target(TargetSpec {
                    label: "bloom",
                    format: TextureFormat::Rgba16Float,
                    extent: Extent::Halved(times),
                })
            })
            .collect();
        let gpu = device.wgpu();
        let layout = read_layout(gpu);
        let settings = settings(gpu, "bloom");
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let format = device.format(hdr);
        let made = |shader, blend| {
            pipeline(
                gpu,
                Recipe {
                    label: "bloom",
                    shader,
                    layouts: &[&layout],
                    mesh: false,
                    cull: None,
                    target: Some(format),
                    blend,
                    depth: None,
                },
            )
        };
        let bright = made(wgpu::include_wgsl!("../shaders/bloom_bright.wgsl"), None);
        let down = made(wgpu::include_wgsl!("../shaders/bloom_down.wgsl"), None);
        let up = made(wgpu::include_wgsl!("../shaders/bloom_up.wgsl"), Some(GLOW));
        Self {
            threshold: 1.0,
            intensity: 0.05,
            hdr,
            levels,
            settings,
            sampler,
            layout,
            bright,
            down,
            up,
        }
    }

    fn blit(
        &self,
        frame: &mut Frame<'_>,
        pipeline: &RenderPipeline,
        from: Target,
        to: Attach,
        weight: f32,
    ) {
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                BindingResource::TextureView(frame.view(from)),
                BindingResource::Sampler(&self.sampler),
                self.settings.as_entire_binding(),
            ],
        );
        let mut pass = frame.pass("bloom", Some(to), None);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &read, &[]);
        let weight = f64::from(weight);
        pass.set_blend_constant(wgpu::Color {
            r: weight,
            g: weight,
            b: weight,
            a: weight,
        });
        pass.fullscreen();
    }
}

impl Module for Bloom {
    fn record(&mut self, frame: &mut Frame<'_>) {
        frame.queue().write_buffer(
            &self.settings,
            0,
            bytemuck::cast_slice(&[self.threshold, 0.0, 0.0, 0.0]),
        );
        let mut from = self.hdr;
        for (index, &level) in self.levels.iter().enumerate() {
            let pipeline = if index == 0 { &self.bright } else { &self.down };
            self.blit(frame, pipeline, from, Attach::clear(level), 1.0);
            from = level;
        }
        for pair in self.levels.windows(2).rev() {
            if let [to, from] = *pair {
                self.blit(frame, &self.up, from, Attach::keep(to), 1.0);
            }
        }
        if let Some(&first) = self.levels.first() {
            self.blit(
                frame,
                &self.up,
                first,
                Attach::keep(self.hdr),
                self.intensity,
            );
        }
    }
}

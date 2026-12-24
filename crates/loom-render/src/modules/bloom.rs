use crate::recipe::{ADD, Recipe, entry, group, layout, pipeline, settings, texture, uniform};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, BlendComponent, BlendFactor, BlendState, Buffer,
    RenderPipeline, Sampler, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const LEVELS: u32 = 5;
const OPEN: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::DstAlpha,
        ..ADD.color
    },
    ..ADD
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
    share: Option<Target>,
    levels: Vec<Target>,
    chain: Buffer,
    glow: Buffer,
    sampler: Sampler,
    layout: BindGroupLayout,
    bright: RenderPipeline,
    down: RenderPipeline,
    up: RenderPipeline,
    open: RenderPipeline,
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
        let [chain, glow] = [settings(gpu, "bloom"), settings(gpu, "glow")];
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
        let up = |blend| made(wgpu::include_wgsl!("../shaders/bloom_up.wgsl"), Some(blend));
        let [up, open] = [up(ADD), up(OPEN)];
        Self {
            threshold: 1.0,
            intensity: 0.05,
            hdr,
            share: None,
            levels,
            chain,
            glow,
            sampler,
            layout,
            bright,
            down,
            up,
            open,
        }
    }

    /// Adds the glow over the sky to the sky's `share` of a blended pixel too, so `Tone` leaves it alone as it does the sky.
    #[must_use]
    pub fn with_effects(self, share: Target) -> Self {
        Self {
            share: Some(share),
            ..self
        }
    }

    fn blit(
        &self,
        frame: &mut Frame<'_>,
        pipeline: &RenderPipeline,
        from: Target,
        to: Attach,
        settings: &Buffer,
    ) {
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                BindingResource::TextureView(frame.view(from)),
                BindingResource::Sampler(&self.sampler),
                settings.as_entire_binding(),
            ],
        );
        let mut pass = frame.pass("bloom", Some(to), None);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &read, &[]);
        pass.fullscreen();
    }
}

impl Module for Bloom {
    fn record(&mut self, frame: &mut Frame<'_>) {
        for (buffer, weight) in [(&self.chain, 1.0), (&self.glow, self.intensity)] {
            let values = [self.threshold, weight, 0.0, 0.0];
            frame
                .queue()
                .write_buffer(buffer, 0, bytemuck::cast_slice(&values));
        }
        let mut from = self.hdr;
        for (index, &level) in self.levels.iter().enumerate() {
            let pipeline = if index == 0 { &self.bright } else { &self.down };
            self.blit(frame, pipeline, from, Attach::clear(level), &self.chain);
            from = level;
        }
        for pair in self.levels.windows(2).rev() {
            if let [to, from] = *pair {
                self.blit(frame, &self.up, from, Attach::keep(to), &self.chain);
            }
        }
        if let Some(&first) = self.levels.first() {
            self.blit(frame, &self.up, first, Attach::keep(self.hdr), &self.glow);
            if let Some(share) = self.share.filter(|share| frame.wrote(*share)) {
                self.blit(frame, &self.open, first, Attach::keep(share), &self.glow);
            }
        }
    }
}

use crate::recipe::{Recipe, group, layout, pipeline, settings, texture, uniform};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::util::DeviceExt;
use wgpu::{
    BindGroupLayout, BindingResource, Buffer, RenderPipeline, ShaderStages, TextureFormat,
    TextureSampleType, TextureViewDimension,
};

/// Colour grading: a lookup table of sRGB colours, a scene's mood, that the tone pass applies by `strength`.
pub struct Grade {
    pub lut: Target,
    pub strength: f32,
    size: u32,
    table: wgpu::Texture,
    view: wgpu::TextureView,
    settings: Buffer,
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

fn texels(size: u32, map: impl Fn([f32; 3]) -> [f32; 3]) -> Vec<[f32; 4]> {
    let step = |i: u32| {
        f32::from(u16::try_from(i).unwrap_or(u16::MAX))
            / f32::from(u16::try_from(size - 1).unwrap_or(1))
    };
    (0..size)
        .flat_map(|g| (0..size).flat_map(move |b| (0..size).map(move |r| (r, g, b))))
        .map(|(r, g, b)| {
            let [r, g, b] = map([step(r), step(g), step(b)]);
            [r, g, b, 1.0]
        })
        .collect()
}

fn upload(device: &Device, size: u32, map: impl Fn([f32; 3]) -> [f32; 3]) -> wgpu::Texture {
    device.wgpu().create_texture_with_data(
        device.queue(),
        &wgpu::TextureDescriptor {
            label: Some("grade"),
            size: wgpu::Extent3d {
                width: size * size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&texels(size, map)),
    )
}

impl Grade {
    /// A table of `size` steps a channel, each colour mapped by `map`.
    pub fn new(device: &mut Device, size: u32, map: impl Fn([f32; 3]) -> [f32; 3]) -> Self {
        let size = size.clamp(2, 64);
        let lut = device.target(TargetSpec {
            label: "lut",
            format: TextureFormat::Rgba32Float,
            extent: Extent::Fixed {
                width: size * size,
                height: size,
                layers: 1,
            },
        });
        let table = upload(device, size, map);
        let gpu = device.wgpu();
        let view = table.create_view(&wgpu::TextureViewDescriptor::default());
        let layout = layout(
            gpu,
            "grade",
            &[
                texture(
                    0,
                    TextureSampleType::Float { filterable: false },
                    TextureViewDimension::D2,
                ),
                uniform(1, ShaderStages::FRAGMENT),
            ],
        );
        let settings = settings(gpu, "grade");
        let pipeline = pipeline(
            gpu,
            Recipe {
                label: "grade",
                shader: wgpu::include_wgsl!("../shaders/grade.wgsl"),
                layouts: &[&layout],
                mesh: false,
                cull: None,
                target: Some(device.format(lut)),
                blend: None,
                depth: None,
            },
        );
        Self {
            lut,
            strength: 1.0,
            size,
            table,
            view,
            settings,
            layout,
            pipeline,
        }
    }

    /// Replaces the table with a new mood, each colour mapped by `map`.
    pub fn mood(&mut self, queue: &wgpu::Queue, map: impl Fn([f32; 3]) -> [f32; 3]) {
        queue.write_texture(
            self.table.as_image_copy(),
            bytemuck::cast_slice(&texels(self.size, map)),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.size * self.size * 16),
                rows_per_image: None,
            },
            self.table.size(),
        );
    }
}

impl Module for Grade {
    fn record(&mut self, frame: &mut Frame<'_>) {
        frame.queue().write_buffer(
            &self.settings,
            0,
            bytemuck::cast_slice(&[self.strength, 0.0, 0.0, 0.0]),
        );
        let read = group(
            frame.wgpu(),
            &self.layout,
            &[
                BindingResource::TextureView(&self.view),
                self.settings.as_entire_binding(),
            ],
        );
        let mut pass = frame.pass("grade", Some(Attach::clear(self.lut)), None);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &read, &[]);
        pass.fullscreen();
    }
}

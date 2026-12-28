use crate::recipe::{
    HEAVENS, Recipe, copied, extent, failed, filled, group, pipeline, read_texture, wgsl,
};
use crate::{Device, GpuError, SceneUniform};
use wgpu::{BufferUsages, TextureFormat, TextureUsages};

const LIGHT: TextureFormat = TextureFormat::Rgba32Float;
const MOST_SIDE: u32 = 8192;

impl Device {
    /// The whole sky of `scene` in linear light, as `Sky` draws it: from up to down, each row once around from +x through +z. One that no buffer of this GPU holds is an error, and nothing is drawn.
    pub fn sky_around(
        &self,
        scene: &SceneUniform,
        (width, height): (u32, u32),
    ) -> Result<Vec<[f32; 3]>, GpuError> {
        self.reads()?;
        let sides = 1..=MOST_SIDE;
        if !(sides.contains(&width) && sides.contains(&height)) {
            return Err(failed(format!(
                "a sky of {width}x{height}: each side is 1 to {MOST_SIDE}"
            )));
        }
        let gpu = self.wgpu();
        let size = extent((width, height));
        copied(gpu, size, LIGHT)?;
        let shader = wgsl(
            "around",
            &[HEAVENS, include_str!("../../shaders/around.wgsl")],
        );
        let recipe = Recipe {
            layouts: &[self.scene_layout()],
            ..Recipe::fullscreen("around", shader, LIGHT)
        };
        let pipeline = pipeline(gpu, recipe);
        let own = bytemuck::bytes_of(scene);
        let own = filled(gpu, "around", own, BufferUsages::UNIFORM);
        let own = group(gpu, self.scene_layout(), &[own.as_entire_binding()]);
        let around = gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("around"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LIGHT,
            usage: TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::COPY_SRC),
            view_formats: &[],
        });
        let view = around.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("around"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..wgpu::RenderPassDescriptor::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &own, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue().submit([encoder.finish()]);
        let texels = read_texture(gpu, self.queue(), &around)?;
        let light = |bytes: &[u8; 16]| -> [f32; 3] {
            let mut each = bytes.as_chunks::<4>().0.iter();
            std::array::from_fn(|_| each.next().map_or(0.0, |own| f32::from_ne_bytes(*own)))
        };
        Ok(texels.as_chunks::<16>().0.iter().map(light).collect())
    }
}

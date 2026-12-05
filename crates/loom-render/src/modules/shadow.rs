use crate::recipe::{DEPTH, PLACE, Recipe, depth, group, layout, pipeline, uniform, wgsl};
use crate::{Attach, CASCADES, Device, Extent, Frame, Module, Target, TargetSpec};
use glam::Mat4;
use wgpu::{BindGroup, Buffer, CompareFunction, RenderPipeline, ShaderStages};

const MAP_SIZE: u32 = 2048;

/// The sun's shadow map: one depth layer a cascade, drawn from the scene's draws.
pub struct Shadow {
    pub map: Target,
    pipeline: RenderPipeline,
    cascades: [(Buffer, BindGroup); CASCADES],
}

impl Shadow {
    pub fn new(device: &mut Device) -> Self {
        let map = device.target(TargetSpec {
            label: "shadow",
            format: DEPTH,
            extent: Extent::Fixed {
                width: MAP_SIZE,
                height: MAP_SIZE,
                layers: u32::try_from(CASCADES).unwrap_or(1),
            },
        });
        let gpu = device.wgpu();
        let matrix_layout = layout(gpu, "cascade", &[uniform(0, ShaderStages::VERTEX)]);
        let cascades = std::array::from_fn(|_| {
            let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cascade"),
                size: size_of::<Mat4>().try_into().unwrap_or(0),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bound = group(gpu, &matrix_layout, &[buffer.as_entire_binding()]);
            (buffer, bound)
        });
        let pipeline = pipeline(
            gpu,
            Recipe {
                label: "shadow",
                shader: wgsl("shadow", &[PLACE, include_str!("../shaders/shadow.wgsl")]),
                layouts: &[&matrix_layout],
                mesh: true,
                cull: None,
                target: None,
                blend: None,
                depth: Some(wgpu::DepthStencilState {
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                    ..depth(true, CompareFunction::Less)
                }),
            },
        );
        Self {
            map,
            pipeline,
            cascades,
        }
    }
}

impl Module for Shadow {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let matrices = frame.scene().cascades;
        for (layer, ((buffer, bound), matrix)) in (0..).zip(self.cascades.iter().zip(&matrices)) {
            frame
                .queue()
                .write_buffer(buffer, 0, bytemuck::bytes_of(matrix));
            let mut pass = frame.pass("shadow", None, Some(Attach::clear(self.map).layer(layer)));
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bound, &[]);
            pass.draw_scene(None);
        }
    }
}

use crate::recipe::{
    EFFECTS, OVER_LIT, PLACE, Recipe, SHEER, depth, entry, group, layout, pipeline_into,
    shadow_sampler, texture, wgsl,
};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::util::DeviceExt;
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, CompareFunction, Face, RenderPipeline, Sampler,
    ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const SPARE: [u8; 48] = [0; 48];

struct Layouts {
    scene: BindGroupLayout,
    material: BindGroupLayout,
    effects: BindGroupLayout,
    particles: BindGroupLayout,
    around: BindGroupLayout,
}

/// Translucent meshes and soft particles over the lit scene, farthest first. Records nothing for a scene with neither.
pub struct Transparent {
    /// The light that stands before the sky, without the sky behind it, so `Tone` can expose the one and not the other.
    pub light: Target,
    hdr: Target,
    depth: Target,
    map: Target,
    format: TextureFormat,
    layouts: Layouts,
    sampler: Sampler,
    pipelines: Option<[RenderPipeline; 2]>,
}

impl Transparent {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, map: Target) -> Self {
        let format = device.format(hdr);
        let light = device.target(TargetSpec {
            label: "sheer",
            format,
            extent: Extent::Screen,
        });
        let gpu = device.wgpu();
        let around = layout(
            gpu,
            "around",
            &[
                texture(0, TextureSampleType::Depth, TextureViewDimension::D2),
                texture(1, TextureSampleType::Depth, TextureViewDimension::D2Array),
                entry(
                    2,
                    ShaderStages::FRAGMENT,
                    BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                ),
            ],
        );
        let storage = BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let particles = entry(0, ShaderStages::VERTEX_FRAGMENT, storage);
        Self {
            light,
            hdr,
            depth,
            map,
            format,
            layouts: Layouts {
                scene: device.scene_layout().clone(),
                material: device.material_layout().clone(),
                effects: device.effects_layout().clone(),
                particles: layout(gpu, "particles", &[particles]),
                around,
            },
            sampler: shadow_sampler(gpu),
            pipelines: None,
        }
    }
}

fn pipelines(gpu: &wgpu::Device, format: TextureFormat, layouts: &Layouts) -> [RenderPipeline; 2] {
    let made = |label, own, group, mesh| {
        pipeline_into(
            gpu,
            Recipe {
                label,
                shader: wgsl(label, &[PLACE, EFFECTS, SHEER, own]),
                layouts: &[&layouts.scene, group, &layouts.effects, &layouts.around],
                mesh,
                cull: mesh.then_some(Face::Back),
                target: None,
                blend: Some(OVER_LIT),
                depth: Some(depth(false, CompareFunction::LessEqual)),
            },
            &[format, format],
        )
    };
    [
        made(
            "translucent",
            include_str!("../shaders/translucent.wgsl"),
            &layouts.material,
            true,
        ),
        made(
            "particles",
            include_str!("../shaders/particles.wgsl"),
            &layouts.particles,
            false,
        ),
    ]
}

impl Module for Transparent {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if !frame.features().transparent {
            return;
        }
        let [mesh, particle] = self
            .pipelines
            .get_or_insert_with(|| pipelines(frame.wgpu(), self.format, &self.layouts));
        let rows = bytemuck::cast_slice(frame.particles());
        let rows = frame
            .wgpu()
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("particles"),
                contents: if rows.is_empty() { &SPARE } else { rows },
                usage: wgpu::BufferUsages::STORAGE,
            });
        let particles = group(
            frame.wgpu(),
            &self.layouts.particles,
            &[rows.as_entire_binding()],
        );
        let around = group(
            frame.wgpu(),
            &self.layouts.around,
            &[
                BindingResource::TextureView(frame.view(self.depth)),
                BindingResource::TextureView(frame.view(self.map)),
                BindingResource::Sampler(&self.sampler),
            ],
        );
        let light = if frame.wrote(self.light) {
            Attach::keep(self.light)
        } else {
            Attach::clear(self.light)
        };
        let mut pass = frame.pass_into(
            "transparent",
            &[Attach::keep(self.hdr), light],
            Some(Attach::read(self.depth)),
        );
        pass.bind_scene(0);
        pass.bind_effects(2);
        pass.set_bind_group(3, &around, &[]);
        pass.draw_sheer(mesh, particle, &particles);
    }
}

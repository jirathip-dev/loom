use crate::recipe::{Binding, OVER, Recipe, filled, group, layout, pipeline, sampler};
use crate::{Attach, Decal, Device, Frame, Module, Target, TargetSpec};
use glam::Mat4;
use wgpu::{
    AddressMode, BindGroupLayout, BindingResource, BufferUsages, RenderPipeline, Sampler,
    TextureFormat,
};

const PAINT: TextureFormat = TextureFormat::Rgba8Unorm;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Row {
    place: Mat4,
    inverse: Mat4,
    colour: [f32; 4],
    soft: [f32; 4],
}

impl Row {
    fn new(decal: &Decal) -> Self {
        Self {
            place: decal.place,
            inverse: decal.place.inverse(),
            colour: decal.colour,
            soft: [decal.soft, 0.0, 0.0, 0.0],
        }
    }
}

/// The decals' albedo over each pixel of the prepass, which the lit pass mixes into the surface's own.
pub struct Decals {
    pub paint: Target,
    depth: Target,
    normal: Target,
    surface: BindGroupLayout,
    picture: BindGroupLayout,
    sampler: Sampler,
    pipeline: Option<RenderPipeline>,
}

impl Decals {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let paint = device.target(TargetSpec::screen("paint", PAINT));
        let gpu = device.wgpu();
        let surface = [Binding::Depth, Binding::Texels, Binding::Storage];
        let picture = [Binding::Filtered, Binding::Sampler];
        Self {
            paint,
            depth,
            normal,
            surface: layout(gpu, "decals", &surface),
            picture: layout(gpu, "picture", &picture),
            sampler: sampler(gpu, AddressMode::ClampToEdge),
            pipeline: None,
        }
    }
}

impl Module for Decals {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.decals().is_empty() {
            return;
        }
        let gpu = frame.wgpu();
        let pipeline = self.pipeline.get_or_insert_with(|| {
            let shader = wgpu::include_wgsl!("../shaders/decals.wgsl");
            let recipe = Recipe {
                layouts: &[frame.scene_layout(), &self.surface, &self.picture],
                cull: Some(wgpu::Face::Front),
                blend: Some(OVER),
                ..Recipe::fullscreen("decals", shader, PAINT)
            };
            pipeline(gpu, recipe)
        });
        let rows: Vec<Row> = frame.decals().iter().map(Row::new).collect();
        let rows = bytemuck::cast_slice(&rows);
        let rows = filled(gpu, "decals", rows, BufferUsages::STORAGE);
        let (depth, normal) = (frame.read(self.depth), frame.read(self.normal));
        let surface = [depth, normal, rows.as_entire_binding()];
        let surface = group(gpu, &self.surface, &surface);
        let mut last = 0;
        let runs: Vec<_> = frame
            .decals()
            .chunk_by(|a, b| a.texture == b.texture)
            .map(|run| {
                let picture = frame.texture(run.first().and_then(|decal| decal.texture));
                let picture = [
                    BindingResource::TextureView(picture),
                    BindingResource::Sampler(&self.sampler),
                ];
                let first = last;
                last += u32::try_from(run.len()).unwrap_or(0);
                (group(gpu, &self.picture, &picture), first..last)
            })
            .collect();
        let mut pass = frame.pass("decals", Some(Attach::clear(self.paint)), None);
        pass.set_pipeline(pipeline);
        pass.bind_scene(0);
        pass.set_bind_group(1, &surface, &[]);
        for (picture, range) in runs {
            pass.set_bind_group(2, &picture, &[]);
            pass.draw(0..36, range);
        }
    }
}

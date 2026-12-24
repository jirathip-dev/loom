use crate::recipe::{OVER, Recipe, entry, group, layout, pipeline, texture};
use crate::{Attach, Decal, Device, Extent, Frame, Module, Target, TargetSpec};
use glam::Mat4;
use std::ops::Range;
use wgpu::util::DeviceExt;
use wgpu::{
    BindGroupLayout, BindingResource, BindingType, Face, RenderPipeline, Sampler, ShaderStages,
    TextureFormat, TextureSampleType, TextureViewDimension,
};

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
    layout: BindGroupLayout,
    pipeline: Option<RenderPipeline>,
}

type Run = (wgpu::BindGroup, Range<u32>);

const PAINT: TextureFormat = TextureFormat::Rgba8Unorm;

impl Decals {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let paint = device.target(TargetSpec {
            label: "paint",
            format: PAINT,
            extent: Extent::Screen,
        });
        let gpu = device.wgpu();
        let float = |filterable| TextureSampleType::Float { filterable };
        let surface = layout(
            gpu,
            "decals",
            &[
                texture(0, TextureSampleType::Depth, TextureViewDimension::D2),
                texture(1, float(false), TextureViewDimension::D2),
                entry(
                    2,
                    ShaderStages::VERTEX_FRAGMENT,
                    BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        );
        let picture = layout(
            gpu,
            "picture",
            &[
                texture(0, float(true), TextureViewDimension::D2),
                entry(
                    1,
                    ShaderStages::FRAGMENT,
                    BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        );
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            paint,
            depth,
            normal,
            surface,
            picture,
            sampler,
            layout: device.scene_layout().clone(),
            pipeline: None,
        }
    }
}

fn runs(frame: &Frame<'_>, layout: &BindGroupLayout, sampler: &Sampler) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut first = 0;
    for run in frame.decals().chunk_by(|a, b| a.texture == b.texture) {
        let picture = frame.texture(run.first().and_then(|decal| decal.texture));
        let read = [
            BindingResource::TextureView(picture),
            BindingResource::Sampler(sampler),
        ];
        let last = first + u32::try_from(run.len()).unwrap_or(0);
        runs.push((group(frame.wgpu(), layout, &read), first..last));
        first = last;
    }
    runs
}

impl Module for Decals {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.decals().is_empty() {
            return;
        }
        let pipeline = self.pipeline.get_or_insert_with(|| {
            pipeline(
                frame.wgpu(),
                Recipe {
                    label: "decals",
                    shader: wgpu::include_wgsl!("../shaders/decals.wgsl"),
                    layouts: &[&self.layout, &self.surface, &self.picture],
                    mesh: false,
                    cull: Some(Face::Front),
                    target: Some(PAINT),
                    blend: Some(OVER),
                    depth: None,
                },
            )
        });
        let rows: Vec<Row> = frame.decals().iter().map(Row::new).collect();
        let rows = frame
            .wgpu()
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("decals"),
                contents: bytemuck::cast_slice(&rows),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let surface = group(
            frame.wgpu(),
            &self.surface,
            &[
                BindingResource::TextureView(frame.view(self.depth)),
                BindingResource::TextureView(frame.view(self.normal)),
                rows.as_entire_binding(),
            ],
        );
        let runs = runs(frame, &self.picture, &self.sampler);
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

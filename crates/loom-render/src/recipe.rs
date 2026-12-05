use crate::{Instance, Vertex};
use wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType,
    BufferBindingType, CompareFunction, DepthStencilState, Device, Face, RenderPipeline,
    ShaderModuleDescriptor, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
    VertexAttribute,
};

/// The one depth format: the prepass's depth, the shadow map and every pass that tests against them.
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;

const VERTEX_ATTRIBUTES: [VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4,
];
const INSTANCE_ATTRIBUTES: [VertexAttribute; 6] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4,
];

/// The vertex after an instance's blink and sway: `posed`, which every pass that draws the scene calls.
pub const PLACE: &str = include_str!("shaders/shared/place.wgsl");

/// The four stylised lighting terms as plain functions: wrap diffuse, the hemisphere's blend, the rim and the fuzz.
pub const STYLE: &str = include_str!("shaders/shared/style.wgsl");

/// A shader module from WGSL parts, joined in order.
#[must_use]
pub fn wgsl<'a>(label: &'a str, parts: &[&str]) -> ShaderModuleDescriptor<'a> {
    ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    }
}

/// A render pipeline over the one vertex layout, or over none for a fullscreen triangle.
pub struct Recipe<'a> {
    pub label: &'a str,
    pub shader: ShaderModuleDescriptor<'a>,
    pub layouts: &'a [&'a BindGroupLayout],
    pub mesh: bool,
    pub cull: Option<Face>,
    pub target: Option<TextureFormat>,
    pub blend: Option<wgpu::BlendState>,
    pub depth: Option<DepthStencilState>,
}

#[must_use]
pub fn uniform(binding: u32, visibility: ShaderStages) -> BindGroupLayoutEntry {
    entry(
        binding,
        visibility,
        BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    )
}

#[must_use]
pub fn texture(
    binding: u32,
    sample_type: TextureSampleType,
    view_dimension: TextureViewDimension,
) -> BindGroupLayoutEntry {
    entry(
        binding,
        ShaderStages::FRAGMENT,
        BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        },
    )
}

#[must_use]
pub fn entry(binding: u32, visibility: ShaderStages, ty: BindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    }
}

#[must_use]
pub fn layout(device: &Device, label: &str, entries: &[BindGroupLayoutEntry]) -> BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    })
}

/// A bind group over `resources`, bound in order from 0.
#[must_use]
pub fn group(
    device: &Device,
    layout: &BindGroupLayout,
    resources: &[BindingResource],
) -> BindGroup {
    let entries: Vec<wgpu::BindGroupEntry> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

/// A uniform buffer of one `vec4<f32>`, a module's settings written each frame.
#[must_use]
pub fn settings(device: &Device, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[must_use]
pub fn depth(write: bool, compare: CompareFunction) -> DepthStencilState {
    DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// A render pipeline from `recipe`, its shader's entry points `vs_main` and `fs_main`.
pub fn pipeline(device: &Device, recipe: Recipe) -> RenderPipeline {
    let shader = device.create_shader_module(recipe.shader);
    let layouts: Vec<Option<&BindGroupLayout>> = recipe.layouts.iter().copied().map(Some).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(recipe.label),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let buffers = [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>().try_into().unwrap_or(0),
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Instance>().try_into().unwrap_or(0),
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ];
    let targets = [recipe.target.map(|format| wgpu::ColorTargetState {
        format,
        blend: recipe.blend,
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(recipe.label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if recipe.mesh { &buffers } else { &[] },
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: recipe.cull,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: recipe.depth,
        multisample: wgpu::MultisampleState::default(),
        fragment: recipe.target.map(|_| wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

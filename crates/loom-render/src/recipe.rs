mod figures;
mod passes;
mod step;
mod surface;

pub use figures::{COAT, STRAND_BYTES, coated, skinned};
pub use passes::*;
pub use step::*;
pub use surface::*;

use crate::{GpuError, Instance, Vertex};
use std::fmt::Display;
use wgpu::util::DeviceExt;
use wgpu::{
    AddressMode, BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType,
    BlendState, Buffer, BufferBindingType, BufferUsages, CompareFunction, ComputePipeline,
    DepthStencilState, Device, FilterMode, Queue, RenderPipeline, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderModuleDescriptor, ShaderStages, Texture, TextureFormat,
    TextureSampleType, TextureUsages, TextureView, TextureViewDimension, VertexAttribute,
    VertexBufferLayout, VertexStepMode,
};

/// The one depth format: the prepass's depth, the shadow map and every pass that tests against them.
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// The format of the lit image and of every target its light is blended in.
pub const HDR: TextureFormat = TextureFormat::Rgba16Float;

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

/// The exposure's measurement as WGSL, over the `in_view` a shader gives it: how much each pixel counts.
pub const MEASURE: &str = include_str!("shaders/shared/measure.wgsl");

/// The effects uniform and the visibility mask as WGSL: the cutaway's `cut` and the mask's `veiled`. The shader binds `effects`, `sight`, `sight_sampler` and `frame`.
pub const EFFECTS: &str = include_str!("shaders/shared/effects.wgsl");

/// What the lit pass calls for a scene with no effects: every hook returns what it was given.
pub const LIT_PLAIN: &str = include_str!("shaders/shared/lit_plain.wgsl");

/// What the lit pass calls for a scene with effects, after `EFFECTS`: decals, lamp shadows and the mask.
pub const LIT_EFFECTS: &str = include_str!("shaders/shared/lit_effects.wgsl");

/// What the transparent pass's two shaders share, after `EFFECTS`: the sun's shadow, the haze and the two targets.
pub const SHEER: &str = include_str!("shaders/shared/sheer.wgsl");

/// What every `Recipe::screen` shader shares, after `EFFECTS`: the covering triangle and `place_of`, a pixel's place in the world.
pub const SCREEN: &str = include_str!("shaders/shared/screen.wgsl");

const LEFT: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Zero,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// Adds light to a target and leaves its alpha.
pub const ADD: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        ..LEFT
    },
    alpha: LEFT,
};

/// Everything in front of a mesh added back to front: a premultiplied colour, its alpha 0 where it only adds light.
pub const OVER: wgpu::BlendState = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;

/// `OVER`, but the target keeps its own alpha: in the lit image that is 1 for a surface and 0 for the sky.
pub const OVER_LIT: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent::OVER,
    alpha: LEFT,
};

/// A shader module from WGSL parts, joined in order.
#[must_use]
pub fn wgsl<'a>(label: &'a str, parts: &[&str]) -> ShaderModuleDescriptor<'a> {
    ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    }
}

/// What a shader reads at one binding of a group: a colour texture `Filtered` through a `Sampler` or by its `Texels`, a depth map through `Compare`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Uniform,
    Storage,
    Filtered,
    Texels,
    Depth,
    DepthLayers,
    Sampler,
    Compare,
}

impl Binding {
    fn ty(self) -> BindingType {
        let buffer = |ty| BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = |sample_type, view_dimension| BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        };
        let float = |filterable| {
            let sample_type = TextureSampleType::Float { filterable };
            texture(sample_type, TextureViewDimension::D2)
        };
        match self {
            Self::Uniform => buffer(BufferBindingType::Uniform),
            Self::Storage => buffer(BufferBindingType::Storage { read_only: true }),
            Self::Filtered => float(true),
            Self::Texels => float(false),
            Self::Depth => texture(TextureSampleType::Depth, TextureViewDimension::D2),
            Self::DepthLayers => texture(TextureSampleType::Depth, TextureViewDimension::D2Array),
            Self::Sampler => BindingType::Sampler(SamplerBindingType::Filtering),
            Self::Compare => BindingType::Sampler(SamplerBindingType::Comparison),
        }
    }
}

/// The layout of a bind group that reads `bindings`, counted from 0.
#[must_use]
pub fn layout(device: &Device, label: &str, bindings: &[Binding]) -> BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(bindings)
        .map(|(binding, reads)| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: reads.ty(),
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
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

/// An empty buffer of `size` bytes.
#[must_use]
pub fn buffer(device: &Device, label: &str, size: u64, usage: BufferUsages) -> Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

/// A uniform buffer that holds one `T`, written each frame.
#[must_use]
pub fn uniform<T>(device: &Device, label: &str) -> Buffer {
    let size = size_of::<T>().try_into().unwrap_or(0);
    buffer(
        device,
        label,
        size,
        BufferUsages::UNIFORM | BufferUsages::COPY_DST,
    )
}

/// A buffer made with its `contents`.
#[must_use]
pub fn filled(device: &Device, label: &str, contents: &[u8], usage: BufferUsages) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

/// A linear sampler, `address` telling it what lies past a texture's edge.
#[must_use]
pub fn sampler(device: &Device, address: AddressMode) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..SamplerDescriptor::default()
    })
}

/// The comparison sampler every shadow map is read with.
#[must_use]
pub fn shadow_sampler(device: &Device) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        compare: Some(CompareFunction::LessEqual),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..SamplerDescriptor::default()
    })
}

/// A size in texels as one layer, each side at least 1.
#[must_use]
pub fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    }
}

/// An empty 2D texture that `write` fills and a shader reads.
#[must_use]
pub fn image(device: &Device, label: &str, format: TextureFormat, size: (u32, u32)) -> Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent(size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Replaces every texel of `texture` with `texels`, row by row from the top left with no padding.
pub fn write(queue: &Queue, texture: &Texture, texels: &[u8]) {
    let texel = texture.format().block_copy_size(None).unwrap_or(0);
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(texture.width() * texel),
        rows_per_image: None,
    };
    queue.write_texture(texture.as_image_copy(), texels, layout, texture.size());
}

/// The view of a new 2D texture holding `texels`.
#[must_use]
pub fn upload_2d(
    device: &Device,
    queue: &Queue,
    label: &str,
    format: TextureFormat,
    (texels, size): (&[u8], (u32, u32)),
) -> TextureView {
    let texture = image(device, label, format, size);
    write(queue, &texture, texels);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

pub(crate) fn failed(why: impl Display) -> GpuError {
    GpuError::Readback(why.to_string())
}

/// Waits for the submitted work and reads a `MAP_READ` buffer back.
pub fn readback<T: bytemuck::AnyBitPattern>(
    device: &Device,
    buffer: &Buffer,
) -> Result<Vec<T>, GpuError> {
    let (sent, mapped) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        sent.send(result).ok();
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(failed)?;
    mapped.recv().map_err(failed)?.map_err(failed)?;
    let view = buffer.get_mapped_range(..).map_err(failed)?;
    Ok(bytemuck::cast_slice::<u8, T>(&view).to_vec())
}

/// Reads a `COPY_SRC` texture of four bytes a texel back, row by row from the top left.
pub fn read_texture(
    device: &Device,
    queue: &Queue,
    texture: &Texture,
) -> Result<Vec<u8>, GpuError> {
    let size = texture.size();
    let row = size.width * 4;
    let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = u64::from(padded) * u64::from(size.height);
    let usage = BufferUsages::COPY_DST | BufferUsages::MAP_READ;
    let copy = buffer(device, "readback", bytes, usage);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(padded),
        rows_per_image: None,
    };
    let into = wgpu::TexelCopyBufferInfo {
        buffer: &copy,
        layout,
    };
    encoder.copy_texture_to_buffer(texture.as_image_copy(), into, size);
    queue.submit([encoder.finish()]);
    let [row, padded] = [row, padded].map(|n| usize::try_from(n).unwrap_or(0));
    let lines = readback::<u8>(device, &copy)?;
    let mut pixels = Vec::with_capacity(lines.len());
    for line in lines.chunks(padded) {
        pixels.extend_from_slice(line.get(..row).unwrap_or(line));
    }
    Ok(pixels)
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

/// A render pipeline over the one vertex layout, or over none for a fullscreen triangle.
#[derive(Clone)]
pub struct Recipe<'a> {
    pub label: &'static str,
    pub shader: ShaderModuleDescriptor<'a>,
    pub layouts: &'a [&'a BindGroupLayout],
    pub mesh: bool,
    pub cull: Option<wgpu::Face>,
    pub target: Option<TextureFormat>,
    pub blend: Option<BlendState>,
    pub depth: Option<DepthStencilState>,
}

impl<'a> Recipe<'a> {
    /// A triangle over the whole of a `target`, which it replaces: no layouts, blend or depth.
    #[must_use]
    pub fn fullscreen(
        label: &'static str,
        shader: ShaderModuleDescriptor<'a>,
        target: TextureFormat,
    ) -> Self {
        Self {
            label,
            shader,
            layouts: &[],
            mesh: false,
            cull: None,
            target: Some(target),
            blend: None,
            depth: None,
        }
    }

    /// `fullscreen` from the fragment shader alone, after `EFFECTS` and `SCREEN`, for a pass with `Shared::Effects`.
    #[must_use]
    pub fn screen(label: &'static str, shader: &str, target: TextureFormat) -> Self {
        Self::fullscreen(label, wgsl(label, &[EFFECTS, SCREEN, shader]), target)
    }

    /// The scene's draws, their back faces culled, tested against a depth.
    #[must_use]
    pub fn mesh(
        label: &'static str,
        shader: ShaderModuleDescriptor<'a>,
        target: TextureFormat,
        depth: DepthStencilState,
    ) -> Self {
        Self {
            mesh: true,
            cull: Some(wgpu::Face::Back),
            depth: Some(depth),
            ..Self::fullscreen(label, shader, target)
        }
    }
}

/// A render pipeline from `recipe`, its shader's entry points `vs_main` and `fs_main`.
#[must_use]
pub fn pipeline(device: &Device, recipe: Recipe) -> RenderPipeline {
    let target = recipe.target;
    pipeline_into(device, recipe, target.as_slice())
}

/// `pipeline` into `formats` in place of the recipe's one target, each blended the same way.
#[must_use]
pub fn pipeline_into(device: &Device, recipe: Recipe, formats: &[TextureFormat]) -> RenderPipeline {
    let buffers = if recipe.mesh {
        placed().map(Some).to_vec()
    } else {
        Vec::new()
    };
    let shape = Shape {
        entry: "vs_main",
        topology: wgpu::PrimitiveTopology::TriangleList,
        buffers: &buffers,
    };
    shaped(device, recipe, formats, &shape)
}

/// What a pipeline of `shaped` starts from: its vertex shader's entry point, how vertices join and the buffers they come from.
pub struct Shape<'a> {
    pub entry: &'a str,
    pub topology: wgpu::PrimitiveTopology,
    pub buffers: &'a [Option<VertexBufferLayout<'a>>],
}

/// A vertex buffer of rows of `size` bytes, one a vertex or one an instance.
#[must_use]
pub fn rows(
    size: usize,
    step_mode: VertexStepMode,
    attributes: &[VertexAttribute],
) -> VertexBufferLayout<'_> {
    VertexBufferLayout {
        array_stride: size.try_into().unwrap_or(0),
        step_mode,
        attributes,
    }
}

fn placed() -> [VertexBufferLayout<'static>; 2] {
    [
        rows(
            size_of::<Vertex>(),
            VertexStepMode::Vertex,
            &VERTEX_ATTRIBUTES,
        ),
        rows(
            size_of::<Instance>(),
            VertexStepMode::Instance,
            &INSTANCE_ATTRIBUTES,
        ),
    ]
}

/// A compute pipeline from `entry` of a shader, its layout read from the shader.
#[must_use]
pub fn compute(device: &Device, shader: ShaderModuleDescriptor, entry: &str) -> ComputePipeline {
    let label = shader.label;
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label,
        layout: None,
        module: &device.create_shader_module(shader),
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

/// `pipeline_into` for vertices of another `shape` than the scene's; `recipe.mesh` is not read.
#[must_use]
pub fn shaped(
    device: &Device,
    recipe: Recipe,
    formats: &[TextureFormat],
    shape: &Shape,
) -> RenderPipeline {
    let shader = device.create_shader_module(recipe.shader);
    let layouts: Vec<Option<&BindGroupLayout>> = recipe.layouts.iter().copied().map(Some).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(recipe.label),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let targets: Vec<_> = formats
        .iter()
        .map(|&format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: recipe.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
        .collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(recipe.label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(shape.entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: shape.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: shape.topology,
            cull_mode: recipe.cull,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: recipe.depth,
        multisample: wgpu::MultisampleState::default(),
        fragment: (!targets.is_empty()).then(|| wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

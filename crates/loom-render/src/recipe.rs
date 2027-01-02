mod figures;
mod levels;
mod moved;
mod passes;
mod readback;
mod step;
mod surface;

pub use figures::{COAT, STRAND_BYTES, coated, skinned};
pub use levels::upload_levels;
pub use moved::{Shift, moved, moved_coat};
pub use passes::*;
pub use readback::*;
pub use step::*;
pub use surface::*;

use crate::{Instance, Vertex};
use wgpu::util::DeviceExt;
use wgpu::{
    AddressMode, BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType,
    BlendState, Buffer, BufferBindingType, BufferUsages, CompareFunction, ComputePipeline,
    DepthStencilState, Device, FilterMode, MipmapFilterMode, Queue, RenderPipeline, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderModuleDescriptor, ShaderStages, Texture,
    TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDimension,
    VertexAttribute, VertexBufferLayout, VertexStepMode,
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

/// The vertex after an instance's blink and sway: `posed`, which every pass that draws the scene calls. Its `life` is the direction of the lean as an angle from the mesh's z towards its x, how far it leans, and the blink.
pub const PLACE: &str = include_str!("shaders/shared/place.wgsl");

/// How far each pixel moved since the last frame, beyond what the eye's own movement explains, as WGSL after `EFFECTS`: `went`, which a vertex shader gives a place now and then, and the fragment shader.
pub const MOTION: &str = include_str!("shaders/shared/motion.wgsl");

/// The four stylised lighting terms as plain functions: wrap diffuse, the hemisphere's blend, the rim and the fuzz.
pub const STYLE: &str = include_str!("shaders/shared/style.wgsl");

/// Skin and hair as the lit pass draws them: `flesh` and `hair`, after the lit shader, whose light and shadow they use.
pub const LIVING: &str = include_str!("shaders/shared/living.wgsl");
/// Surfaces coloured as a drawing is.
pub const CEL: &str = include_str!("shaders/shared/cel.wgsl");

/// The exposure's measurement as WGSL, over the `in_view` a shader gives it: how much each pixel counts.
pub const MEASURE: &str = include_str!("shaders/shared/measure.wgsl");

/// The effects uniform and the visibility mask as WGSL: the cutaway's `cut` and the mask's `veiled`. The shader binds `effects`, `sight`, `sight_sampler` and `frame`.
pub const EFFECTS: &str = include_str!("shaders/shared/effects.wgsl");

/// What the lit pass calls for a scene with no effects: every hook returns what it was given.
pub const LIT_PLAIN: &str = include_str!("shaders/shared/lit_plain.wgsl");

/// What the lit pass calls for a scene with effects, after `EFFECTS`: decals, lamp shadows and the mask.
pub const LIT_EFFECTS: &str = include_str!("shaders/shared/lit_effects.wgsl");

/// The sun's contact shadows, which `LIT_EFFECTS` needs beside it unless it has `LIT_TRACED`.
pub const LIT_CONTACT: &str = include_str!("shaders/shared/lit_contact.wgsl");

/// The sun's whole shadow read from a target as large as the screen, in place of `LIT_CONTACT`, with the shadow map at binding 9 for the light that goes round or through skin.
pub const LIT_TRACED: &str = include_str!("shaders/shared/lit_traced.wgsl");

/// What the lit pass calls for a scene without weather: every hook returns what it was given.
pub const WEATHER_NONE: &str = include_str!("shaders/shared/weather_none.wgsl");

/// What the lit pass calls for a scene with weather, after `LIT_EFFECTS`: wet ground, puddles, rings and lying snow. `HOLDS`, declared before it, is how well the surface keeps them.
pub const WEATHER: &str = include_str!("shaders/shared/weather.wgsl");

/// What the transparent pass's two shaders share, after `EFFECTS`: the sun's shadow, the haze and the two targets.
pub const SHEER: &str = include_str!("shaders/shared/sheer.wgsl");

/// The sky in every direction as WGSL, with the scene it reads at group 0: `sky_towards`.
pub const HEAVENS: &str = include_str!("shaders/shared/heavens.wgsl");

/// What every `Recipe::screen` shader shares, after `EFFECTS`: the covering triangle and `place_of`, a pixel's place in the world.
pub const SCREEN: &str = include_str!("shaders/shared/screen.wgsl");

/// The vertex shader of a triangle over the target with its uv, and `tented`, the nine texels around a place weighed as a tent.
pub const TENT: &str = include_str!("shaders/shared/tent.wgsl");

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
    /// As an entry of a layout that `layout` does not make.
    #[must_use]
    pub fn ty(self) -> BindingType {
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
        BufferUsages::UNIFORM.union(BufferUsages::COPY_DST),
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

fn linear(address: AddressMode, compare: Option<CompareFunction>) -> SamplerDescriptor<'static> {
    SamplerDescriptor {
        label: None,
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: address,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        lod_min_clamp: 0.0,
        lod_max_clamp: 32.0,
        compare,
        anisotropy_clamp: 1,
        border_color: None,
    }
}

/// A linear sampler, `address` telling it what lies past a texture's edge.
#[must_use]
pub fn sampler(device: &Device, address: AddressMode) -> Sampler {
    device.create_sampler(&linear(address, None))
}

/// The comparison sampler every shadow map is read with.
#[must_use]
pub fn shadow_sampler(device: &Device) -> Sampler {
    let compare = Some(CompareFunction::LessEqual);
    device.create_sampler(&linear(AddressMode::ClampToEdge, compare))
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
        usage: TextureUsages::TEXTURE_BINDING
            .union(TextureUsages::COPY_DST)
            .union(TextureUsages::COPY_SRC),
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

fn corners(attributes: &[VertexAttribute]) -> VertexBufferLayout<'_> {
    rows(size_of::<Vertex>(), VertexStepMode::Vertex, attributes)
}

fn placed() -> [VertexBufferLayout<'static>; 2] {
    let size = size_of::<Instance>();
    let instances = rows(size, VertexStepMode::Instance, &INSTANCE_ATTRIBUTES);
    [corners(&VERTEX_ATTRIBUTES), instances]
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
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: recipe.cull,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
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

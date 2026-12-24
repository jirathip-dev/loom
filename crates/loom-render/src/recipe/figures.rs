use super::{Recipe, Shape, placed, shaped};
use crate::Vertex;
use wgpu::{Device, PrimitiveTopology, RenderPipeline, VertexAttribute, VertexStepMode};

/// How many bytes one combed fibre takes.
pub const STRAND_BYTES: usize = 64;

/// A fibre's ribbon as WGSL: the `Strand` a pass reads and `ribbon`, which every pass that draws fibres calls.
pub const COAT: &str = include_str!("../shaders/figures/ribbon.wgsl");

const REST_ATTRIBUTES: [VertexAttribute; 2] =
    wgpu::vertex_attr_array![10 => Float32x3, 11 => Float32x3];
const STRAND_ATTRIBUTES: [VertexAttribute; 9] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Snorm8x4, 4 => Float16x2, 5 => Float32x4,
    6 => Float16x4, 7 => Unorm8x4, 8 => Float32,
];

/// A pipeline from `recipe` for `Pass::draw_skinned`: its entry point `vs_skinned` also reads the unbent place and normal, at locations 10 and 11. Any other pipeline draws a skinned mesh bent too, but cannot tell where its surface was at rest.
#[must_use]
pub fn skinned(device: &Device, recipe: Recipe) -> RenderPipeline {
    let [mesh, instance] = placed();
    let rest = wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>().try_into().unwrap_or(0),
        step_mode: VertexStepMode::Vertex,
        attributes: &REST_ATTRIBUTES,
    };
    let shape = Shape {
        entry: "vs_skinned",
        topology: PrimitiveTopology::TriangleList,
        buffers: &[Some(mesh), Some(instance), Some(rest)],
    };
    let target = recipe.target;
    shaped(device, recipe, target.as_slice(), &shape)
}

/// A pipeline from `recipe` for `Pass::draw_coats`: its entry point `vs_coat` reads a `Strand` and the vertex index.
#[must_use]
pub fn coated(device: &Device, recipe: Recipe) -> RenderPipeline {
    let strands = wgpu::VertexBufferLayout {
        array_stride: STRAND_BYTES.try_into().unwrap_or(0),
        step_mode: VertexStepMode::Instance,
        attributes: &STRAND_ATTRIBUTES,
    };
    let shape = Shape {
        entry: "vs_coat",
        topology: PrimitiveTopology::TriangleStrip,
        buffers: &[Some(strands)],
    };
    let target = recipe.target;
    shaped(device, recipe, target.as_slice(), &shape)
}

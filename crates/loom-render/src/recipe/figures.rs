use super::{Recipe, Shape, corners, placed, rows, shaped};
use wgpu::{Device, PrimitiveTopology, RenderPipeline, VertexAttribute, VertexStepMode};

/// How many bytes one combed fibre takes.
pub const STRAND_BYTES: usize = 64;

/// A fibre's ribbon as WGSL: the `Strand` a pass reads and `ribbon`, which every pass that draws fibres calls.
pub const COAT: &str = include_str!("../shaders/figures/ribbon.wgsl");

const REST_ATTRIBUTES: [VertexAttribute; 2] =
    wgpu::vertex_attr_array![10 => Float32x3, 11 => Float32x3];
pub(super) const STRAND_ATTRIBUTES: [VertexAttribute; 9] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Snorm8x4, 4 => Float16x2, 5 => Float32x4,
    6 => Float16x4, 7 => Unorm8x4, 8 => Snorm8x4,
];

/// A pipeline from `recipe` for `Pass::draw_skinned`: its entry point `vs_skinned` also reads the unbent place and normal, at locations 10 and 11. Any other pipeline draws a skinned mesh bent too, but cannot tell where its surface was at rest.
#[must_use]
pub fn skinned(device: &Device, recipe: Recipe) -> RenderPipeline {
    let [mesh, instance] = placed();
    let shape = Shape {
        entry: "vs_skinned",
        topology: PrimitiveTopology::TriangleList,
        buffers: &[Some(mesh), Some(instance), Some(corners(&REST_ATTRIBUTES))],
    };
    let target = recipe.target;
    shaped(device, recipe, target.as_slice(), &shape)
}

/// A pipeline from `recipe` for `Pass::draw_coats`: its entry point `vs_coat` reads a `Strand` and the vertex index. A ribbon shows both its sides, whatever `recipe` culls.
#[must_use]
pub fn coated(device: &Device, recipe: Recipe) -> RenderPipeline {
    ribbons(device, recipe, &[&STRAND_ATTRIBUTES])
}

pub(super) fn ribbons(
    device: &Device,
    recipe: Recipe,
    strands: &[&'static [VertexAttribute]],
) -> RenderPipeline {
    let strand =
        |own: &&'static [VertexAttribute]| Some(rows(STRAND_BYTES, VertexStepMode::Instance, own));
    let buffers: Vec<_> = strands.iter().map(strand).collect();
    let shape = Shape {
        entry: "vs_coat",
        topology: PrimitiveTopology::TriangleStrip,
        buffers: &buffers,
    };
    let target = recipe.target;
    let recipe = Recipe {
        cull: None,
        ..recipe
    };
    shaped(device, recipe, target.as_slice(), &shape)
}

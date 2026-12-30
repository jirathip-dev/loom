use super::figures::{STRAND_ATTRIBUTES, ribbons};
use super::{Recipe, Shape, VERTEX_ATTRIBUTES, corners, rows, shaped};
use crate::Instance;
use glam::Mat4;
use wgpu::{Device, PrimitiveTopology, RenderPipeline, VertexAttribute, VertexStepMode};

const SHIFT_ATTRIBUTES: [VertexAttribute; 10] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
    9 => Float32x4, 10 => Float32x4, 11 => Float32x4, 12 => Float32x4, 13 => Float32x4,
];
const WAS_ATTRIBUTES: [VertexAttribute; 2] =
    wgpu::vertex_attr_array![14 => Float32x3, 15 => Float32x3];
const ROOT_ATTRIBUTES: [VertexAttribute; 1] = wgpu::vertex_attr_array![9 => Float32x4];

/// The place and the `life` of an instance, as `PLACE` reads them, in this frame and in the last.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Shift {
    pub place: Mat4,
    pub life: [f32; 4],
    pub was_place: Mat4,
    pub was_life: [f32; 4],
}

impl Shift {
    #[must_use]
    pub fn new(now: &Instance, was: &Instance) -> Self {
        let life = |one: &Instance| [one.wobble, one.sway, one.blink, one.pad];
        Self {
            place: now.place,
            life: life(now),
            was_place: was.place,
            was_life: life(was),
        }
    }
}

/// A pipeline from `recipe` for `Pass::draw_moved`: its entry point `vs_main` reads the mesh, a `Shift` from location 4, and at 14 and 15 the vertex's place and normal in the last frame.
#[must_use]
pub fn moved(device: &Device, recipe: Recipe) -> RenderPipeline {
    let size = size_of::<Shift>();
    let shift = rows(size, VertexStepMode::Instance, &SHIFT_ATTRIBUTES);
    let buffers = [corners(&VERTEX_ATTRIBUTES), shift, corners(&WAS_ATTRIBUTES)];
    let shape = Shape {
        entry: "vs_main",
        topology: PrimitiveTopology::TriangleList,
        buffers: &buffers.map(Some),
    };
    let target = recipe.target;
    shaped(device, recipe, target.as_slice(), &shape)
}

/// A pipeline from `recipe` for `Pass::draw_moved_coats`: `coated`, and at location 9 where the fibre's root was in the last frame.
#[must_use]
pub fn moved_coat(device: &Device, recipe: Recipe) -> RenderPipeline {
    ribbons(device, recipe, &[&STRAND_ATTRIBUTES, &ROOT_ATTRIBUTES])
}

pub(crate) mod basic;
mod bytes;
pub(crate) mod carve;
pub(crate) mod hull;
#[cfg(test)]
mod tests;
pub(crate) mod wild;

pub use basic::sheet;
pub use bytes::{mesh, mesh_from_bytes, mesh_to_bytes};

/// Vertices and the triangles between them.
pub type Mesh = (Vec<loom_render::Vertex>, Vec<u32>);

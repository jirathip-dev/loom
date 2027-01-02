#![deny(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

mod cel;
mod clock;
mod coat;
mod develop;
mod device;
mod effects;
mod emitter;
mod fibres;
mod figure;
mod gpu;
mod half;
#[cfg(kani)]
mod invariant_proofs;
#[cfg(kani)]
mod kani_proofs;
mod living;
mod look;
mod material;
mod modules;
mod pace;
#[cfg(kani)]
mod pbr_proofs;
mod pick;
mod rays;
pub mod recipe;
mod scene;
mod sdf;
mod stream;
mod touch;
mod weather;
mod wind;

pub use cel::{Cel, outline};
pub use coat::*;
pub use develop::{Exposed, Settings};
pub use device::*;
pub use effects::*;
pub use emitter::*;
pub use fibres::*;
pub use figure::*;
pub use glam::{Mat4, Vec2, Vec3};
pub use gpu::*;
pub use living::*;
pub use look::*;
pub use material::*;
pub use modules::*;
pub use pace::*;
pub use pick::*;
pub use rays::*;
pub use scene::*;
pub use sdf::*;
pub use stream::*;
pub use touch::*;
pub use weather::Weather;
pub use wgpu;
pub use wind::*;

/// One corner of a mesh: the single vertex layout every mesh uses.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub colour: [u8; 4],
}

/// A mesh uploaded to one `Gpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(usize);

/// A texture uploaded to one `Gpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct TextureId(usize);

/// A material made on one `Gpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialId(usize);

/// A coat of fibres uploaded to one `Gpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CoatId(usize);

/// What one frame cost; `gpu_ms` is how long its submit waited for the GPU, about nothing on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    pub cpu_ms: f32,
    pub gpu_ms: f32,
    pub draws: u32,
    pub triangles: u32,
}

fn milliseconds(took: std::time::Duration) -> f32 {
    took.as_secs_f32() * 1000.0
}

/// Why the GPU could not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    NoAdapter(String),
    NoDevice(String),
    NoSurface(String),
    FreedMesh(MeshId),
    UnknownMaterial(MaterialId),
    UnknownCoat(CoatId),
    OtherGpu,
    Readback(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no GPU adapter: {why}"),
            Self::NoDevice(why) => write!(f, "no GPU device: {why}"),
            Self::NoSurface(why) => write!(f, "no window surface: {why}"),
            Self::FreedMesh(mesh) => write!(f, "{mesh:?} was freed"),
            Self::UnknownMaterial(material) => write!(f, "{material:?} is not on this GPU"),
            Self::UnknownCoat(coat) => write!(f, "{coat:?} is not on this GPU, or was freed"),
            Self::OtherGpu => write!(f, "this was made on another GPU"),
            Self::Readback(why) => write!(f, "reading the frame back failed: {why}"),
        }
    }
}

impl std::error::Error for GpuError {}

#[cfg(test)]
#[path = "../../loom-core/tests/core/cases.rs"]
mod cases;

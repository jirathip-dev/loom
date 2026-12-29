#![forbid(unsafe_code)]

mod bound;
mod brushes;
mod cutout;
pub mod grain;
pub mod parts;
mod shape;
pub mod sight;
pub mod surface;
#[cfg(test)]
mod tests;
pub mod units;

pub use brushes::{Brushes, Shape, Stencil, tr};
pub use cutout::cut_out;
pub use shape::{Mesh, mesh, mesh_from_bytes, mesh_to_bytes, sheet};
pub use sight::Sight;
pub use surface::Surface;

#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

mod axis;
mod boxes;
mod fill;
mod list;
mod make;
mod meet;
mod mesh;
mod number;
mod plane;
mod solid;
mod wide;

pub use axis::Axis;
pub use make::circle;
pub use mesh::{Mesh, Report};
pub use solid::{Solid, SolidError};

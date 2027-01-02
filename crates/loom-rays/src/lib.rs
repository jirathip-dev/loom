#![deny(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

#[cfg(any(target_family = "wasm", target_os = "ios"))]
compile_error!("loom-rays traces a game's light: it does not build for the web or for iOS (R13)");

mod bends;
mod clean;
mod later;
mod live;
mod lost;
mod open;
mod quality;
mod scene;
mod shadows;
mod shapes;
mod stages;
#[cfg(test)]
mod tests;
mod ticket;
mod times;
mod traced;

pub use clean::Reads;
pub use live::Live;
pub use lost::Lost;
pub use open::{Rays, offscreen, on_window};
pub use quality::{Effects, Quality};
pub use shadows::Cast;
pub use times::Times;
pub use traced::Traced;

use shadows::Shadows;

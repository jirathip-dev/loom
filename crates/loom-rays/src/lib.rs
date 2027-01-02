#![deny(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

#[cfg(any(target_family = "wasm", target_os = "ios"))]
compile_error!("loom-rays traces a game's light: it does not build for the web or for iOS (R13)");

mod bends;
mod live;
mod lost;
mod open;
mod scene;
mod shadows;
mod shapes;
#[cfg(test)]
mod tests;
mod ticket;

pub use live::Live;
pub use lost::Lost;
pub use open::{Rays, offscreen, on_window};
pub use shadows::{Cast, Shadows};

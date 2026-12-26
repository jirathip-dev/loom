#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; UiError names its failures"
)]

#[cfg(feature = "dev")]
mod dev;
mod hud;
#[cfg(kani)]
mod invariant_proofs;
mod layout;
mod list;
mod look;
mod paper;
mod ui;

#[cfg(feature = "dev")]
pub use dev::*;
pub use hud::*;
pub use layout::*;
pub use list::*;
pub use look::*;
pub use paper::*;
pub use taffy;
pub use ui::*;

/// Why the HUD could not lay out or draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiError {
    Layout(String),
    Text(String),
    Skin(String),
}

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Layout(why) => write!(f, "the layout failed: {why}"),
            Self::Text(why) => write!(f, "the text could not be prepared: {why}"),
            Self::Skin(why) => write!(f, "the skin image is invalid: {why}"),
        }
    }
}

impl std::error::Error for UiError {}

fn float(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

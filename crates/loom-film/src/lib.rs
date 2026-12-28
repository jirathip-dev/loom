#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

mod board;
mod camera;
mod draw;
mod export;
mod film;
mod number;
mod shutter;
mod sound;
mod title;

pub use camera::{Camera, Move, soft};
pub use draw::Still;
pub use export::Export;
pub use film::{Film, FilmError, Moment, Shot};
pub use shutter::{Opened, Shutter};
pub use sound::{Cue, Plays};
pub use title::Title;

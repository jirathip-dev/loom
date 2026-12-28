#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

mod board;
mod camera;
mod colour;
mod compare;
mod draw;
mod export;
mod exr;
mod film;
mod maker;
mod number;
mod print;
mod raw;
mod record;
mod shutter;
mod sound;
mod title;

pub use camera::{Camera, Move, soft};
pub use compare::{Difference, Limit, Repeat};
pub use draw::Still;
pub use export::Export;
pub use exr::exr_size;
pub use film::{Film, FilmError, Moment, Shot};
pub use maker::{MACHINE, Maker, OS};
pub use print::Fingerprint;
pub use raw::Raw;
pub use record::{FFMPEG, Needs, Record, RecordError, video_tool};
pub use shutter::{Opened, Shutter};
pub use sound::{Cue, Plays};
pub use title::Title;

/// The commit of loom that this was built from, with a fingerprint of what was changed in no commit then: for `Record::commits`. It stays as it is when the checkout moves on, and is empty if this was built outside a checkout of loom.
pub const SOURCE: &str = env!("LOOM_SOURCE");

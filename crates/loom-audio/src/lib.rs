#![forbid(unsafe_code)]

mod drone;
mod level;
/// How some stock materials sound, as tables for [`Touches::add`]; a caller's own is another table.
pub mod materials;
mod mixer;
mod output;
mod place;
mod recipe;
pub mod rows;
mod song;
mod speaker;
mod synth;
mod touch;
mod voice;
mod wav;

pub use drone::Drone;
pub use mixer::{BusId, Mixer, Play, SoundId, VoiceId};
pub use output::{Output, Status};
pub use place::{Listener, Place};
pub use recipe::{Envelope, Filter, Layer, Pass, Recipe, Source, Sway, Wave};
pub use song::{Part, Song, chord};
pub use speaker::Speaker;
pub use touch::{Contact, Material, MaterialId, Says, Touch, Touches};
pub use wav::wav;

#[cfg(test)]
#[path = "../../loom-core/tests/core/cases.rs"]
mod cases;

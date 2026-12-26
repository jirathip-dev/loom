#![forbid(unsafe_code)]

mod drone;
mod level;
mod mixer;
mod output;
mod place;
mod recipe;
pub mod rows;
mod song;
mod speaker;
mod synth;
mod voice;
mod wav;

pub use drone::Drone;
pub use mixer::{BusId, Mixer, Play, SoundId, VoiceId};
pub use output::{Output, Status};
pub use place::{Listener, Place};
pub use recipe::{Envelope, Filter, Layer, Pass, Recipe, Source, Sway, Wave};
pub use song::{Part, Song, chord};
pub use speaker::Speaker;
pub use wav::wav;

#[cfg(test)]
#[path = "../../loom-core/tests/core/cases.rs"]
mod cases;

#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error says in words what went wrong"
)]

mod game;
mod guard;
mod live;
mod log;
mod look;
mod play;
mod png;
mod shorten;
mod tool;
mod wander;
mod words;

pub use game::{Failed, Game, Log};
pub use log::text;
pub use look::{Picture, look};
pub use play::{Fault, How, Played, Replayed, Stand, play, replay};
pub use tool::{Disk, answer, main};
pub use wander::{Found, Wander, Wandered, wander};

use loom_core::{HashReport, InputLog};
use loom_render::{Gpu, Scene};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why something could not be done, in words.
pub type Failed = Box<dyn std::error::Error + Send + Sync>;

/// The log of a game: its setup and the commands it took.
pub type Log<G> = InputLog<<G as Game>::Setup, <G as Game>::Command>;

/// A game as the kit plays it; the value is the running game and may be kept between two calls. `start` begins a new one from its setup, or goes on from the bytes of a save in the game's own form. `take` is handed each command for the coming tick, and one that makes no sense now changes nothing; `tick` then runs it and moves the tick of `state` on by one. `offer` gives the commands that make sense now, `tell` where things stand, and `judge` what is wrong, where the same fault is always the same sentence. `show` may be left out, with `()` as its `Props`; else those hold what it keeps from one picture to the next, such as its meshes.
pub trait Game: Sized {
    const SIM: u32;
    type Setup: Serialize + DeserializeOwned;
    type Command: Clone + Serialize + DeserializeOwned;
    type Props: Default;

    fn start(setup: &Self::Setup, save: Option<&[u8]>) -> Result<Self, Failed>;

    fn take(&mut self, command: &Self::Command);

    fn tick(&mut self);

    fn offer(&self) -> Vec<Self::Command>;

    fn tell(&self) -> Vec<String>;

    fn judge(&self) -> Vec<String>;

    fn state(&self) -> Result<HashReport, Failed>;

    fn show(&self, _gpu: &mut Gpu, _props: &mut Self::Props) -> Option<Scene> {
        None
    }
}

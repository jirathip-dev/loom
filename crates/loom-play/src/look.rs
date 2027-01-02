use loom_render::{Gpu, GpuError, Scene};

use crate::play::watched;
use crate::png::png;
use crate::{Failed, Game, How, Log, Played};

const SETTLE: u32 = 16;

/// The game at a tick: red, green, blue and a byte without a meaning for each pixel, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub tick: u64,
    pub size: (u32, u32),
    pub pixels: Vec<u8>,
}

impl Picture {
    /// The picture as a PNG file, or nothing if it has not as many pixels as its size says.
    #[must_use]
    pub fn png(&self) -> Option<Vec<u8>> {
        png(self.size, &self.pixels)
    }
}

/// `play` that also hands a picture of each of `at` to `keep`, drawn on `gpu` at the size it has. To draw changes nothing in the run. `props` begin as `G::Props::default()` and belong to that `gpu`: hand the same ones to each run on it, as what they hold is not uploaded again.
pub fn look<G: Game>(
    log: &Log<G>,
    how: &How<'_>,
    (gpu, props): (&mut Gpu, &mut G::Props),
    mut keep: impl FnMut(Picture) -> Result<(), Failed>,
) -> Result<Played<G::Command>, Failed> {
    let own = gpu.settings();
    let played = watched::<G>(log, how, |live| {
        gpu.set(&own);
        let scene = match live.ask(|game| game.show(gpu, props)) {
            Ok(scene) => scene.ok_or("the game shows nothing: it has no Game::show")?,
            Err(why) => return Ok(Err(why)),
        };
        keep(Picture {
            tick: live.tick,
            size: gpu.shown(),
            pixels: drawn(gpu, &scene)?,
        })?;
        Ok(Ok(()))
    });
    gpu.set(&own);
    played
}

fn drawn(gpu: &mut Gpu, scene: &Scene) -> Result<Vec<u8>, GpuError> {
    gpu.cut();
    for _ in 0..SETTLE {
        gpu.render_ahead(scene)?;
    }
    gpu.pixels()
}

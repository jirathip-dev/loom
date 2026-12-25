#[cfg(kani)]
mod proofs;

use std::sync::Arc;

use crate::level::Ramp;
use crate::mixer::{BusId, VoiceId};
use crate::place::{Heard, Place};
use crate::synth::LayerVoice;

const ONE: u64 = 1 << 32;

#[derive(Clone, Debug)]
pub(crate) struct Voice {
    pub(crate) id: VoiceId,
    pub(crate) bus: BusId,
    pub(crate) priority: u8,
    pub(crate) place: Option<Place>,
    pub(crate) volume: f32,
    pub(crate) heard: f32,
    pub(crate) stopping: bool,
    pub(crate) level: Ramp,
    pub(crate) left: Ramp,
    pub(crate) right: Ramp,
    pub(crate) last: Option<[f32; 2]>,
    pub(crate) playback: Playback,
}

impl Voice {
    pub(crate) fn loudness(&self) -> f32 {
        if self.stopping {
            0.0
        } else {
            self.volume * self.heard
        }
    }

    pub(crate) fn hear(&mut self, heard: Heard, frames: u32) {
        self.heard = heard.falloff;
        self.left.aim(heard.left, frames);
        self.right.aim(heard.right, frames);
    }

    pub(crate) fn stop(&mut self, frames: u32) {
        let frames = if self.stopping {
            frames.min(self.level.left())
        } else {
            frames
        };
        self.stopping = true;
        self.level.aim(0.0, frames);
    }

    pub(crate) fn done(&self) -> bool {
        self.stopping && self.level.settled() || self.playback.done()
    }

    pub(crate) fn next(&mut self) -> (f32, f32) {
        if self.done() {
            return (0.0, 0.0);
        }
        let sample = self.playback.next() * self.level.next();
        (sample * self.left.next(), sample * self.right.next())
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Playback {
    Clip {
        samples: Arc<[f32]>,
        at: u64,
        step: u64,
        looped: bool,
    },
    Layers(Vec<LayerVoice>),
}

impl Playback {
    pub(crate) fn clip(samples: Arc<[f32]>, speed: f64, looped: bool) -> Self {
        Self::Clip {
            samples,
            at: 0,
            step: fixed_point(speed),
            looped,
        }
    }

    pub(crate) fn done(&self) -> bool {
        match self {
            Self::Clip { samples, at, .. } => index(*at) >= samples.len(),
            Self::Layers(layers) => layers.iter().all(LayerVoice::done),
        }
    }

    fn next(&mut self) -> f32 {
        match self {
            Self::Clip {
                samples,
                at,
                step,
                looped,
            } => {
                let here = index(*at);
                let first = samples.first().filter(|_| *looped).copied();
                let a = samples.get(here).copied().unwrap_or(0.0);
                let b = samples.get(here + 1).copied().or(first).unwrap_or(0.0);
                let between = u16::try_from((*at % ONE) >> 16).map_or(0.0, f32::from) / 65_536.0;
                *at = at.saturating_add(*step);
                if *looped {
                    let length = u64::try_from(samples.len())
                        .unwrap_or(0)
                        .saturating_mul(ONE);
                    *at = at.checked_rem(length).unwrap_or(0);
                }
                a + (b - a) * between
            }
            Self::Layers(layers) => layers.iter_mut().map(LayerVoice::next).sum(),
        }
    }
}

fn index(at: u64) -> usize {
    usize::try_from(at / ONE).unwrap_or(usize::MAX)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clamped speed in 32.32 fixed point lies far inside u64"
)]
fn fixed_point(speed: f64) -> u64 {
    (speed.clamp(1e-6, 65_536.0) * 4_294_967_296.0) as u64
}

use std::ops::RangeInclusive;

use crate::level::{LONGEST_SECS, clean, frames, volume};

const MOST_LAYERS: usize = 16;
const LENGTHS: RangeInclusive<f32> = 0.1..=10.0;

/// The shape of one cycle of a tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
}

/// What a layer is made of; a tone slides from `hz` to `to_hz` over `glide` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Noise,
    Crackle {
        per_second: f32,
    },
    Tone {
        wave: Wave,
        hz: f32,
        to_hz: f32,
        glide: f32,
    },
}

/// Seconds of silence, rise, full level and fall; a looped layer never leaves full level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
}

/// Which side of a filter's frequency is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    All,
    Low,
    Band,
    High,
}

/// A two-pole filter; `q` above 0.7 rings at `hz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub pass: Pass,
    pub hz: f32,
    pub q: f32,
}

/// A slow random drift: how much of the level and of the filter's frequency it moves, 0 to 1; none at 0 `hz`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    pub hz: f32,
    pub level: f32,
    pub cutoff: f32,
}

/// One source through its filter, sway and envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub source: Source,
    pub level: f32,
    pub envelope: Envelope,
    pub filter: Filter,
    pub sway: Sway,
}

/// A procedural sound: its first 16 layers, added up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipe {
    pub layers: Vec<Layer>,
}

impl Recipe {
    pub(crate) fn kept(&self) -> &[Layer] {
        self.layers.get(..MOST_LAYERS).unwrap_or(&self.layers)
    }
}

impl Source {
    /// A steady tone.
    #[must_use]
    pub const fn tone(wave: Wave, hz: f32) -> Self {
        Self::Tone {
            wave,
            hz,
            to_hz: hz,
            glide: 0.0,
        }
    }

    fn first_heard(self, rate: u32, from: u32) -> Option<u32> {
        let above = |one: f32| clean(one, 0.0, f32::MAX) > 0.0;
        match self {
            Self::Noise => Some(from),
            Self::Crackle { per_second } => above(per_second).then_some(from),
            Self::Tone {
                wave,
                hz,
                to_hz,
                glide,
            } => {
                let slides = frames(glide, rate) > 0;
                let loud_at_rest = wave == Wave::Saw;
                if above(if slides { hz } else { to_hz }) {
                    Some(1)
                } else if above(to_hz) {
                    Some(if loud_at_rest && from == 0 { 0 } else { 2 })
                } else {
                    loud_at_rest.then_some(from)
                }
            }
        }
    }
}

impl Layer {
    /// `source` at full level with a short percussive envelope, no filter and no sway.
    #[must_use]
    pub const fn new(source: Source) -> Self {
        Self {
            source,
            level: 1.0,
            envelope: Envelope {
                delay: 0.0,
                attack: 0.005,
                hold: 0.0,
                decay: 0.3,
            },
            filter: Filter {
                pass: Pass::All,
                hz: 1000.0,
                q: 0.7,
            },
            sway: Sway {
                hz: 0.0,
                level: 0.0,
                cutoff: 0.0,
            },
        }
    }

    pub(crate) fn audible(self, rate: u32, length: f32) -> bool {
        let layer = self.lasting(length);
        let Envelope {
            attack,
            hold,
            decay,
            ..
        } = layer.envelope;
        let [attack, hold, decay] = [attack, hold, decay].map(|one| frames(one, rate));
        let opens = attack.min(1);
        let lingers = layer.filter.pass != Pass::All;
        let first = layer
            .source
            .first_heard(rate, if lingers { 0 } else { opens });
        let ends = attack + hold + decay;
        volume(layer.level) > 0.0 && first.is_some_and(|first| first.max(opens) < ends)
    }

    pub(crate) fn lasting(self, length: f32) -> Self {
        let times = clean(length, *LENGTHS.start(), *LENGTHS.end());
        let long = |secs: f32| clean(secs, 0.0, LONGEST_SECS) * times;
        let mut layer = self;
        if let Source::Tone { glide, .. } = &mut layer.source {
            *glide = long(*glide);
        }
        let Envelope {
            delay,
            attack,
            hold,
            decay,
        } = self.envelope;
        layer.envelope = Envelope {
            delay: long(delay),
            attack: long(attack),
            hold: long(hold),
            decay: long(decay),
        };
        layer
    }
}

#[cfg(test)]
mod tests;

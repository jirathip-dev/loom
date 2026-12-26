use crate::Pass::{self, Band};
use crate::{Envelope, Filter, Layer, Source, Sway, Wave};

/// Seconds of silence before a layer, of its rise, its hold and its fall.
pub type Shape = [f32; 4];

/// One row of a sound: a layer, and how often it comes again.
#[derive(Clone, Copy, Debug)]
pub struct Voice {
    layer: Layer,
    times: u8,
    every: f32,
}

const fn made(source: Source, level: f32, [late, attack, hold, fall]: Shape) -> Voice {
    let envelope = Envelope {
        delay: late,
        attack,
        hold,
        decay: fall,
    };
    let layer = Layer {
        level,
        envelope,
        ..Layer::new(source)
    };
    Voice {
        layer,
        times: 1,
        every: 0.,
    }
}

/// Noise through a filter at `tone`, its frequency and its `q`.
#[must_use]
pub const fn hiss(pass: Pass, tone: [f32; 2], level: f32, shape: Shape) -> Voice {
    made(Source::Noise, level, shape).through(pass, tone)
}

/// Random clicks through a band at `tone`, its frequency and its `q`.
#[must_use]
pub const fn crackle(per_second: f32, tone: [f32; 2], level: f32, shape: Shape) -> Voice {
    made(Source::Crackle { per_second }, level, shape).through(Band, tone)
}

/// A tone that slides from one frequency to another by the time it has mostly fallen away.
#[must_use]
pub const fn slide(wave: Wave, [hz, to_hz]: [f32; 2], level: f32, shape: Shape) -> Voice {
    let glide = shape[1] + shape[2] + shape[3] * 0.6;
    let tone = Source::Tone {
        wave,
        hz,
        to_hz,
        glide,
    };
    made(tone, level, shape)
}

/// A struck sine: silent for `late` seconds, then at once there and gone after `fall`.
#[must_use]
pub const fn ring(hz: f32, level: f32, [late, fall]: [f32; 2]) -> Voice {
    slide(Wave::Sine, [hz, hz], level, [late, 0.003, 0., fall])
}

impl Voice {
    /// Heard through a filter at a frequency and its `q`.
    #[must_use]
    pub const fn through(mut self, pass: Pass, [hz, q]: [f32; 2]) -> Self {
        self.layer.filter = Filter { pass, hz, q };
        self
    }

    /// Swells and ebbs `hz` times a second, in level and in the cutoff of its filter.
    #[must_use]
    pub const fn sways(mut self, hz: f32, [level, cutoff]: [f32; 2]) -> Self {
        self.layer.sway = Sway { hz, level, cutoff };
        self
    }

    /// Comes `times` times in all, one every so many seconds.
    #[must_use]
    pub const fn again(mut self, times: u8, every: f32) -> Self {
        (self.times, self.every) = (times, every);
        self
    }

    fn layers(self) -> impl Iterator<Item = Layer> {
        (0..self.times).map(move |n| {
            let mut layer = self.layer;
            layer.envelope.delay += self.every * f32::from(n);
            layer
        })
    }
}

/// The layers of a table of rows, for a [`crate::Recipe`].
#[must_use]
pub fn layers(voices: &[Voice]) -> Vec<Layer> {
    voices.iter().flat_map(|one| one.layers()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_the_layer_it_says_and_comes_as_often() {
        let rows = [
            hiss(Pass::Low, [300., 0.5], 0.4, [0.1, 0.2, 0.3, 0.4]).again(3, 0.5),
            crackle(20., [900., 2.], 0.3, [0., 0.1, 0.2, 0.3]).sways(0.7, [0.2, 0.1]),
            slide(Wave::Saw, [200., 90.], 0.2, [1., 0.1, 0.2, 0.5]).through(Pass::High, [80., 1.]),
            ring(440., 0.1, [0.25, 0.9]),
        ];
        let envelope = |[delay, attack, hold, decay]: Shape| Envelope {
            delay,
            attack,
            hold,
            decay,
        };
        let filter = |pass, [hz, q]: [f32; 2]| Filter { pass, hz, q };
        let hissed = |late| Layer {
            level: 0.4,
            envelope: envelope([late, 0.2, 0.3, 0.4]),
            filter: filter(Pass::Low, [300., 0.5]),
            ..Layer::new(Source::Noise)
        };
        let clicks = Layer {
            level: 0.3,
            envelope: envelope([0., 0.1, 0.2, 0.3]),
            filter: filter(Pass::Band, [900., 2.]),
            sway: Sway {
                hz: 0.7,
                level: 0.2,
                cutoff: 0.1,
            },
            ..Layer::new(Source::Crackle { per_second: 20. })
        };
        let tone = |wave, [hz, to_hz]: [f32; 2], glide| Source::Tone {
            wave,
            hz,
            to_hz,
            glide,
        };
        let falling = Layer {
            level: 0.2,
            envelope: envelope([1., 0.1, 0.2, 0.5]),
            filter: filter(Pass::High, [80., 1.]),
            ..Layer::new(tone(Wave::Saw, [200., 90.], 0.1 + 0.2 + 0.5 * 0.6))
        };
        let struck = Layer {
            level: 0.1,
            envelope: envelope([0.25, 0.003, 0., 0.9]),
            ..Layer::new(tone(Wave::Sine, [440., 440.], 0.003 + 0. + 0.9 * 0.6))
        };
        let late = [0.1, 0.1 + 0.5, 0.1 + 0.5 * 2.].map(hissed);
        let expected = [&late[..], &[clicks, falling, struck]].concat();
        assert_eq!(layers(&rows), expected);
    }
}

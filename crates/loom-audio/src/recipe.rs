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
}

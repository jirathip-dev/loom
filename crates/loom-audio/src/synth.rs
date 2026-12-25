#[cfg(kani)]
mod proofs;

use loom_streams::Stream;

use crate::level::{Ramp, clean, float, frames, volume};
use crate::recipe::{Filter, Layer, Pass, Source, Sway, Wave};

const CRACKLE_SECS: f32 = 0.002;
const TOP_TURNS: f32 = 0.45;

#[derive(Clone, Debug)]
pub(crate) struct LayerVoice {
    layer: Layer,
    stream: Stream,
    rate: f32,
    looped: bool,
    frame: u32,
    delay: u32,
    attack: u32,
    hold: u32,
    decay: u32,
    hz: Ramp,
    phase: f32,
    spark: f32,
    svf: Svf,
    drift: Drift,
}

impl LayerVoice {
    pub(crate) fn new(
        layer: &Layer,
        rate: u32,
        pitch: f32,
        looped: bool,
        mut stream: Stream,
    ) -> Self {
        let mut layer = *layer;
        let top = float(rate) * TOP_TURNS;
        let pitched = |hz: f32| (clean(hz, 0.0, f32::MAX) * pitch).min(f32::MAX);
        let mut hz = Ramp::fixed(0.0);
        match &mut layer.source {
            Source::Noise => {}
            Source::Crackle { per_second } => {
                *per_second = clean(*per_second, 0.0, float(rate));
            }
            Source::Tone {
                hz: from,
                to_hz,
                glide,
                ..
            } => {
                hz = Ramp::fixed(pitched(*from));
                hz.aim(pitched(*to_hz), frames(*glide, rate));
            }
        }
        layer.level = volume(layer.level);
        layer.filter.hz = pitched(layer.filter.hz);
        layer.filter.q = clean(layer.filter.q, 0.1, 20.0);
        layer.sway.hz = clean(layer.sway.hz, 0.0, top);
        layer.sway.level = clean(layer.sway.level, 0.0, 1.0);
        layer.sway.cutoff = clean(layer.sway.cutoff, 0.0, 1.0);
        if layer.sway.hz <= 0.0 {
            layer.sway = Sway::default();
        }
        let drift = Drift {
            to: noise(&mut stream),
            ..Drift::default()
        };
        Self {
            layer,
            stream,
            rate: float(rate),
            looped,
            frame: 0,
            delay: frames(layer.envelope.delay, rate),
            attack: frames(layer.envelope.attack, rate),
            hold: frames(layer.envelope.hold, rate),
            decay: frames(layer.envelope.decay, rate),
            hz,
            phase: 0.0,
            spark: 0.0,
            svf: Svf::default(),
            drift,
        }
    }

    pub(crate) fn done(&self) -> bool {
        !self.looped && self.frame >= self.delay + self.attack + self.hold + self.decay
    }

    pub(crate) fn next(&mut self) -> f32 {
        if self.done() {
            return 0.0;
        }
        let envelope = self.envelope();
        let started = self.frame >= self.delay;
        self.frame = self.frame.saturating_add(1);
        if !started {
            return 0.0;
        }
        let sway = self.layer.sway;
        let drift = self.drift.next(sway.hz / self.rate, &mut self.stream);
        let raw = self.source();
        let hz = self.layer.filter.hz * (1.0 + sway.cutoff * drift);
        let kept = self.svf.next(raw, &self.layer.filter, hz / self.rate);
        kept * envelope * self.layer.level * (1.0 - sway.level * 0.5 * (1.0 - drift))
    }

    fn envelope(&self) -> f32 {
        let at = self.frame.saturating_sub(self.delay);
        share(at, [self.attack, self.hold, self.decay], self.looped)
    }

    fn source(&mut self) -> f32 {
        match self.layer.source {
            Source::Noise => noise(&mut self.stream),
            Source::Crackle { per_second } => {
                self.spark *= 1.0 - 1.0 / (CRACKLE_SECS * self.rate).max(1.0);
                if self.stream.chance(per_second / self.rate) {
                    self.spark = self.stream.unit();
                }
                self.spark * noise(&mut self.stream)
            }
            Source::Tone { wave, .. } => {
                let step = (self.hz.next() / self.rate).min(TOP_TURNS);
                let at = self.phase;
                self.phase = (at + step).fract();
                cycle(wave, at, step)
            }
        }
    }
}

fn share(at: u32, [attack, hold, decay]: [u32; 3], looped: bool) -> f32 {
    if at < attack {
        return float(at) / float(attack);
    }
    let fallen = (at - attack).saturating_sub(hold);
    if looped || fallen == 0 {
        return 1.0;
    }
    let left = 1.0 - float(fallen) / float(decay.max(1));
    left.max(0.0) * left.max(0.0)
}

fn noise(stream: &mut Stream) -> f32 {
    stream.unit() * 2.0 - 1.0
}

fn cycle(wave: Wave, at: f32, step: f32) -> f32 {
    match wave {
        Wave::Sine => sine(at),
        Wave::Triangle => 1.0 - 4.0 * ((at + 0.25).fract() - 0.5).abs(),
        Wave::Saw => {
            let near = |gone: f32| {
                if step == 0.0 {
                    0.0
                } else {
                    (1.0 - gone / step).max(0.0)
                }
            };
            let (after, before) = (near(at), near(1.0 - at));
            2.0 * at - 1.0 - (before * before - after * after)
        }
    }
}

fn sine(turns: f32) -> f32 {
    let x = match turns {
        ..0.25 => turns,
        ..0.75 => 0.5 - turns,
        _ => turns - 1.0,
    };
    let s = x * x;
    x * (6.283_185_5 + s * (-41.341_7 + s * (81.605_25 + s * (-76.705_86 + s * 42.058_69))))
}

#[derive(Clone, Copy, Debug, Default)]
struct Drift {
    from: f32,
    to: f32,
    at: f32,
    owed: f32,
}

impl Drift {
    fn next(&mut self, step: f32, stream: &mut Stream) -> f32 {
        if step <= 0.0 {
            return 0.0;
        }
        let smooth = self.at * self.at * (3.0 - 2.0 * self.at);
        let value = self.from + (self.to - self.from) * smooth;
        let (before, due) = (self.at, step + self.owed);
        self.at += due;
        self.owed = due - (self.at - before);
        if self.at >= 1.0 {
            self.at -= 1.0;
            self.from = self.to;
            self.to = noise(stream);
        }
        value
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Svf {
    a: f32,
    b: f32,
}

impl Svf {
    fn next(&mut self, input: f32, filter: &Filter, turns: f32) -> f32 {
        if filter.pass == Pass::All {
            return input;
        }
        let x = turns.clamp(1e-5, TOP_TURNS) * std::f32::consts::PI;
        let g = x * (15.0 - x * x) / (15.0 - 6.0 * x * x);
        let k = 1.0 / filter.q;
        let near = 1.0 / (1.0 + g * (g + k));
        let rest = input - self.b;
        let band = near * (self.a + g * rest);
        let low = self.b + g * band;
        self.a = settle(2.0 * band - self.a);
        self.b = settle(2.0 * low - self.b);
        match filter.pass {
            Pass::All => input,
            Pass::Low => low,
            Pass::Band => k * band,
            Pass::High => input - k * band - low,
        }
    }
}

fn settle(state: f32) -> f32 {
    if state.is_finite() && state.abs() > 1e-15 {
        state
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;

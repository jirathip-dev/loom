use std::f64::consts::{PI, TAU};

use loom_streams::{Seed, Stream, StreamName, Streams};

use super::{Drift, LayerVoice, cycle, settle, sine};
use crate::cases::Cases;
use crate::recipe::{Envelope, Filter, Layer, Pass, Source, Sway, Wave};

const RATE: u32 = 8_000;

fn stream(seed: u64) -> Stream {
    Streams::new(Seed(seed)).of(StreamName("layer")).clone()
}

fn noise(stream: &mut Stream) -> f64 {
    2.0 * f64::from(stream.unit()) - 1.0
}

fn frames(secs: f32) -> f64 {
    (f64::from(secs) * f64::from(RATE)).round()
}

fn plain_cycle(wave: Wave, at: f64, step: f64) -> f64 {
    match wave {
        Wave::Sine => (TAU * at).sin(),
        Wave::Triangle if at < 0.25 => 4.0 * at,
        Wave::Triangle if at < 0.75 => 2.0 - 4.0 * at,
        Wave::Triangle => 4.0 * at - 4.0,
        Wave::Saw if at < step => 2.0 * at - 1.0 + (1.0 - at / step).powi(2),
        Wave::Saw if 1.0 - at < step => 2.0 * at - 1.0 - (1.0 - (1.0 - at) / step).powi(2),
        Wave::Saw => 2.0 * at - 1.0,
    }
}

struct Plain {
    layer: Layer,
    pitch: f64,
    looped: bool,
    stream: Stream,
    frame: f64,
    phase: f64,
    spark: f64,
    drift: [f64; 3],
    low: f64,
    band: f64,
}

impl Plain {
    fn envelope(&self) -> Option<f64> {
        let Envelope {
            delay,
            attack,
            hold,
            decay,
        } = self.layer.envelope;
        let [wait, attack, hold, fall] = [delay, attack, hold, decay].map(frames);
        let at = self.frame - wait;
        if !self.looped && at >= attack + hold + fall {
            None
        } else if at < 0.0 {
            Some(0.0)
        } else if at < attack {
            Some(at / attack)
        } else if self.looped || at <= attack + hold {
            Some(1.0)
        } else {
            Some((1.0 - (at - attack - hold) / fall).powi(2))
        }
    }

    fn swayed(&mut self) -> f64 {
        let hz = self.layer.sway.hz;
        if hz <= 0.0 {
            return 0.0;
        }
        let [from, to, at] = self.drift;
        let value = from + (to - from) * (3.0 * at.powi(2) - 2.0 * at.powi(3));
        let at = at + f64::from(hz) / f64::from(RATE);
        self.drift = if at >= 1.0 {
            [to, noise(&mut self.stream), at - 1.0]
        } else {
            [from, to, at]
        };
        value
    }

    fn source(&mut self) -> f64 {
        let rate = f64::from(RATE);
        match self.layer.source {
            Source::Noise => noise(&mut self.stream),
            Source::Crackle { per_second } => {
                self.spark *= 1.0 - 1.0 / (0.002 * rate);
                if f64::from(self.stream.unit()) < f64::from(per_second) / rate {
                    self.spark = self.stream.unit().into();
                }
                self.spark * noise(&mut self.stream)
            }
            Source::Tone {
                wave,
                hz,
                to_hz,
                glide,
            } => {
                let at = self.frame - frames(self.layer.envelope.delay);
                let gone = if at < frames(glide) {
                    at / frames(glide)
                } else {
                    1.0
                };
                let hz = f64::from(hz) + f64::from(to_hz - hz) * gone;
                let step = (hz * self.pitch / rate).min(0.45);
                let from = self.phase;
                self.phase = (from + step).fract();
                plain_cycle(wave, from, step)
            }
        }
    }

    fn filtered(&mut self, input: f64, hz: f64) -> f64 {
        let Filter { pass, q, .. } = self.layer.filter;
        let x = (hz / f64::from(RATE)).clamp(1e-5, 0.45) * PI;
        let warped = x * (15.0 - x.powi(2)) / (15.0 - 6.0 * x.powi(2));
        let damp = 1.0 / f64::from(q);
        let high = (input - (damp + warped) * self.band - self.low)
            / (1.0 + damp * warped + warped.powi(2));
        let band = self.band + warped * high;
        let low = self.low + warped * band;
        if pass != Pass::All {
            self.band = band + warped * high;
            self.low = low + warped * band;
        }
        match pass {
            Pass::All => input,
            Pass::Low => low,
            Pass::Band => band * damp,
            Pass::High => high,
        }
    }

    fn next(&mut self) -> f64 {
        let Some(envelope) = self.envelope() else {
            return 0.0;
        };
        if self.frame < frames(self.layer.envelope.delay) {
            self.frame += 1.0;
            return 0.0;
        }
        let sway = self.layer.sway;
        let drift = self.swayed();
        let raw = self.source();
        self.frame += 1.0;
        let on = if sway.hz > 0.0 { 1.0 } else { 0.0 };
        let hz = f64::from(self.layer.filter.hz) * self.pitch;
        let hz = hz + hz * on * f64::from(sway.cutoff) * drift;
        let dip = on * f64::from(sway.level) * (1.0 - drift) / 2.0;
        self.filtered(raw, hz) * envelope * f64::from(self.layer.level) * (1.0 - dip)
    }
}

fn any_layer(cases: &mut Cases) -> Layer {
    let secs = [0.0, 0.000_125, 0.002, 0.007, 0.012];
    Layer {
        source: match cases.below(5) {
            0 => Source::Noise,
            1 => Source::Crackle {
                per_second: cases.pick(&[90.0, 700.0, 5_000.0]),
            },
            _ => Source::Tone {
                wave: cases.pick(&[Wave::Sine, Wave::Triangle, Wave::Saw]),
                hz: cases.pick(&[125.0, 440.0, 1_700.0, 9_000.0]),
                to_hz: cases.pick(&[0.0, 125.0, 500.0, 2_000.0]),
                glide: cases.pick(&[0.0, 0.01, 0.06]),
            },
        },
        level: cases.pick(&[0.3, 1.0, 2.5]),
        envelope: Envelope {
            delay: cases.pick(&secs),
            attack: cases.pick(&secs),
            hold: cases.pick(&secs),
            decay: cases.pick(&[0.0, 0.000_125, 0.003, 0.04]),
        },
        filter: Filter {
            pass: cases.pick(&[Pass::All, Pass::Low, Pass::Band, Pass::High]),
            hz: cases.pick(&[0.0, 90.0, 700.0, 2_600.0, 9_000.0]),
            q: cases.pick(&[0.3, 0.7, 4.0]),
        },
        sway: Sway {
            hz: cases.pick(&[0.0, 31.25, 375.0]),
            level: cases.pick(&[0.0, 0.4, 1.0]),
            cutoff: cases.pick(&[0.0, 0.5, 1.0]),
        },
    }
}

#[test]
fn a_layer_is_its_source_filtered_swayed_and_shaped() {
    let mut cases = Cases::new(198);
    for case in 0..1_500 {
        let layer = any_layer(&mut cases);
        let (pitch, looped) = (cases.pick(&[0.5, 1.0, 1.5]), cases.below(3) == 0);
        let mut voice = LayerVoice::new(&layer, RATE, pitch, looped, stream(case));
        let mut drawn = stream(case);
        let to = noise(&mut drawn);
        let mut plain = Plain {
            layer,
            pitch: pitch.into(),
            looped,
            stream: drawn,
            frame: 0.0,
            phase: 0.0,
            spark: 0.0,
            drift: [0.0, to, 0.0],
            low: 0.0,
            band: 0.0,
        };
        for frame in 0..500 {
            let over = plain.envelope().is_none();
            assert_eq!(voice.done(), over, "case {case}, frame {frame}: {layer:?}");
            let (got, want) = (f64::from(voice.next()), plain.next());
            assert!(
                (got - want).abs() < 2e-2,
                "case {case}, frame {frame}: {got}, not {want}, from {layer:?}"
            );
        }
    }
}

#[test]
fn one_cycle_of_each_wave_is_its_closed_form() {
    for i in 0..4_096_u16 {
        let at = f32::from(i) / 4_096.0;
        assert!(
            (f64::from(sine(at)) - (TAU * f64::from(at)).sin()).abs() < 5e-6,
            "sine at {at}"
        );
        for wave in [Wave::Sine, Wave::Triangle, Wave::Saw] {
            for step in [0.0, 1.0 / 64.0, 0.25, 0.45] {
                let want = plain_cycle(wave, at.into(), step.into());
                let got = f64::from(cycle(wave, at, step));
                assert!(
                    (got - want).abs() < 5e-6,
                    "{wave:?} at {at} by {step}: {got}, not {want}"
                );
            }
        }
    }
}

#[test]
fn a_drift_slower_than_its_float_can_count_loses_no_time() {
    let step = 2.0_f32.powi(-27);
    let mut drift = Drift {
        from: 0.0,
        to: 1.0,
        at: 0.5,
        owed: 0.0,
    };
    for _ in 0..1 << 20 {
        drift.next(step, &mut stream(0));
    }
    let gone = f64::from(drift.at) + f64::from(drift.owed) - 0.5;
    assert!((gone - 2.0_f64.powi(-7)).abs() < 1e-9, "{gone}");
}

#[test]
fn a_filter_forgets_what_is_too_small_or_not_a_number() {
    for gone in [0.0, 1e-15, -1e-15, 1e-30, f32::NAN, f32::INFINITY] {
        assert_eq!(settle(gone), 0.0, "{gone}");
    }
    for kept in [1.1e-15, -1.1e-15, 1.0, -3.0e9] {
        assert_eq!(settle(kept), kept);
    }
}

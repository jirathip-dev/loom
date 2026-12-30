mod calls;
#[path = "../../loom-core/tests/core/cases.rs"]
mod cases;
mod laws;
mod props;
mod touches;

use loom_audio::{
    BusId, Envelope, Filter, Layer, Mixer, Pass, Place, Play, Recipe, SoundId, Source, Wave,
};
use loom_streams::Seed;

const RATE: u32 = 16_000;

fn mixer(voices: usize) -> Mixer {
    Mixer::new(RATE, voices, Seed(177))
}

fn pull(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![9.0; frames * 2];
    mixer.fill(&mut out);
    out
}

fn side(out: &[f32], right: usize) -> Vec<f32> {
    out.iter().skip(right).step_by(2).copied().collect()
}

fn crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count()
}

fn held(source: Source) -> Layer {
    Layer {
        envelope: Envelope {
            delay: 0.0,
            attack: 0.0,
            hold: 60.0,
            decay: 0.0,
        },
        ..Layer::new(source)
    }
}

fn one(mixer: &mut Mixer, layer: Layer) -> SoundId {
    let layers = vec![layer];
    mixer.add_recipe(&Recipe { layers }).unwrap()
}

fn looped(sound: SoundId) -> Play {
    Play {
        looped: true,
        ..Play::new(sound)
    }
}

#[test]
fn a_long_fade_is_a_straight_line_that_ends_on_its_level() {
    for (rate, to, secs) in [
        (48_000, 0.9, 120_u16),
        (48_000, 0.9, 60),
        (48_000, 0.0, 60),
        (48_000, 0.9, 20),
        (192_000, 0.8, 30),
        (192_000, 0.0, 30),
    ] {
        let mut mixer = Mixer::new(rate, 1, Seed(177));
        let sound = mixer.add_clip(&[0.5], rate).unwrap();
        mixer.play(looped(sound)).unwrap();
        let full = pull(&mut mixer, 1)[0];
        assert!(mixer.set_bus(BusId::MASTER, to, f32::from(secs)));
        let mut last = 1.0;
        for second in 0..secs {
            let gone = f32::from(second) / f32::from(secs);
            let out = side(&pull(&mut mixer, usize::try_from(rate).unwrap()), 0);
            let want = 1.0 + (to - 1.0) * gone;
            assert!(
                (out[0] / full - want).abs() < 1e-5,
                "{rate} Hz to {to} over {secs} s: {} at {second} s, not {want}",
                out[0] / full
            );
            for level in out.iter().map(|s| s / full) {
                assert!(level >= to - 1e-6, "{level} is past {to}");
                assert!((-1e-6..1e-5).contains(&(last - level)), "{last} to {level}");
                last = level;
            }
        }
        let end = pull(&mut mixer, 1)[0] / full;
        assert!((end - to).abs() < 1e-6 && last - end < 1e-5, "{end}");
    }
}

#[test]
fn a_slow_glide_passes_every_pitch_between_and_no_other() {
    for (to_hz, secs) in [(450.0, 60_u16), (445.0, 5)] {
        let mut mixer = Mixer::new(48_000, 1, Seed(177));
        let glide = held(Source::Tone {
            wave: Wave::Sine,
            hz: 440.0,
            to_hz,
            glide: f32::from(secs),
        });
        let sound = one(&mut mixer, glide);
        mixer.play(looped(sound)).unwrap();
        for second in 0..secs {
            let heard = side(&pull(&mut mixer, 48_000), 0);
            let hz = f32::from(u16::try_from(crossings(&heard)).unwrap()) / 2.0;
            let want = 440.0 + (to_hz - 440.0) * (f32::from(second) + 0.5) / f32::from(secs);
            assert!(
                (hz - want).abs() <= 0.75,
                "{hz} Hz, not {want}, at {second} s"
            );
        }
    }
}

#[test]
fn more_plays_than_voices_within_one_fade_never_click() {
    for most in [1, 8] {
        for gap in [0, 1, 32, 100] {
            for plays in 1..=most * 3 {
                let mut mixer = mixer(most);
                let bed = mixer.add_clip(&[0.5], RATE).unwrap();
                let silence = mixer.add_clip(&[0.0], RATE).unwrap();
                mixer.play(looped(bed)).unwrap();
                for _ in 1..most {
                    mixer.play(looped(silence)).unwrap();
                }
                let mut out = side(&pull(&mut mixer, 100), 0);
                assert!(out[99] > 0.35);
                for _ in 0..plays {
                    mixer.play(looped(silence)).unwrap();
                    out.extend(side(&pull(&mut mixer, gap), 0));
                }
                out.extend(side(&pull(&mut mixer, 400), 0));
                let jump = out.windows(2).map(|w| (w[0] - w[1]).abs());
                let jump = jump.fold(0.0, f32::max);
                assert!(
                    jump < 3e-3,
                    "{jump}: {plays} plays {gap} frames apart, {most} voices"
                );
                assert_eq!(out.last(), Some(&0.0));
            }
        }
    }
}

#[test]
fn a_voice_given_up_before_its_first_frame_is_never_heard() {
    let mut mixer = mixer(1);
    let [sound, silence] = [0.5, 0.0].map(|level| mixer.add_clip(&[level], RATE).unwrap());
    mixer.play(looped(sound)).unwrap();
    mixer.play(looped(silence)).unwrap();
    assert_eq!(pull(&mut mixer, 400), [0.0; 800]);
}

#[test]
fn a_pitched_tone_or_filter_has_one_frequency_at_every_rate() {
    let play = |rate: u32, layer: Layer, pitch: f32| {
        let mut mixer = Mixer::new(rate, 1, Seed(177));
        let sound = one(&mut mixer, layer);
        let play = Play {
            pitch,
            ..Play::new(sound)
        };
        mixer.play(play).unwrap();
        side(&pull(&mut mixer, usize::try_from(rate).unwrap()), 0)
    };
    for (rate, hz, pitch, want) in [
        (8_000, 5_000.0, 0.5, 2_500),
        (22_050, 12_000.0, 0.5, 6_000),
        (44_100, 30_000.0, 0.25, 7_500),
        (48_000, 12_000.0, 0.5, 6_000),
        (8_000, f32::MAX, 16.0, 3_600),
        (8_000, f32::INFINITY, 0.5, 0),
    ] {
        let heard = crossings(&play(rate, held(Source::tone(Wave::Sine, hz)), pitch));
        assert!(
            heard.abs_diff(want * 2) <= 4,
            "{hz} x {pitch} at {rate}: {heard} crossings"
        );
    }
    for rate in [22_050, 48_000] {
        let glide = Source::Tone {
            wave: Wave::Sine,
            hz: 30_000.0,
            to_hz: 0.0,
            glide: 1.0,
        };
        let heard = play(rate, held(glide), 0.5);
        let half = heard.len() / 2;
        let heard = crossings(&heard[half..]);
        assert!(heard.abs_diff(3_750) <= 4, "{heard} crossings at {rate}");
    }
    let filter = |hz| Layer {
        filter: Filter {
            pass: Pass::Low,
            hz,
            q: 0.7,
        },
        ..held(Source::Noise)
    };
    let (pitched, plain) = (
        play(8_000, filter(5_000.0), 0.5),
        play(8_000, filter(2_500.0), 1.0),
    );
    assert!(pitched == plain, "a filter follows the pitch alike");
}

struct Spot(f32);

impl From<Spot> for Place {
    fn from(Spot(x): Spot) -> Self {
        Self {
            at: [x, 0.0, 0.0],
            near: 1.0,
            far: 10.0,
        }
    }
}

#[test]
fn a_position_of_the_callers_own_moves_a_voice_until_its_place_is_cleared() {
    let mut mixer = mixer(1);
    let sound = mixer.add_clip(&[0.5], RATE).unwrap();
    let voice = mixer.play(looped(sound)).unwrap();
    let everywhere = pull(&mut mixer, 400)[798..].to_vec();
    assert!(everywhere[0] > 0.3);
    assert!(mixer.set_place(voice, Spot(20.0).into()));
    assert_eq!(pull(&mut mixer, 400)[798..], [0.0; 2]);
    assert!(mixer.clear_place(voice));
    assert_eq!(pull(&mut mixer, 400)[798..], everywhere);
    assert!(mixer.stop(voice, 0.0));
    pull(&mut mixer, 400);
    assert!(!mixer.clear_place(voice), "it has ended");
}

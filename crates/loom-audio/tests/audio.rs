use loom_audio::{
    BusId, Envelope, Filter, Layer, Listener, Mixer, Pass, Place, Play, Recipe, SoundId, Source,
    Sway, VoiceId, Wave,
};
use loom_core::{Seed, Stream, StreamName, Streams};

const RATE: u32 = 16_000;
const SECOND: usize = 16_000;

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

fn rms(samples: &[f32]) -> f32 {
    let count = f32::from(u16::try_from(samples.len()).unwrap());
    (samples.iter().map(|s| s * s).sum::<f32>() / count).sqrt()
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

fn filtered(source: Source, pass: Pass, hz: f32, q: f32) -> Layer {
    Layer {
        filter: Filter { pass, hz, q },
        ..held(source)
    }
}

fn one(mixer: &mut Mixer, layer: Layer) -> SoundId {
    let layers = vec![layer];
    mixer.add_recipe(&Recipe { layers }).unwrap()
}

fn solo(layer: Layer) -> Vec<f32> {
    let mut mixer = mixer(1);
    let sound = one(&mut mixer, layer);
    mixer.play(Play::new(sound)).unwrap();
    side(&pull(&mut mixer, SECOND), 0)
}

fn steady(mixer: &mut Mixer) -> SoundId {
    mixer.add_clip(&[0.5], RATE).unwrap()
}

fn looped(sound: SoundId) -> Play {
    Play {
        looped: true,
        ..Play::new(sound)
    }
}

fn at(x: f32, z: f32) -> Place {
    Place {
        at: [x, 0.0, z],
        near: 1.0,
        far: 11.0,
    }
}

fn everything() -> Recipe {
    let gust = Sway {
        hz: 7.0,
        level: 0.8,
        cutoff: 0.5,
    };
    let wind = Layer {
        sway: gust,
        ..filtered(Source::Noise, Pass::Band, 500.0, 3.0)
    };
    let fire = filtered(Source::Crackle { per_second: 40.0 }, Pass::High, 900.0, 0.7);
    let thump = Layer::new(Source::Tone {
        wave: Wave::Sine,
        hz: 160.0,
        to_hz: 45.0,
        glide: 0.1,
    });
    let pad = filtered(Source::tone(Wave::Saw, 220.0), Pass::Low, 800.0, 0.7);
    let layers = vec![wind, fire, thump, pad];
    Recipe { layers }
}

fn session(blocks: &mut dyn FnMut() -> usize) -> Vec<f32> {
    let mut mixer = mixer(4);
    let recipe = mixer.add_recipe(&everything()).unwrap();
    let clip = mixer
        .add_clip(&[0.1, 0.9, -0.7, 0.3, -0.2], 11_025)
        .unwrap();
    let bus = mixer.add_bus(0.7).unwrap();
    let mut heard = Vec::new();
    let mut first = VoiceId(0);
    for step in 0..12_u8 {
        let x = f32::from(step) - 6.0;
        let play = Play {
            bus,
            pitch: 1.0 + x * 0.1,
            looped: step % 3 == 0,
            priority: step % 2,
            place: Some(at(x, 2.0)),
            fade_in: 0.05,
            ..Play::new(if step % 4 == 3 { clip } else { recipe })
        };
        if let Some(voice) = mixer.play(play) {
            first = voice;
        }
        mixer.set_place(first, at(-x, 1.0));
        mixer.set_bus(bus, 1.0 / (1.0 + f32::from(step)), 0.1);
        mixer.set_listener(Listener {
            at: [x * 0.5, 1.0, 0.0],
            right: [1.0, 0.0, x],
        });
        if step == 7 {
            mixer.stop(first, 0.02);
        }
        let mut left = 701;
        while left > 0 {
            let frames = blocks().min(left);
            heard.extend(pull(&mut mixer, frames));
            left -= frames;
        }
    }
    heard
}

#[test]
fn the_same_calls_give_the_same_samples_whatever_the_block_size() {
    let whole = session(&mut || usize::MAX);
    assert!(rms(&whole) > 0.01);
    for size in [1, 7, 64, 700] {
        assert!(session(&mut || size) == whole, "blocks of {size} differ");
    }
    let mut streams = Streams::new(Seed(5));
    let stream = streams.of(StreamName("blocks"));
    let mut ragged = || usize::try_from(stream.below(90)).unwrap();
    assert!(session(&mut ragged) == whole, "ragged blocks differ");
}

fn wild(stream: &mut Stream) -> f32 {
    const ODD: [f32; 10] = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        -1.0,
        0.0,
        0.5,
        440.0,
    ];
    ODD[usize::try_from(stream.below(10)).unwrap()]
}

fn wild_recipe(stream: &mut Stream) -> Recipe {
    let sources = [
        Source::Noise,
        Source::Crackle {
            per_second: wild(stream),
        },
        Source::Tone {
            wave: [Wave::Sine, Wave::Triangle, Wave::Saw]
                [usize::try_from(stream.below(3)).unwrap()],
            hz: wild(stream),
            to_hz: wild(stream),
            glide: wild(stream),
        },
    ];
    let layers = sources
        .into_iter()
        .map(|source| Layer {
            source,
            level: wild(stream),
            envelope: Envelope {
                delay: 0.0,
                attack: wild(stream).min(0.01),
                hold: wild(stream),
                decay: wild(stream),
            },
            filter: Filter {
                pass: [Pass::Low, Pass::Band, Pass::High]
                    [usize::try_from(stream.below(3)).unwrap()],
                hz: wild(stream),
                q: wild(stream),
            },
            sway: Sway {
                hz: wild(stream),
                level: wild(stream),
                cutoff: wild(stream),
            },
        })
        .collect();
    Recipe { layers }
}

#[test]
fn any_input_gives_finite_samples_within_one() {
    let mut streams = Streams::new(Seed(9));
    let stream = streams.of(StreamName("wild"));
    for round in 0..300 {
        let mut mixer = Mixer::new(stream.below(3) * RATE, 3, Seed(round));
        let recipe = mixer.add_recipe(&wild_recipe(stream)).unwrap();
        let clip = [wild(stream), wild(stream), wild(stream)];
        let clip = mixer
            .add_clip(&clip, stream.below(3) * (u32::MAX / 2))
            .unwrap();
        let bus = mixer.add_bus(wild(stream)).unwrap();
        for sound in [recipe, clip, recipe, clip] {
            let voice = mixer.play(Play {
                bus,
                volume: wild(stream),
                pitch: wild(stream),
                fade_in: wild(stream),
                looped: stream.chance(0.5),
                place: stream.chance(0.3).then(|| Place {
                    at: [wild(stream), wild(stream), wild(stream)],
                    near: wild(stream),
                    far: wild(stream),
                }),
                ..Play::new(sound)
            });
            mixer.set_volume(voice.unwrap_or(VoiceId(0)), wild(stream), wild(stream));
            mixer.set_bus(bus, wild(stream), wild(stream));
            mixer.set_listener(Listener {
                at: [wild(stream), 0.0, 0.0],
                right: [wild(stream), wild(stream), 0.0],
            });
            let out = pull(&mut mixer, 200);
            assert!(out.iter().all(|s| s.abs() <= 1.0), "round {round}");
        }
    }
}

#[test]
fn a_placed_sound_fades_with_distance_and_leans_to_its_side() {
    let mut mixer = mixer(1);
    let sound = steady(&mut mixer);
    let play = Play {
        place: Some(at(0.0, 0.0)),
        ..looped(sound)
    };
    let voice = mixer.play(play).unwrap();
    let settled = |mixer: &mut Mixer, x: f32, z: f32| {
        assert!(mixer.set_place(voice, at(x, z)));
        let out = pull(mixer, 400);
        (out[798], out[799])
    };
    let (left, right) = settled(&mut mixer, 0.0, 1.0);
    assert!((left - right).abs() < 1e-6 && (left - 0.5 * 0.5_f32.sqrt()).abs() < 1e-6);
    let mut last = left;
    for metres in 2..=11_u8 {
        let (ahead, _) = settled(&mut mixer, 0.0, f32::from(metres));
        assert!(ahead < last, "no quieter at {metres}");
        last = ahead;
    }
    assert!(last.abs() < f32::EPSILON, "silent from `far` on");
    let (left, right) = settled(&mut mixer, 6.0, 0.0);
    assert!(left.abs() < 1e-6 && right > 0.1);
    assert_eq!(settled(&mut mixer, -6.0, 0.0), (right, left));
    mixer.set_listener(Listener {
        at: [0.0; 3],
        right: [-9.0, 0.0, 0.0],
    });
    assert_eq!(settled(&mut mixer, -6.0, 0.0), (left, right));
}

#[test]
fn a_clip_plays_once_or_loops_and_follows_its_pitch() {
    let mut mixer = mixer(2);
    let ramp = mixer.add_clip(&[0.0, 0.2, 0.4, 0.6], RATE / 2).unwrap();
    let once = mixer.play(Play::new(ramp)).unwrap();
    let gain = 0.5_f32.sqrt();
    let heard = side(&pull(&mut mixer, 10), 1);
    for (sample, want) in heard
        .iter()
        .zip([0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.3, 0.0])
    {
        assert!((sample - want * gain).abs() < 1e-5, "{heard:?}");
    }
    assert!(!mixer.playing(once) && mixer.voices() == 0);
    let play = Play {
        pitch: 2.0,
        ..looped(ramp)
    };
    let bed = mixer.play(play).unwrap();
    let heard = side(&pull(&mut mixer, 400), 0);
    assert!(mixer.playing(bed));
    for pair in heard.windows(5) {
        assert!((pair[0] - pair[4]).abs() < 1e-6);
    }
    let empty = mixer.add_clip(&[], RATE).unwrap();
    assert_eq!(mixer.play(looped(empty)), None);
}

#[test]
fn bus_and_voice_fades_are_smooth_and_a_stop_ends_the_voice() {
    let mut mixer = mixer(2);
    let sound = steady(&mut mixer);
    let music = mixer.add_bus(1.0).unwrap();
    let play = Play {
        bus: music,
        fade_in: 0.1,
        ..looped(sound)
    };
    let voice = mixer.play(play).unwrap();
    let mut out = side(&pull(&mut mixer, 1700), 0);
    assert!(out[0].abs() < 1e-6 && out[1699] > 0.35);
    assert!(mixer.set_bus(music, 0.5, 0.1));
    out.extend(side(&pull(&mut mixer, 1700), 0));
    assert!((out[3399] - out[1699] * 0.5).abs() < 1e-6);
    assert!(mixer.set_bus(BusId::MASTER, 0.5, 0.0));
    out.extend(side(&pull(&mut mixer, 400), 0));
    assert!((out[3799] - out[1699] * 0.25).abs() < 1e-6);
    assert!(mixer.stop(voice, 0.1) && !mixer.playing(voice));
    out.extend(side(&pull(&mut mixer, 1700), 0));
    assert_eq!((out[5499], mixer.voices()), (0.0, 0));
    assert!(!mixer.stop(voice, 0.1), "it has ended");
    assert!(
        out.windows(2).all(|w| (w[0] - w[1]).abs() < 2e-3),
        "a click"
    );
    assert!(!mixer.set_bus(BusId(9), 1.0, 0.0) && !mixer.set_volume(voice, 1.0, 0.0));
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
fn a_very_slow_sway_never_sticks() {
    let mut mixer = Mixer::new(192_000, 1, Seed(177));
    let sway = Sway {
        hz: 0.005,
        level: 1.0,
        cutoff: 0.0,
    };
    let flat = Layer {
        sway,
        ..held(Source::tone(Wave::Saw, 0.0))
    };
    let sound = one(&mut mixer, flat);
    mixer.play(looped(sound)).unwrap();
    let mut last = 9.0;
    for second in 0..130 {
        let level = pull(&mut mixer, 192_000)[0];
        assert!((level - last).abs() > 1e-6, "{level} again at {second} s");
        last = level;
    }
}

#[test]
fn a_second_stop_can_only_end_a_voice_sooner() {
    let mut mixer = mixer(1);
    let sound = steady(&mut mixer);
    let play = Play {
        priority: 9,
        ..looped(sound)
    };
    let voice = mixer.play(play).unwrap();
    let mut out = side(&pull(&mut mixer, 400), 0);
    assert!(mixer.stop(voice, 30.0));
    out.extend(side(&pull(&mut mixer, 400), 0));
    assert_eq!(mixer.play(looped(sound)), None, "still fading");
    assert!(mixer.stop(voice, 0.0) && mixer.stop(voice, 30.0));
    out.extend(side(&pull(&mut mixer, 161), 0));
    assert_eq!((out[960], mixer.voices()), (0.0, 0));
    assert!(
        out.windows(2).all(|w| (w[0] - w[1]).abs() < 3e-3),
        "a click"
    );
    assert!(!mixer.stop(voice, 0.0) && mixer.play(looped(sound)).is_some());
}

#[test]
fn a_full_mixer_gives_up_the_least_important_then_quietest_then_oldest() {
    let mut mixer = mixer(3);
    let sound = steady(&mut mixer);
    let play = |mixer: &mut Mixer, priority, volume| {
        let play = Play {
            priority,
            volume,
            ..looped(sound)
        };
        mixer.play(play)
    };
    let quiet = play(&mut mixer, 1, 0.1).unwrap();
    let old = play(&mut mixer, 0, 0.5).unwrap();
    let new = play(&mut mixer, 0, 0.5).unwrap();
    assert_eq!(play(&mut mixer, 0, 0.4), None, "weaker than all of them");
    assert_eq!(mixer.voices(), 3);
    let same = play(&mut mixer, 0, 0.5).unwrap();
    assert!(!mixer.playing(old) && mixer.playing(new));
    let before = pull(&mut mixer, 400);
    play(&mut mixer, 2, 0.5).unwrap();
    play(&mut mixer, 2, 0.5).unwrap();
    assert!(!mixer.playing(new) && !mixer.playing(same) && mixer.playing(quiet));
    assert_eq!(mixer.voices(), 3);
    let after = pull(&mut mixer, 400);
    assert!(rms(&before) > 0.1 && rms(&after) > 0.1);
}

#[test]
fn more_plays_than_voices_within_one_fade_never_click() {
    for most in [1, 8] {
        for gap in [0, 1, 32, 100] {
            for plays in 1..=most * 3 {
                let mut mixer = mixer(most);
                let bed = steady(&mut mixer);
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
    let sound = steady(&mut mixer);
    let silence = mixer.add_clip(&[0.0], RATE).unwrap();
    mixer.play(looped(sound)).unwrap();
    mixer.play(looped(silence)).unwrap();
    assert_eq!(rms(&pull(&mut mixer, 400)), 0.0);
}

#[test]
fn a_fading_voice_still_moves() {
    let mut mixer = mixer(1);
    let sound = steady(&mut mixer);
    let play = Play {
        place: Some(at(-6.0, 0.0)),
        ..looped(sound)
    };
    let voice = mixer.play(play).unwrap();
    pull(&mut mixer, 400);
    assert!(mixer.stop(voice, 1.0) && mixer.set_place(voice, at(6.0, 0.0)));
    let out = pull(&mut mixer, 400);
    assert!(out[798].abs() < 1e-6 && out[799] > 0.05);
    pull(&mut mixer, SECOND);
    assert!(!mixer.set_place(voice, at(6.0, 0.0)), "it has ended");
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
    let filter = |hz| filtered(Source::Noise, Pass::Low, hz, 0.7);
    let (pitched, plain) = (
        play(8_000, filter(5_000.0), 0.5),
        play(8_000, filter(2_500.0), 1.0),
    );
    assert!(pitched == plain, "a filter follows the pitch alike");
}

#[test]
fn a_sway_that_never_moves_changes_nothing() {
    let sway = Sway {
        hz: 0.0,
        level: 1.0,
        cutoff: 1.0,
    };
    let plain = filtered(Source::tone(Wave::Saw, 220.0), Pass::Low, 800.0, 0.7);
    assert_eq!(solo(Layer { sway, ..plain }), solo(plain));
}

#[test]
fn tones_hold_their_pitch_and_filters_keep_their_side() {
    for wave in [Wave::Sine, Wave::Triangle, Wave::Saw] {
        let heard = solo(held(Source::tone(wave, 440.0)));
        assert!(crossings(&heard).abs_diff(880) <= 2, "{wave:?}");
    }
    let sine = solo(held(Source::tone(Wave::Sine, 100.0)));
    assert!((sine[40] - 0.5_f32.sqrt().min(0.8)).abs() < 1e-3);
    let low = |hz| filtered(Source::tone(Wave::Sine, hz), Pass::Low, 500.0, 0.7);
    let high = |hz| filtered(Source::tone(Wave::Sine, hz), Pass::High, 500.0, 0.7);
    let band = |hz| filtered(Source::tone(Wave::Sine, hz), Pass::Band, 500.0, 5.0);
    let loud = |layer| rms(&solo(layer)) > 0.4;
    let soft = |layer| rms(&solo(layer)) < 0.05;
    assert!(loud(low(50.0)) && soft(low(5000.0)));
    assert!(soft(high(50.0)) && loud(high(5000.0)));
    assert!(loud(band(500.0)) && soft(band(50.0)) && soft(band(5000.0)));
}

#[test]
fn recipes_cover_gusts_crackle_thumps_and_steps() {
    let gust = Sway {
        hz: 4.0,
        level: 1.0,
        cutoff: 0.0,
    };
    let wind = solo(Layer {
        sway: gust,
        ..filtered(Source::Noise, Pass::Low, 400.0, 0.7)
    });
    let levels: Vec<f32> = wind.chunks(1600).map(rms).collect();
    let (most, least) = (
        levels.iter().copied().fold(0.0, f32::max),
        levels.iter().copied().fold(1.0, f32::min),
    );
    assert!(most > least * 2.0 && least > 0.0, "{levels:?}");

    let fire = solo(held(Source::Crackle { per_second: 12.0 }));
    let quiet = fire.iter().filter(|s| s.abs() < 1e-3).count();
    assert!(quiet > SECOND * 3 / 4 && fire.iter().any(|s| s.abs() > 0.2));

    let thump = solo(Layer::new(Source::Tone {
        wave: Wave::Sine,
        hz: 200.0,
        to_hz: 50.0,
        glide: 0.2,
    }));
    assert!(crossings(&thump[..1600]) > crossings(&thump[2800..4400]) * 2);
    assert!(rms(&thump[..800]) > rms(&thump[3000..3800]) * 3.0);
    assert_eq!(rms(&thump[4900..]), 0.0);

    let heel = Layer::new(Source::Noise);
    let toe = Layer {
        envelope: Envelope {
            delay: 0.5,
            ..heel.envelope
        },
        ..heel
    };
    let mut mixer = mixer(1);
    let layers = vec![heel, toe];
    let step = mixer.add_recipe(&Recipe { layers }).unwrap();
    let voice = mixer.play(Play::new(step)).unwrap();
    let heard = side(&pull(&mut mixer, SECOND * 3 / 4), 0);
    assert_eq!(rms(&heard[5000..7900]), 0.0);
    assert!(rms(&heard[..1000]) > 0.1 && rms(&heard[8000..9000]) > 0.1);
    assert!(mixer.playing(voice));
    pull(&mut mixer, SECOND);
    assert!(!mixer.playing(voice));
}

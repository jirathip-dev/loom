use super::*;

const RATE: u32 = 8_000;

fn shaped(source: Source, level: f32, [late, attack, hold, fall]: [f32; 4]) -> Layer {
    let envelope = Envelope {
        delay: late,
        attack,
        hold,
        decay: fall,
    };
    Layer {
        level,
        envelope,
        ..Layer::new(source)
    }
}

#[test]
fn a_layer_with_no_level_or_no_length_is_not_audible() {
    for shape in [
        [0.0, 0.1, 0.0, 0.0],
        [0.0, 0.0, 0.1, 0.0],
        [0.0, 0.0, 0.0, 0.1],
    ] {
        let loud = |level| shaped(Source::Noise, level, shape).audible(RATE, 1.0);
        assert!(loud(0.1), "{shape:?}");
        for level in [0.0, -1.0, f32::NAN] {
            assert!(!loud(level), "{level} {shape:?}");
        }
    }
    let lasts = |shape| shaped(Source::Noise, 1.0, shape).audible(RATE, 1.0);
    assert!(!lasts([1.0, 0.0, -1.0, f32::NAN]));
    assert!(!lasts([0.0, 1e-9, 1e-9, 1e-9]), "less than a sample");
    let one = 1.0 / 8_000.0;
    assert!(!lasts([0.0, one, 0.0, 0.0]) && lasts([0.0, one, 0.0, one]));
}

#[test]
fn a_source_that_never_leaves_zero_is_not_audible() {
    let tone = |wave, [hz, to_hz, glide]: [f32; 3]| Source::Tone {
        wave,
        hz,
        to_hz,
        glide,
    };
    let crackle = |per_second| Source::Crackle { per_second };
    let known = [
        (Source::Noise, true),
        (crackle(500.0), true),
        (crackle(0.0), false),
        (crackle(-1.0), false),
        (crackle(f32::NAN), false),
        (tone(Wave::Sine, [0.0, 0.0, 0.1]), false),
        (tone(Wave::Triangle, [0.0, -3.0, 0.1]), false),
        (tone(Wave::Saw, [0.0, 0.0, 0.0]), true),
    ];
    for (source, audible) in known {
        let layer = shaped(source, 1.0, [0.0, 0.01, 0.1, 0.1]);
        assert_eq!(layer.audible(RATE, 1.0), audible, "{source:?}");
        assert_eq!(heard(layer, 1.0), audible, "{source:?}");
    }
}

fn heard(layer: Layer, length: f32) -> bool {
    let mut mixer = crate::Mixer::new(RATE, 1, loom_streams::Seed(1));
    let layers = vec![layer];
    let sound = mixer.add_recipe(&Recipe { layers }).unwrap();
    let play = crate::Play::new(sound);
    let started = mixer.play(crate::Play { length, ..play }).is_some();
    let mut out = [0.0; 100];
    started
        && (0..40).any(|_| {
            mixer.fill(&mut out);
            out.iter().any(|one| *one != 0.0)
        })
}

#[test]
fn a_layer_of_a_few_samples_is_audible_just_when_the_mixer_makes_a_sound_of_it() {
    let sample = 1.0 / 8_000.0;
    let tones = (0..36).map(|n| Source::Tone {
        wave: [Wave::Sine, Wave::Triangle, Wave::Saw][n % 3],
        hz: [0.0, 440.0][n / 3 % 2],
        to_hz: [0.0, 440.0][n / 6 % 2],
        glide: [0.0, sample, sample * 9.0][n / 12],
    });
    let filter = |pass, hz, q| Filter { pass, hz, q };
    let filters = [
        filter(Pass::All, 1_000.0, 0.7),
        filter(Pass::Low, 1_500.0, 0.7),
        filter(Pass::Low, 0.0, 20.0),
        filter(Pass::Band, 900.0, 6.0),
        filter(Pass::High, 3_000.0, 0.1),
    ];
    for filter in filters {
        let mut seen = [0; 2];
        for source in tones.clone().chain([Source::Noise]) {
            for n in 0..64_u8 {
                let shape = [n % 4, n / 4 % 4, n / 16].map(|one| f32::from(one) * sample);
                let layer = Layer {
                    filter,
                    ..shaped(source, 1.0, [0.0, shape[0], shape[1], shape[2]])
                };
                for length in [0.0, 0.24, 0.6, 1.0, 2.0, 4.0, 99.0] {
                    let audible = layer.audible(RATE, length);
                    assert_eq!(audible, heard(layer, length), "{length} {layer:?}");
                    seen[usize::from(audible)] += 1;
                }
            }
        }
        assert!(seen.iter().all(|count| *count > 1_000), "{seen:?}");
    }
}

#[test]
fn a_recipe_keeps_its_first_sixteen_layers() {
    for (count, kept) in [(0, 0), (3, 3), (16, 16), (17, 16)] {
        let layers = vec![Layer::new(Source::Noise); count];
        assert_eq!(Recipe { layers }.kept().len(), kept);
    }
}

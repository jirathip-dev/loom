use super::*;
use loom_audio::{Layer, Part, Source, Wave};
use loom_streams::Seed;

const HZ: u32 = 48_000;

fn steps(ticks: u16, notes: &str, secs: Option<f64>) -> Vec<u64> {
    let mut mixer = Mixer::new(HZ, 64, Seed(1));
    let part = Part {
        layers: vec![Layer::new(Source::tone(Wave::Sine, 440.0))],
        volume: 0.5,
        notes,
    };
    let song = Song::new(&mut mixer, 5, [part]);
    let cue = Cue {
        secs,
        ..Cue::song(0.0, song, ticks)
    };
    let mut score = Score::new([(&cue, 100.0)].into_iter(), HZ);
    let next = || {
        let due = score.due();
        score.step(&mut mixer);
        due
    };
    std::iter::from_fn(next).take(1_000).collect()
}

#[test]
fn a_song_that_is_over_is_due_no_more() {
    let ticks = [100, 1_060, 2_020, 2_980, 3_940];
    assert_eq!(steps(50, "A4", None), [&ticks[..], &[4_900]].concat());
    assert_eq!(steps(u16::MAX, "A4 . A4", None).len(), 16);
    assert_eq!(steps(50, "", None), [100], "it has no notes");
}

#[test]
fn a_song_told_to_stop_is_due_no_more() {
    assert_eq!(steps(50, "A4 A4", Some(0.05)), [100, 1_060, 2_020]);
    assert_eq!(steps(50, "A4 A4", Some(0.0)), [0; 0]);
}

#[test]
fn a_cue_late_in_a_long_film_keeps_its_sample() {
    let mut mixer = Mixer::new(HZ, 1, Seed(1));
    let Some(sound) = mixer.add_clip(&[0.5], HZ) else {
        unreachable!("it has a sample")
    };
    for frame in 0..120_u32 {
        let at = 131_072.0 + f64::from(frame) / 120.0;
        let cue = Cue::sound(at, Play::new(sound));
        let score = Score::new([(&cue, later(0.0, cue.at, HZ))].into_iter(), HZ);
        let want = 131_072 * u64::from(HZ) + u64::from(frame) * 400;
        assert_eq!(score.due(), Some(want), "frame {frame}");
    }
}

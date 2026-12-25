use loom_streams::Seed;

use super::queue::{Feed, Speaker, i16_sample, i32_sample, queue};
use super::{Output, Status};
use crate::{Envelope, Layer, Mixer, Place, Play, Recipe, Source, VoiceId, Wave};

const RATE: u32 = 48_000;
const CUSHION: usize = 480;

fn pair(rate: u32, channels: u16) -> (Feed, Speaker) {
    queue(rate, channels, 0.01).unwrap()
}

fn pull(speaker: &mut Speaker, samples: usize) -> Vec<f32> {
    let mut out = vec![9.0; samples];
    speaker.fill(&mut out, |s| s);
    out
}

fn hum(rate: u32, hz: f32) -> Mixer {
    let mut mixer = Mixer::new(rate, 4, Seed(185));
    let layer = Layer {
        envelope: Envelope {
            delay: 0.0,
            attack: 0.0,
            hold: 60.0,
            decay: 0.0,
        },
        ..Layer::new(Source::tone(Wave::Sine, hz))
    };
    let layers = vec![layer];
    let sound = mixer.add_recipe(&Recipe { layers }).unwrap();
    mixer.play(Play::new(sound)).unwrap();
    mixer
}

fn level(value: f32) -> Mixer {
    let mut mixer = Mixer::new(RATE, 4, Seed(185));
    let sound = mixer.add_clip(&[value], RATE).unwrap();
    let looped = true;
    mixer
        .play(Play {
            looped,
            ..Play::new(sound)
        })
        .unwrap();
    mixer
}

fn steepest(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn at_the_devices_rate_the_queue_hands_over_the_mixers_own_samples() {
    let (mut feed, mut speaker) = pair(RATE, 2);
    let (mut queued, mut direct) = (hum(RATE, 440.0), hum(RATE, 440.0));
    let mut heard = Vec::new();
    for _ in 0..10 {
        feed.pump(&mut queued);
        heard.extend(pull(&mut speaker, CUSHION * 2));
    }
    let mut want = vec![0.0; heard.len()];
    direct.fill(&mut want);
    assert_eq!(heard[CUSHION * 2..], want[CUSHION * 2..]);
    assert_eq!(feed.missed(), 0);
}

#[test]
fn a_tone_keeps_its_pitch_and_level_at_every_pair_of_rates() {
    for (mixed, device) in [
        (48_000, 44_100),
        (44_100, 48_000),
        (16_000, 48_000),
        (48_000, 8_000),
        (8_000, 192_000),
        (192_000, 11_025),
    ] {
        let (mut feed, mut speaker) = pair(device, 1);
        let mut mixer = hum(mixed, 200.0);
        let mut heard = Vec::new();
        for _ in 0..100 {
            feed.pump(&mut mixer);
            heard.extend(pull(&mut speaker, usize::try_from(device).unwrap() / 100));
        }
        let turns = heard.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        let turns = turns.count();
        assert!(
            (199..=201).contains(&turns),
            "{mixed} to {device}: {turns} turns"
        );
        let peak = heard[heard.len() / 2..]
            .iter()
            .fold(0.0, |a: f32, b| a.max(*b));
        assert!(
            (0.66..0.72).contains(&peak),
            "{mixed} to {device}: peak {peak}"
        );
        assert_eq!(feed.missed(), 0);
    }
}

#[test]
fn stereo_reaches_any_number_of_channels() {
    for channels in [1, 2, 3, 6, 8] {
        let (mut feed, mut speaker) = pair(RATE, channels);
        let mut mixer = level(0.5);
        let place = Place {
            at: [5.0, 0.0, 0.0],
            near: 5.0,
            far: 6.0,
        };
        assert!(mixer.set_place(VoiceId(0), place));
        let mut heard = Vec::new();
        for _ in 0..4 {
            feed.pump(&mut mixer);
            heard = pull(&mut speaker, CUSHION * usize::from(channels));
        }
        let mut want = vec![0.0; usize::from(channels)];
        if channels == 1 {
            want[0] = 0.25;
        } else {
            want[1] = 0.5;
        }
        assert_eq!(heard[heard.len() - want.len()..], want[..]);
    }
}

#[test]
fn every_format_reaches_its_ends_and_never_wraps() {
    assert_eq!(
        [-1.0, 0.0, 0.5, 1.0, 1.5].map(i16_sample),
        [-32_767, 0, 16_384, 32_767, 32_767]
    );
    assert_eq!(
        [-1.0, 0.0, 1.0, 1.5].map(i32_sample),
        [-i32::MAX, 0, i32::MAX, i32::MAX]
    );
    let (mut feed, mut speaker) = pair(RATE, 2);
    feed.pump(&mut hum(RATE, 440.0));
    let mut out = [1_i16; 64];
    speaker.fill(&mut out, i16_sample);
    assert_eq!(out[0], 0);
    assert!(out[62] > 500, "{out:?}");
}

#[test]
fn a_late_pump_fades_to_silence_counts_it_and_fades_back() {
    let (mut feed, mut speaker) = pair(RATE, 1);
    let mut mixer = level(0.8);
    let early = pull(&mut speaker, CUSHION);
    assert!(early.iter().all(|s| *s == 0.0));
    assert_eq!(feed.missed(), 0, "nothing is late before the first pump");
    let mut heard = Vec::new();
    for pumped in [true, true, true, false, false, false, true, true] {
        if pumped {
            feed.pump(&mut mixer);
        }
        heard.extend(pull(&mut speaker, CUSHION));
    }
    assert!(steepest(&heard) < 0.003, "{}", steepest(&heard));
    assert!(heard[CUSHION * 5..CUSHION * 6].iter().all(|s| *s == 0.0));
    assert!(*heard.last().unwrap() > 0.5);
    assert_eq!(feed.missed(), 960);
}

#[test]
fn a_full_queue_leaves_the_mixer_where_it_is() {
    let (mut feed, mut speaker) = pair(RATE, 1);
    let mut mixer = hum(RATE, 440.0);
    for _ in 0..100 {
        feed.pump(&mut mixer);
    }
    let heard = pull(&mut speaker, CUSHION * 2);
    assert_eq!(feed.missed(), 480, "only the cushion was queued");
    let mut want = hum(RATE, 440.0);
    let mut stereo = vec![0.0; CUSHION * 2];
    want.fill(&mut stereo);
    let at = CUSHION - 1;
    let mono = f32::midpoint(stereo[at * 2], stereo[at * 2 + 1]);
    assert!((heard[at] - mono).abs() < 1e-6);
}

#[test]
fn a_device_with_blocks_beyond_the_cushion_is_kept_fed() {
    let (mut feed, mut speaker) = pair(RATE, 2);
    let mut mixer = level(0.5);
    let block = CUSHION * 10;
    feed.pump(&mut mixer);
    pull(&mut speaker, block * 2);
    let missed = feed.missed();
    assert!(missed > 0);
    for _ in 0..20 {
        feed.pump(&mut mixer);
        pull(&mut speaker, block * 2);
    }
    assert_eq!(feed.missed(), missed);
    pull(&mut speaker, usize::try_from(RATE).unwrap() * 20);
    feed.pump(&mut mixer);
    pull(&mut speaker, usize::try_from(RATE).unwrap() * 2);
}

#[test]
fn left_and_right_cross_threads_together() {
    let (mut feed, mut speaker) = pair(RATE, 2);
    let ramp: Vec<f32> = (0..20_000_u16).map(|i| f32::from(i) / 20_000.0).collect();
    let mut mixer = Mixer::new(RATE, 1, Seed(1));
    let sound = mixer.add_clip(&ramp, RATE).unwrap();
    mixer.play(Play::new(sound)).unwrap();
    feed.pump(&mut mixer);
    let device = std::thread::spawn(move || {
        let mut heard = Vec::new();
        while heard.len() < 36_000 {
            heard.extend(pull(&mut speaker, 64));
            std::thread::yield_now();
        }
        heard
    });
    while !device.is_finished() {
        feed.pump(&mut mixer);
    }
    let heard = device.join().unwrap();
    let (left, right): (Vec<f32>, Vec<f32>) =
        heard.as_chunks().0.iter().map(|&[l, r]| (l, r)).unzip();
    assert_eq!(left, right);
}

#[test]
fn a_rate_or_channel_count_out_of_reach_is_refused() {
    for (rate, channels) in [(0, 2), (999, 2), (768_001, 2), (u32::MAX, 2), (RATE, 0)] {
        assert!(queue(rate, channels, 0.05).is_none(), "{rate} {channels}");
    }
    for cushion in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        let (mut feed, mut speaker) = queue(768_000, 2, cushion).unwrap();
        feed.pump(&mut level(0.5));
        pull(&mut speaker, 7_680 * 2);
        assert_eq!(feed.missed(), 0);
    }
}

#[test]
fn with_no_device_the_mixer_still_moves_and_its_sounds_end() {
    let mut mixer = Mixer::new(RATE, 1, Seed(1));
    let sound = mixer.add_clip(&vec![0.5; 4_800], RATE).unwrap();
    let voice = mixer.play(Play::new(sound)).unwrap();
    let mut output = Output::silent();
    assert_eq!((output.status(), output.rate()), (&Status::Silent, RATE));
    for dt in [0.05, f32::NAN, -1.0, 0.049] {
        output.pump(&mut mixer, dt);
        assert!(mixer.playing(voice));
    }
    output.pump(&mut mixer, f32::MAX);
    assert!(!mixer.playing(voice));
    assert_eq!(output.missed(), 0);
}

#[test]
fn a_lost_device_is_reported_and_the_mixer_moves_on_without_it() {
    let (feed, mut speaker) = pair(44_100, 2);
    let mut output = Output {
        status: Status::Playing,
        rate: feed.rate(),
        missed: 0,
        feed: Some(feed),
        device: None,
        unheard: Vec::new(),
    };
    let mut mixer = Mixer::new(RATE, 1, Seed(1));
    let sound = mixer.add_clip(&vec![0.5; 4_800], RATE).unwrap();
    let voice = mixer.play(Play::new(sound)).unwrap();
    output.pump(&mut mixer, 0.2);
    assert!(mixer.playing(voice), "the device sets the pace, not dt");
    pull(&mut speaker, 44_100);
    let missed = output.missed();
    assert!(missed > 0);
    speaker.alarm().raise();
    assert_eq!(output.status(), &Status::Playing);
    output.pump(&mut mixer, 0.2);
    assert_eq!((output.status(), output.missed()), (&Status::Lost, missed));
    assert!(!mixer.playing(voice));
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn only_an_error_that_ends_the_stream_loses_the_device() {
    use super::device::{ends, status};
    use cpal::{Error, ErrorKind};

    for kind in [
        ErrorKind::DeviceNotAvailable,
        ErrorKind::StreamInvalidated,
        ErrorKind::BackendError,
    ] {
        assert!(ends(kind), "{kind:?}");
    }
    for kind in [ErrorKind::DeviceChanged, ErrorKind::Xrun] {
        assert!(!ends(kind), "{kind:?}");
    }
    let of = |kind| status(&Error::with_message(kind, "why"));
    assert_eq!(of(ErrorKind::DeviceNotAvailable), Status::NoDevice);
    assert_eq!(
        of(ErrorKind::UnsupportedConfig),
        Status::Unsupported("why".into())
    );
    assert_eq!(of(ErrorKind::DeviceBusy), Status::Refused("why".into()));
}

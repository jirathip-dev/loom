use loom_streams::Seed;

use super::queue::{Feed, Speaker, i16_sample, i32_sample, queue};
use super::{Output, Status};
use crate::{Envelope, Layer, Mixer, Place, Play, Recipe, Source, VoiceId, Wave};

const RATE: u32 = 48_000;
const CUSHION: usize = 480;

fn pair(rate: u32, channels: u16) -> (Feed, Speaker) {
    queue(rate, channels, 0.01).unwrap()
}

fn fed(feed: Feed) -> Output {
    Output {
        status: Status::Playing,
        rate: feed.rate(),
        missed: 0,
        feed: Some(feed),
        device: None,
        unheard: Vec::new(),
    }
}

impl Output {
    pub(crate) fn simulated() -> (Self, impl FnMut(usize) -> Vec<f32>) {
        let (feed, mut speaker) = pair(RATE, 2);
        (fed(feed), move |frames| pull(&mut speaker, frames * 2))
    }

    pub(crate) fn unsupported() -> Self {
        Self::from_device(Err(Status::Unsupported("0 channels".into())))
    }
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
fn with_no_device_a_second_of_the_game_is_a_second_of_the_mixer() {
    let mut mixer = Mixer::new(RATE, 1, Seed(1));
    let sound = mixer.add_clip(&vec![0.5; 4_800], RATE).unwrap();
    let voice = mixer.play(Play::new(sound)).unwrap();
    let mut output = Output::silent();
    output.pump(&mut mixer, 0.099);
    assert!(mixer.playing(voice));
    output.pump(&mut mixer, 0.002);
    assert!(!mixer.playing(voice));
}

#[test]
fn every_resampled_frame_lies_on_the_line_between_two_mixed_ones() {
    for (mixed, device) in [
        (48_000, 44_100),
        (16_000, 48_000),
        (48_000, 8_000),
        (11_025, 192_000),
    ] {
        let place = Place {
            at: [3.0, 4.0, 0.0],
            near: 5.0,
            far: 6.0,
        };
        let placed = || {
            let mut mixer = hum(mixed, 700.0);
            assert!(mixer.set_place(VoiceId(0), place));
            mixer
        };
        let (mut feed, mut speaker) = pair(device, 2);
        let (mut queued, mut direct) = (placed(), placed());
        let frames = usize::try_from(device / 100).unwrap();
        let mut heard = Vec::new();
        for _ in 0..4 {
            feed.pump(&mut queued);
            heard.extend(pull(&mut speaker, frames * 2));
        }
        let mut whole = vec![0.0; usize::try_from(mixed / 25 + 2).unwrap() * 2];
        direct.fill(&mut whole);
        let faded = frames * 2;
        for (i, frame) in heard.as_chunks::<2>().0.iter().enumerate().skip(faded) {
            let at = u64::try_from(i).unwrap() * u64::from(mixed);
            let from = usize::try_from(at / u64::from(device)).unwrap() * 2;
            let part =
                f64::from(u32::try_from(at % u64::from(device)).unwrap()) / f64::from(device);
            for (side, heard) in frame.iter().enumerate() {
                let ends = [from + side, from + side + 2].map(|n| f64::from(whole[n]));
                let want = ends[0] * (1.0 - part) + ends[1] * part;
                assert!(
                    (f64::from(*heard) - want).abs() < 1e-6,
                    "{mixed} to {device}: frame {i} side {side}: {heard}, not {want}"
                );
            }
        }
    }
}

#[test]
fn a_block_is_counted_in_frames_whatever_its_channels() {
    let (mut feed, mut speaker) = pair(RATE, 2);
    let mut mixer = level(0.5);
    for _ in 0..3 {
        feed.pump(&mut mixer);
        pull(&mut speaker, CUSHION * 2);
    }
    feed.pump(&mut mixer);
    assert_eq!(feed.missed(), 0);
    pull(&mut speaker, CUSHION * 2 * 2);
    assert_eq!(feed.missed(), 0, "the cushion and a block were queued");
    pull(&mut speaker, 2);
    assert_eq!(feed.missed(), 1, "and no more");
    let (mut feed, mut speaker) = pair(RATE, 2);
    feed.expect_block(960);
    feed.pump(&mut mixer);
    pull(&mut speaker, CUSHION * 3 * 2);
    assert_eq!(
        feed.missed(),
        0,
        "a block told of before the first is queued"
    );
    pull(&mut speaker, 2);
    assert_eq!(feed.missed(), 1);
}

#[test]
fn a_lost_device_is_reported_and_the_mixer_moves_on_without_it() {
    let (feed, mut speaker) = pair(44_100, 2);
    let mut output = fed(feed);
    assert_eq!(output.rate(), 44_100);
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

#[cfg(not(feature = "device"))]
#[test]
fn without_the_device_feature_an_output_is_silent_and_time_goes_on() {
    let mut output = Output::open(0.04);
    assert_eq!(output.status(), &Status::Silent);
    let mut mixer = Mixer::new(RATE, 1, Seed(1));
    let sound = mixer.add_clip(&vec![0.5; 4_800], RATE).unwrap();
    let voice = mixer.play(Play::new(sound)).unwrap();
    output.pump(&mut mixer, 0.2);
    assert!(!mixer.playing(voice));
}

#[cfg(all(
    feature = "device",
    any(
        target_os = "macos",
        target_os = "windows",
        target_os = "ios",
        all(target_os = "linux", linux_devices)
    )
))]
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

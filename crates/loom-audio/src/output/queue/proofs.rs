use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use loom_streams::Seed;

use super::{BLOCK, Feed, Shared, Speaker, i16_sample, i32_sample, packed, queue, unpacked};
use crate::level::Ramp;
use crate::mixer::Mixer;

const SLOTS: usize = 3;
const CHANNELS: usize = 2;

fn sample() -> f32 {
    let value: f32 = kani::any();
    kani::assume((-1.0..=1.0).contains(&value));
    value
}

fn shared(written: u64, read: u64) -> Arc<Shared> {
    let frames: [AtomicU64; SLOTS] = Default::default();
    Arc::new(Shared {
        frames: Box::new(frames),
        written: AtomicU64::new(written),
        read: AtomicU64::new(read),
        largest: AtomicU64::new(0),
        missed: AtomicU64::new(0),
        lost: AtomicBool::new(false),
    })
}

fn speaker(shared: &Arc<Shared>, smooth: u32) -> Speaker {
    Speaker {
        shared: Arc::clone(shared),
        channels: CHANNELS,
        smooth,
        flowing: false,
        last: [0.0; 2],
        step: [Ramp::fixed(0.0); 2],
    }
}

#[kani::proof]
fn a_frame_survives_the_queue_bit_for_bit() {
    let frame: [f32; 2] = kani::any();
    let out = unpacked(packed(frame));
    assert!(out.map(f32::to_bits) == frame.map(f32::to_bits));
}

#[kani::proof]
fn a_short_device_sample_keeps_its_side_and_never_overflows() {
    let value = sample();
    let short = i16_sample(value);
    assert!((-32_767..=32_767).contains(&short));
    assert!(value < 0.0 || short >= 0);
    assert!(value > 0.0 || short <= 0);
}

#[kani::proof]
fn a_long_device_sample_keeps_its_side_and_never_overflows() {
    let value = f32::from(kani::any::<i16>()) / 32_768.0;
    let long = i32_sample(value);
    assert!(long > i32::MIN);
    assert!(value < 0.0 || long >= 0);
    assert!(value > 0.0 || long <= 0);
    assert!(i32_sample(1.0) == i32::MAX);
}

#[kani::proof]
#[kani::unwind(4)]
fn the_device_reads_only_what_was_written_and_counts_the_rest() {
    let (written, read): (u64, u64) = (kani::any(), kani::any());
    kani::assume(read <= written && written - read <= SLOTS as u64);
    let shared = shared(written, read);
    let mut out = [1.0_f32; 2 * CHANNELS];
    speaker(&shared, 0).fill(&mut out, |s| s);
    let asked = 2_u64;
    let taken = asked.min(written - read);
    assert!(shared.read.load(Ordering::Relaxed) == read + taken);
    assert!(shared.written.load(Ordering::Relaxed) == written);
    let missed = if written > 0 { asked - taken } else { 0 };
    assert!(shared.missed.load(Ordering::Relaxed) == missed);
    assert!(shared.largest.load(Ordering::Relaxed) == asked);
}

fn played(speaker: &mut Speaker, queued: Option<f32>, last: f32) -> [f32; 2] {
    speaker.last = [last, 0.0];
    speaker.flowing = kani::any();
    let out = speaker.smoothed(queued.map(|left| [left, 0.0]));
    assert!(speaker.flowing == queued.is_some());
    assert!(speaker.last == out);
    out
}

#[kani::proof]
#[kani::unwind(3)]
fn what_the_device_plays_is_always_in_range() {
    let mut speaker = speaker(&shared(0, 0), kani::any());
    let queued = kani::any::<bool>().then(sample);
    let out = played(&mut speaker, queued, sample());
    assert!(out.iter().all(|s| (-1.0..=1.0).contains(s)));
}

#[kani::proof]
#[kani::unwind(3)]
fn a_queue_running_dry_or_refilling_starts_from_the_last_sample() {
    let coarse = || f32::from(kani::any::<i8>()) * 0.007_812_5;
    let last = coarse();
    let mut speaker = speaker(&shared(0, 0), 480);
    speaker.last = [last, 0.0];
    speaker.flowing = kani::any();
    let queued = (!speaker.flowing).then(|| [coarse(), 0.0]);
    assert!(speaker.smoothed(queued) == [last, 0.0]);
}

#[kani::proof]
#[kani::unwind(2)]
fn a_queue_refuses_no_channels_and_a_rate_no_device_has() {
    let rate: u32 = kani::any();
    let channels: u16 = kani::any();
    kani::assume(channels == 0 || rate < 1_000 || rate > 768_000);
    assert!(queue(rate, channels, kani::any()).is_none());
}

#[kani::proof]
#[kani::unwind(4)]
fn a_pump_fills_only_the_slots_the_device_has_read() {
    let read = u64::from(kani::any::<u8>());
    let written = read + u64::from(kani::any::<u8>() & 3);
    let shared = shared(written, read);
    let (at, frame): (u64, u64) = (kani::any(), kani::any());
    kani::assume(read <= at && at < written);
    shared.slot(at).unwrap().store(frame, Ordering::Relaxed);
    let largest: u32 = kani::any();
    shared.largest.store(largest.into(), Ordering::Relaxed);
    let cushion: u32 = kani::any();
    let mut mixer = Mixer::new(48_000, 1, Seed(0));
    let mut feed = Feed {
        shared: Arc::clone(&shared),
        rate: mixer.rate(),
        cushion: cushion.into(),
        block: [0.0; BLOCK * 2],
        next: 0,
        from: [0.0; 2],
        to: [0.0; 2],
        between: mixer.rate(),
    };
    feed.pump(&mut mixer);
    let want = u64::from(cushion) + u64::from(largest);
    let end = written.max(read + want.min(SLOTS as u64));
    assert!(shared.written.load(Ordering::Relaxed) == end);
    assert!(shared.read.load(Ordering::Relaxed) == read);
    assert!(shared.slot(at).unwrap().load(Ordering::Relaxed) == frame);
}

#[cfg(kani)]
mod proofs;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::level::{Ramp, clean, float, frames};
use crate::mixer::Mixer;

const BLOCK: usize = 64;
const SMOOTH_SECS: f32 = 0.01;

struct Shared {
    frames: Box<[AtomicU64]>,
    written: AtomicU64,
    read: AtomicU64,
    largest: AtomicU64,
    missed: AtomicU64,
    lost: AtomicBool,
}

impl Shared {
    fn slot(&self, at: u64) -> Option<&AtomicU64> {
        let at = at.checked_rem(count(self.frames.len()))?;
        self.frames.get(usize::try_from(at).ok()?)
    }
}

pub(super) struct Feed {
    shared: Arc<Shared>,
    rate: u32,
    cushion: u64,
    block: [f32; BLOCK * 2],
    next: usize,
    from: [f32; 2],
    to: [f32; 2],
    between: u32,
}

pub(super) struct Speaker {
    shared: Arc<Shared>,
    channels: usize,
    smooth: u32,
    flowing: bool,
    last: [f32; 2],
    step: [Ramp; 2],
}

pub(super) struct Alarm(Arc<Shared>);

impl Alarm {
    pub(super) fn raise(&self) {
        self.0.lost.store(true, Ordering::Relaxed);
    }
}

pub(super) fn queue(rate: u32, channels: u16, cushion: f32) -> Option<(Feed, Speaker)> {
    if channels == 0 || !(1_000..=768_000).contains(&rate) {
        return None;
    }
    let shared = Arc::new(Shared {
        frames: (0..rate).map(|_| AtomicU64::new(0)).collect(),
        written: AtomicU64::new(0),
        read: AtomicU64::new(0),
        largest: AtomicU64::new(0),
        missed: AtomicU64::new(0),
        lost: AtomicBool::new(false),
    });
    let feed = Feed {
        shared: Arc::clone(&shared),
        rate,
        cushion: u64::from(frames(clean(cushion, 0.01, 0.5), rate)),
        block: [0.0; BLOCK * 2],
        next: BLOCK,
        from: [0.0; 2],
        to: [0.0; 2],
        between: rate * 2,
    };
    let speaker = Speaker {
        shared,
        channels: usize::from(channels),
        smooth: frames(SMOOTH_SECS, rate),
        flowing: false,
        last: [0.0; 2],
        step: [Ramp::fixed(0.0); 2],
    };
    Some((feed, speaker))
}

impl Feed {
    pub(super) const fn rate(&self) -> u32 {
        self.rate
    }

    pub(super) fn missed(&self) -> u64 {
        self.shared.missed.load(Ordering::Relaxed)
    }

    pub(super) fn lost(&self) -> bool {
        self.shared.lost.load(Ordering::Relaxed)
    }

    pub(super) fn expect_block(&self, frames: u32) {
        self.shared
            .largest
            .fetch_max(u64::from(frames), Ordering::Relaxed);
    }

    pub(super) fn pump(&mut self, mixer: &mut Mixer) {
        let shared = Arc::clone(&self.shared);
        let want = self.cushion + shared.largest.load(Ordering::Relaxed);
        let end = shared.read.load(Ordering::Acquire) + want.min(count(shared.frames.len()));
        for at in shared.written.load(Ordering::Relaxed)..end {
            let frame = self.resampled(mixer);
            if let Some(slot) = shared.slot(at) {
                slot.store(packed(frame), Ordering::Relaxed);
            }
            shared.written.store(at + 1, Ordering::Release);
        }
    }

    fn resampled(&mut self, mixer: &mut Mixer) -> [f32; 2] {
        while self.between >= self.rate {
            self.between -= self.rate;
            self.from = self.to;
            self.to = self.mixed(mixer);
        }
        let part = float(self.between) / float(self.rate);
        self.between += mixer.rate();
        let ([al, ar], [bl, br]) = (self.from, self.to);
        [al + (bl - al) * part, ar + (br - ar) * part]
    }

    fn mixed(&mut self, mixer: &mut Mixer) -> [f32; 2] {
        if self.next >= BLOCK {
            mixer.fill(&mut self.block);
            self.next = 0;
        }
        let frame = self.block.as_chunks().0.get(self.next).copied();
        self.next += 1;
        frame.unwrap_or_default()
    }
}

impl Speaker {
    pub(super) fn alarm(&self) -> Alarm {
        Alarm(Arc::clone(&self.shared))
    }

    pub(super) fn fill<T: Copy>(&mut self, out: &mut [T], to: fn(f32) -> T) {
        let asked = count(out.len() / self.channels);
        self.shared.largest.fetch_max(asked, Ordering::Relaxed);
        let ready = self.shared.written.load(Ordering::Acquire);
        let mut at = self.shared.read.load(Ordering::Relaxed);
        let mut short = 0;
        for frame in out.chunks_mut(self.channels) {
            let queued = if at < ready {
                self.shared.slot(at)
            } else {
                None
            };
            if queued.is_some() {
                at += 1;
            } else {
                short += 1;
            }
            let [left, right] = self.smoothed(queued.map(|f| unpacked(f.load(Ordering::Relaxed))));
            match frame {
                [one] => *one = to(f32::midpoint(left, right)),
                [l, r, rest @ ..] => {
                    (*l, *r) = (to(left), to(right));
                    rest.fill(to(0.0));
                }
                [] => {}
            }
        }
        if ready > 0 {
            self.shared.missed.fetch_add(short, Ordering::Relaxed);
        }
        self.shared.read.store(at, Ordering::Release);
    }

    fn smoothed(&mut self, queued: Option<[f32; 2]>) -> [f32; 2] {
        let frame = queued.unwrap_or_default();
        if queued.is_some() != self.flowing {
            self.flowing = queued.is_some();
            for ((step, last), now) in self.step.iter_mut().zip(self.last).zip(frame) {
                *step = Ramp::fixed(last - now);
                step.aim(0.0, self.smooth);
            }
        }
        let [left, right] = frame;
        let [l, r] = self.step.each_mut().map(Ramp::next);
        self.last = [left + l, right + r].map(|s| s.clamp(-1.0, 1.0));
        self.last
    }
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

fn packed([left, right]: [f32; 2]) -> u64 {
    (u64::from(left.to_bits()) << 32) + u64::from(right.to_bits())
}

fn unpacked(frame: u64) -> [f32; 2] {
    [frame >> 32, frame & u64::from(u32::MAX)]
        .map(|bits| f32::from_bits(u32::try_from(bits).unwrap_or(0)))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a float cast saturates, and only rounds here"
)]
pub(super) fn i16_sample(sample: f32) -> i16 {
    (sample * 32_767.0).round() as i16
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a float cast saturates, and only rounds here"
)]
pub(super) fn i32_sample(sample: f32) -> i32 {
    (f64::from(sample) * 2_147_483_647.0).round() as i32
}

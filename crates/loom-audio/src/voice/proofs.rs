use std::sync::Arc;

use super::{ONE, Playback, Voice, fixed_point, index};
use crate::level::Ramp;
use crate::mixer::{BusId, VoiceId};

const LENGTH: usize = 3;

fn clip(at: u64, step: u64, looped: bool) -> Playback {
    let samples: [i8; LENGTH] = kani::any();
    let samples = samples.map(|s| f32::from(s) * 0.007_812_5);
    Playback::Clip {
        samples: Arc::new(samples),
        at,
        step,
        looped,
    }
}

fn cursor(playback: &Playback) -> u64 {
    match playback {
        Playback::Clip { at, .. } => *at,
        Playback::Layers(_) => unreachable!(),
    }
}

fn any_step() -> u64 {
    let speed: f64 = kani::any();
    kani::assume(!speed.is_nan());
    fixed_point(speed)
}

fn voice(playback: Playback, stopping: bool, level: Ramp) -> Voice {
    Voice {
        id: VoiceId(0),
        bus: BusId::MASTER,
        priority: 0,
        place: None,
        volume: 1.0,
        heard: 1.0,
        stopping,
        level,
        left: Ramp::fixed(1.0),
        right: Ramp::fixed(1.0),
        last: None,
        playback,
    }
}

fn fading(frames: u32) -> Ramp {
    let mut ramp = Ramp::fixed(1.0);
    ramp.aim(0.0, frames);
    ramp
}

#[kani::proof]
fn every_speed_moves_a_clip_forward() {
    let step = any_step();
    assert!(step > 0);
    assert!(step <= 65_536 * ONE);
}

#[kani::proof]
#[kani::unwind(5)]
fn a_clip_played_once_only_moves_on_and_stays_done() {
    let at: u64 = kani::any();
    let mut playback = clip(at, any_step(), false);
    let was_done = playback.done();
    assert!(was_done == (index(at) >= LENGTH));
    let sample = playback.next();
    assert!((-1.0..=1.0).contains(&sample));
    assert!(cursor(&playback) > at || at == u64::MAX);
    if was_done {
        assert!(sample == 0.0);
        assert!(playback.done());
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn a_looped_clip_never_ends() {
    let at: u64 = kani::any();
    kani::assume(index(at) < LENGTH);
    let mut playback = clip(at, any_step(), true);
    let sample = playback.next();
    assert!((-1.0..=1.0).contains(&sample));
    assert!(index(cursor(&playback)) < LENGTH);
    assert!(!playback.done());
}

#[kani::proof]
#[kani::unwind(5)]
fn a_second_stop_only_ends_a_voice_sooner() {
    let already: bool = kani::any();
    let left: u32 = kani::any();
    let frames: u32 = kani::any();
    let mut voice = voice(clip(0, ONE, true), already, fading(left));
    voice.stop(frames);
    assert!(voice.stopping);
    assert!(voice.loudness() == 0.0);
    let expected = if already { left.min(frames) } else { frames };
    assert!(voice.level.left() == expected);
    assert!(voice.done() == (expected == 0));
}

#[kani::proof]
#[kani::unwind(5)]
fn a_voice_that_is_done_is_silent_and_stays_done() {
    let mut voice = voice(
        clip(kani::any(), ONE, false),
        kani::any(),
        fading(kani::any()),
    );
    kani::assume(voice.done());
    assert!(voice.next() == (0.0, 0.0));
    assert!(voice.done());
}

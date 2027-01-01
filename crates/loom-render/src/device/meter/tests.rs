use super::{GpuTime, Meter, Spent};
use crate::device::Device;
use crate::effects::tests::{drawing, scene};
use crate::{Attach, Change, Pace, Rate, Verdict};
use std::time::Duration;
use wgpu::CurrentSurfaceTexture::Timeout;

const SIZE: (u32, u32) = (200, 100);

fn pace() -> Pace {
    Pace::new(Rate::Sixty, 0.7)
}

fn paced() -> Device {
    let mut device = Device::recording(SIZE).unwrap();
    device.keep_pace(Some(pace()));
    device
}

fn spent(meter: &Meter, gpu: Option<f32>) -> Spent {
    Spent {
        begun: meter.work,
        lasted: None,
        worked: Duration::ZERO,
        gpu: GpuTime::Known(gpu),
        in_turn: false,
        share: meter.pace.share(),
    }
}

fn bear(device: &mut Device, frames: usize) {
    for _ in 0..frames {
        let meter = device.meter.as_mut().unwrap();
        let mut long = spent(meter, Some(40.0));
        long.lasted = Some(Duration::from_millis(100));
        meter.spent.push_back(long);
        assert!(device.frame(&scene()).unwrap().is_some());
    }
}

#[test]
fn the_scene_is_drawn_at_the_share_the_pace_says_until_it_is_taken_away() {
    let mut device = paced();
    bear(&mut device, 29);
    assert_eq!(device.drawn(), SIZE);
    bear(&mut device, 1);
    assert_eq!((device.drawn(), device.shown()), ((170, 85), SIZE));
    let pace = device.pace().unwrap();
    assert_eq!(pace.last_change(), Change::Long);
    assert_eq!(pace.verdict(), Verdict::Pixels);
    assert_eq!(device.cost().unwrap().gpu_ms, Some(40.0));
    device.render_scale(0.5);
    bear(&mut device, 1);
    assert_eq!(device.drawn(), (170, 85), "a share of the game's own");
    device.keep_pace(None);
    assert_eq!(device.drawn(), SIZE);
    device.render_scale(0.5);
    device.keep_pace(None);
    assert_eq!(device.drawn(), (100, 50), "none was there");
}

#[test]
fn another_size_or_a_cut_starts_over_and_the_same_size_does_not() {
    let goes_down = |act: fn(&mut Device)| {
        let mut device = paced();
        bear(&mut device, 29);
        act(&mut device);
        bear(&mut device, 1);
        device.pace().unwrap().share() < 1.0
    };
    assert!(goes_down(|device| device.resize(SIZE)));
    assert!(!goes_down(|device| device.resize((300, 100))));
    assert!(!goes_down(Device::cut));
}

#[test]
fn the_processor_s_cost_is_the_whole_turn_without_what_it_waited() {
    for (turn, waited, after, want) in [
        (None, 0, 0, 20.0),
        (None, 15, 0, 5.0),
        (Some(0), 0, 0, 30.0),
        (Some(0), 15, 7, 22.0),
    ] {
        let mut meter = Meter::new(pace());
        let start = meter.work;
        let at = |ms| start + Duration::from_millis(ms);
        meter.turn = turn.map(at);
        meter.begins(at(10));
        meter.waited(Duration::from_millis(waited));
        let begun = at(0);
        let drawn = spent(&meter, None);
        meter.left(Spent { begun, ..drawn }, at(30));
        meter.turn_ended(at(30 + after));
        meter.turn_ended(at(90));
        meter.take_in();
        assert!(meter.cost.is_none(), "it has not ended");
        meter.begins(at(50));
        meter.take_in();
        let cost = meter.cost.unwrap();
        assert!((cost.cpu_ms - want).abs() < 1e-3, "{cost:?} for {want}");
        assert!((cost.lasted_ms - 50.0).abs() < 1e-3, "{cost:?}");
    }
}

#[test]
fn a_turn_counts_for_the_frame_drawn_in_it_and_for_none_after() {
    let mut device = paced();
    let marks = |device: &Device| {
        let meter = device.meter.as_ref().unwrap();
        (meter.turn.is_some(), meter.left.is_some())
    };
    device.turn_begins();
    device.turn_ends();
    assert_eq!(marks(&device), (false, false), "it drew nothing");
    device.turn_begins();
    assert_eq!(marks(&device), (true, false));
    device.frame(&scene()).unwrap().unwrap().submit().unwrap();
    assert_eq!(marks(&device), (false, true));
    for _ in 0..3 {
        device.answers.push_back(Timeout);
        assert!(device.frame(&scene()).unwrap().is_none());
        assert!(device.cost().is_some(), "no picture ends the one before");
    }
}

#[test]
fn a_picture_is_shown_more_than_once_only_for_a_pace_on_a_screen_that_is_known() {
    let mut device = Device::recording(SIZE).unwrap();
    let mut shown = |rate: Option<Rate>, known| {
        device.keep_pace(rate.map(|rate| Pace::new(rate, 0.7)));
        device.refresh_rate(known);
        device.refreshes()
    };
    let half = Some(Rate::Thirty);
    let told = [(None, Some(60_000)), (half, Some(59_940)), (half, None)];
    assert_eq!(told.map(|(rate, known)| shown(rate, known)), [1, 2, 1]);
}

#[test]
fn the_gpu_s_time_is_that_of_its_passes_or_of_the_wait_and_else_unknown() {
    let Some(mut device) = drawing(SIZE) else {
        return;
    };
    device.keep_pace(Some(pace()));
    let output = device.output();
    let mut cost = |timed: bool, draws: bool, waits: bool| {
        if timed && !device.time_passes() {
            return None;
        }
        let mut frame = device.frame(&scene()).unwrap().unwrap();
        if draws {
            drop(frame.pass("clear", Some(Attach::clear(output)), None));
        }
        let submit = [crate::Frame::submit_ahead, crate::Frame::submit][usize::from(waits)];
        submit(frame).unwrap();
        for _ in ["the frame has ended", "its stamps are copied"] {
            let done = wgpu::PollType::wait_indefinitely();
            device.wgpu().poll(done).unwrap();
            drop(device.frame(&scene()).unwrap());
        }
        let all: f32 = device.pass_times().iter().map(|time| time.ms).sum();
        Some((device.cost().unwrap(), all))
    };
    assert!(cost(false, false, true).unwrap().0.gpu_ms.is_some());
    assert_eq!(cost(false, false, false).unwrap().0.gpu_ms, None);
    let stamped = cost(false, true, false).unwrap().0.gpu_ms.is_some();
    if let Some((cost, all)) = cost(true, true, false) {
        assert!(stamped, "the one pass is into the output");
        assert_eq!(cost.gpu_ms, Some(all));
        assert!(cost.in_turn, "a timed frame is waited for");
    }
}

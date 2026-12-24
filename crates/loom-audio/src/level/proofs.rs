use super::{LONGEST_SECS, Ramp, clean, float, frames, limit, volume};

fn within(most: f32) -> f32 {
    let value: f32 = kani::any();
    kani::assume((-most..=most).contains(&value));
    value
}

fn any_ramp() -> Ramp {
    let ramp = Ramp {
        from: within(f32::MAX).abs(),
        to: within(f32::MAX).abs(),
        total: kani::any(),
        left: kani::any(),
    };
    kani::assume(ramp.left <= ramp.total);
    ramp
}

#[kani::proof]
fn a_limited_sample_is_a_number_from_minus_one_to_one() {
    let sample: f32 = kani::any();
    let out = limit(sample);
    assert!((-1.0..=1.0).contains(&out));
    if sample.is_nan() {
        assert!(out == 0.0);
    } else {
        assert!(out.is_sign_negative() == sample.is_sign_negative());
        assert!(out.abs() <= sample.abs());
    }
}

#[kani::proof]
fn a_sample_below_the_knee_passes_the_limiter_unchanged() {
    let sample = within(0.8);
    assert!(limit(sample).to_bits() == sample.to_bits());
}

#[kani::proof]
fn clean_and_volume_stay_in_range_for_every_input() {
    let value: f32 = kani::any();
    let out = volume(value);
    assert!((0.0..=8.0).contains(&out));
    if (0.0..=8.0).contains(&value) {
        assert!(out == value);
    }
    let (low, high): (f32, f32) = (kani::any(), kani::any());
    kani::assume(low <= high);
    assert!((low..=high).contains(&clean(value, low, high)));
}

fn a_length_is_bounded_at(rate: u32) {
    let secs: f32 = kani::any();
    let count = frames(secs, rate);
    assert!(f64::from(count) <= f64::from(LONGEST_SECS) * f64::from(rate));
    if secs.is_nan() || secs <= 0.0 {
        assert!(count == 0);
    }
}

#[kani::proof]
fn a_length_in_frames_is_bounded_at_common_rates() {
    a_length_is_bounded_at(44_100);
    a_length_is_bounded_at(48_000);
}

#[kani::proof]
fn four_lengths_at_the_highest_mixer_rate_fit_a_u32() {
    a_length_is_bounded_at(192_000);
    assert!(frames(f32::INFINITY, 192_000) == 0);
    assert!(frames(f32::MAX, 192_000) <= u32::MAX / 4);
}

#[kani::proof]
fn a_ramp_counts_down_by_one_and_then_holds_its_target() {
    let mut ramp = any_ramp();
    let before = ramp;
    let _ = ramp.next();
    assert!(ramp.left() == before.left.saturating_sub(1));
    assert!(ramp.to.to_bits() == before.to.to_bits());
    assert!(ramp.settled() == (before.left <= 1));
    if ramp.settled() {
        assert!(ramp.next().to_bits() == before.to.to_bits());
        assert!(ramp.settled());
    }
}

#[kani::proof]
fn aiming_a_ramp_starts_from_where_it_is() {
    let mut ramp = Ramp::fixed(within(1.0e6));
    let before = ramp.now();
    let to = within(1.0e6);
    let frames: u32 = kani::any();
    ramp.aim(to, frames);
    assert!(ramp.left() == frames);
    assert!(ramp.now() == if frames == 0 { to } else { before });
}

#[kani::proof]
fn a_ramp_taking_over_a_cut_sample_adds_it_whole() {
    let mut ramp = Ramp::fixed(within(1.0e6));
    let before = ramp.now();
    let cut = within(1.0e6);
    let frames: u32 = kani::any();
    ramp.take_over(cut, frames);
    assert!(ramp.to == 0.0);
    assert!(ramp.now() == if frames == 0 { 0.0 } else { before + cut });
}

#[kani::proof]
fn a_ramp_between_two_volumes_stays_a_volume() {
    let ramp = Ramp {
        from: f32::from(kani::any::<u8>()) * 0.031_25,
        to: f32::from(kani::any::<u8>()) * 0.031_25,
        total: 480,
        left: kani::any(),
    };
    kani::assume(ramp.left <= ramp.total);
    let now = ramp.now();
    assert!((0.0..=8.0).contains(&now));
}

#[kani::proof]
fn a_frame_count_as_a_float_keeps_its_order() {
    let (few, many): (u32, u32) = (kani::any(), kani::any());
    kani::assume(few <= many);
    assert!(float(few) >= 0.0);
    assert!(float(few) <= float(many));
}

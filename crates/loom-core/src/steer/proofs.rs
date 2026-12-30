use super::{blend, usable_weight};
use crate::positive_or;

#[kani::proof]
fn steering_blends_by_a_share_for_every_rate() {
    let (rate, dt): (f32, f32) = (kani::any(), kani::any());
    kani::assume(dt.is_finite());
    let share = blend(rate, dt);
    assert!((0.0..=1.0).contains(&share));
    if dt <= 0.0 || rate <= 0.0 || rate.is_nan() {
        assert!(share == 0.0);
    }
}

#[kani::proof]
fn a_broken_speed_or_weight_never_reaches_the_crowd() {
    let value: f32 = kani::any();
    let speed = positive_or(value, 0.0);
    assert!(speed.is_finite() && speed >= 0.0);
    let weight = usable_weight(value);
    assert!(weight.is_finite());
    if value.is_finite() {
        assert!(weight == value);
        assert!(speed == value.max(0.0));
    }
}
